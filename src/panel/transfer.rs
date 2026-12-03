//! Moving accounts in and out of litePanel, for backups and restores.
//!
//! `export_account` writes what the core knows about an account (the account, its
//! package and features, its domains; for a reseller also its packages, branding and
//! name servers). `import_account` recreates it on this server or another one, with the
//! same events the panel sends, run to the end, so the addons rebuild websites, DNS
//! zones and certificates. Each addon saves and restores its own part (files,
//! databases, mail...) through the `backup.export` / `backup.import` events.

use super::accounts::{apply_limits, load_package, parse_off, pkg_json};
use super::*;
use crate::proto::{self, Req};
use crate::util::now;
use std::time::Duration;

pub const FORMAT: &str = "litepanel-account";

fn user_row(conn: &rusqlite::Connection, username: &str) -> Result<Value, String> {
    conn.query_row(
        "SELECT id, username, email, role, parent_id, package_id, status, password_hash, totp_secret, totp_enabled, system_user, created_at, off FROM users WHERE username = ?1",
        [username],
        |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?, "username": r.get::<_, String>(1)?, "email": r.get::<_, String>(2)?,
                "role": r.get::<_, String>(3)?, "parent_id": r.get::<_, Option<i64>>(4)?, "package_id": r.get::<_, Option<i64>>(5)?,
                "status": r.get::<_, String>(6)?, "password_hash": r.get::<_, String>(7)?, "totp_secret": r.get::<_, Option<String>>(8)?,
                "totp_enabled": r.get::<_, i64>(9)? != 0, "system_user": r.get::<_, i64>(10)? != 0, "created_at": r.get::<_, i64>(11)?,
                "off": parse_off(&r.get::<_, String>(12)?),
            }))
        },
    )
    .optional()
    .map_err(|e| e.to_string())?
    .ok_or_else(|| format!("No account named {username}"))
}

fn package_value(conn: &rusqlite::Connection, id: Option<i64>) -> Value {
    id.and_then(|p| load_package(conn, p).ok().flatten()).map(|p| pkg_json(&p)).unwrap_or(Value::Null)
}

/// Everything the core knows about one account.
pub fn export_account(conn: &rusqlite::Connection, username: &str) -> Result<Value, String> {
    let u = user_row(conn, username)?;
    let id = u["id"].as_i64().unwrap_or(0);
    let parent = u["parent_id"].as_i64().and_then(|p| conn.query_row("SELECT username FROM users WHERE id = ?1", [p], |r| r.get::<_, String>(0)).ok());
    let personal_of: Option<String> = conn
        .query_row("SELECT m.username FROM users u JOIN users m ON m.id = u.personal_of WHERE u.id = ?1", [id], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    let mut st = conn
        .prepare("SELECT d.name, d.kind, p.name FROM domains d LEFT JOIN domains p ON p.id = d.parent_id WHERE d.user_id = ?1 ORDER BY d.parent_id IS NOT NULL, d.id")
        .map_err(|e| e.to_string())?;
    let domains: Vec<Value> = st
        .query_map([id], |r| Ok(json!({ "name": r.get::<_, String>(0)?, "kind": r.get::<_, String>(1)?, "parent": r.get::<_, Option<String>>(2)? })))
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let mut out = json!({
        "format": FORMAT, "version": 1, "created": now(), "panel_version": VERSION,
        "account": u, "parent": parent, "personal_of": personal_of, "package": package_value(conn, u["package_id"].as_i64()), "domains": domains,
    });
    if u["role"] == "reseller" {
        let mut st = conn.prepare("SELECT id FROM packages WHERE owner_id = ?1 ORDER BY id").map_err(|e| e.to_string())?;
        let ids: Vec<i64> = st.query_map([id], |r| r.get(0)).map_err(|e| e.to_string())?.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
        out["packages"] = Value::Array(ids.into_iter().map(|p| package_value(conn, Some(p))).collect());
        let mut st = conn.prepare("SELECT key, value FROM settings WHERE key LIKE ?1").map_err(|e| e.to_string())?;
        let rows: serde_json::Map<String, Value> = st
            .query_map([format!("brand:{id}:%")], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .map(|(k, v)| (k.rsplit(':').next().unwrap_or("").to_string(), json!(v)))
            .collect();
        out["brand"] = Value::Object(rows);
    }
    Ok(out)
}

/// A package with this name for this owner, made from the backup if missing.
fn ensure_package(conn: &rusqlite::Connection, p: &Value, owner: Option<i64>) -> Result<Option<i64>, String> {
    if p.is_null() {
        return Ok(None);
    }
    let name = p["name"].as_str().unwrap_or("Restored");
    let kind = p["kind"].as_str().unwrap_or("user");
    let found: Option<i64> = conn
        .query_row("SELECT id FROM packages WHERE name = ?1 AND kind = ?2 AND owner_id IS ?3", params![name, kind, owner], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some(id) = found {
        return Ok(Some(id));
    }
    let n = |k: &str| p[k].as_i64().unwrap_or(0);
    let off: Vec<String> = p["off"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
    conn.execute(
        "INSERT INTO packages (owner_id, kind, name, disk_mb, bandwidth_mb, domains, subdomains, aliases, inodes, cpu_pct, ram_mb, max_users, created_at, off, limits)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
        params![owner, kind, name, n("disk_mb"), n("bandwidth_mb"), n("domains"), n("subdomains"), n("aliases"), n("inodes"), n("cpu_pct"), n("ram_mb"), n("max_users"), now(), parse_off(&off.join(",")).join(","), if p["limits"].is_object() { p["limits"].to_string() } else { "{}".into() }],
    )
    .map_err(|e| e.to_string())?;
    Ok(Some(conn.last_insert_rowid()))
}

/// Runs an event's hooks on every addon and waits for them. Their output, joined;
/// an error when one of them failed.
pub async fn hooks(event: &str, data: Value) -> Result<String, String> {
    let v = proto::call(&Req::AddonHooks { event: event.into(), data }, Duration::from_secs(5 * 3600)).await?;
    let mut out = Vec::new();
    let mut failed = Vec::new();
    for r in v.as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let text = r["output"].as_str().unwrap_or("").trim();
        let name = r["name"].as_str().unwrap_or("addon");
        if r["ok"] == true {
            if !text.is_empty() {
                out.push(text.to_string());
            }
        } else {
            failed.push(format!("{name}: {text}"));
        }
    }
    if failed.is_empty() {
        Ok(out.join("\n"))
    } else {
        Err(failed.join("\n"))
    }
}

/// Panel settings worth carrying to another server: branding and reseller rules.
/// Not the panel's own address, certificate or update state.
pub fn export_settings(conn: &rusqlite::Connection) -> Result<Value, String> {
    let mut st = conn.prepare("SELECT key, value FROM settings WHERE key LIKE 'brand:%' OR key LIKE 'policy:%'").map_err(|e| e.to_string())?;
    let rows: serde_json::Map<String, Value> = st
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        // A reseller's branding travels with the reseller.
        .filter(|(k, _)| !k.trim_start_matches("brand:").chars().next().is_some_and(|c| c.is_ascii_digit()))
        .map(|(k, v)| (k, json!(v)))
        .collect();
    Ok(json!({ "format": "litepanel-settings", "version": 1, "settings": rows }))
}

pub fn import_settings(conn: &rusqlite::Connection, v: &Value) -> Result<usize, String> {
    if v["format"] != "litepanel-settings" {
        return Err("This is not a litePanel settings file".into());
    }
    let mut n = 0;
    for (k, val) in v["settings"].as_object().into_iter().flatten() {
        if (k.starts_with("brand:") || k.starts_with("policy:")) && !k.trim_start_matches("brand:").chars().next().is_some_and(|c| c.is_ascii_digit()) {
            db::set_setting(conn, k, val.as_str().unwrap_or(""));
            n += 1;
        }
    }
    Ok(n)
}

/// Accounts in the order they must be restored: admins, resellers, then users.
pub fn list_accounts(conn: &rusqlite::Connection, reseller: Option<&str>) -> Result<Value, String> {
    let mut st = conn
        .prepare(
            "SELECT u.username, u.role, p.username FROM users u LEFT JOIN users p ON p.id = u.parent_id
             WHERE ?1 IS NULL OR p.username = ?1 OR u.username = ?1
             ORDER BY CASE u.role WHEN 'admin' THEN 0 WHEN 'reseller' THEN 1 ELSE 2 END, u.username",
        )
        .map_err(|e| e.to_string())?;
    let rows: Vec<Value> = st
        .query_map([reseller], |r| Ok(json!({ "username": r.get::<_, String>(0)?, "role": r.get::<_, String>(1)?, "parent": r.get::<_, Option<String>>(2)? })))
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    Ok(Value::Array(rows))
}

/// Recreates an account from `export_account`'s output. `parent` overrides the reseller it
/// goes under (by name); without one, the backup's reseller is used when it exists here.
/// An account that already exists is kept; only missing domains are added.
pub async fn import_account(db: &Db, v: &Value, parent: Option<&str>) -> Result<String, String> {
    if v["format"] != FORMAT {
        return Err("This is not a litePanel account file".into());
    }
    let a = &v["account"];
    let username = a["username"].as_str().unwrap_or("").to_string();
    let role = a["role"].as_str().unwrap_or("user").to_string();
    if !crate::util::valid_username(&username) && role != "admin" {
        return Err(format!("Invalid account name {username}"));
    }
    if !["admin", "reseller", "user"].contains(&role.as_str()) {
        return Err("Invalid role".into());
    }
    let mut log = Vec::new();
    let system = role == "user";
    let (id, package_id, created) = {
        let conn = db.get();
        let parent_name = parent.map(str::to_string).or_else(|| v["parent"].as_str().map(str::to_string));
        // Under its reseller if it exists here; else under the admin (no parent).
        let parent_id: Option<i64> = match (&role[..], parent_name) {
            ("user", Some(p)) => conn
                .query_row("SELECT id FROM users WHERE username = ?1 AND role = 'reseller'", [&p], |r| r.get(0))
                .optional()
                .map_err(|e| e.to_string())?,
            _ => None,
        };
        // A reseller's own packages first, so its accounts find theirs.
        let existing: Option<(i64, Option<i64>)> = conn
            .query_row("SELECT id, package_id FROM users WHERE username = ?1", [&username], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some((id, pkg)) = existing {
            log.push(format!("{username} already exists here: kept as it is."));
            (id, pkg, false)
        } else {
            let package_id = if role == "admin" { None } else { ensure_package(&conn, &v["package"], if role == "user" { parent_id } else { None })? };
            let off: Vec<String> = a["off"].as_array().map(|x| x.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()).unwrap_or_default();
            conn.execute(
                "INSERT INTO users (username, email, password_hash, role, parent_id, package_id, totp_secret, totp_enabled, system_user, created_at, off)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                params![
                    username,
                    a["email"].as_str().unwrap_or(""),
                    a["password_hash"].as_str().unwrap_or("!"),
                    role,
                    parent_id,
                    package_id,
                    a["totp_secret"].as_str(),
                    a["totp_enabled"].as_bool().unwrap_or(false) as i64,
                    system as i64,
                    a["created_at"].as_i64().unwrap_or_else(now),
                    parse_off(&off.join(",")).join(",")
                ],
            )
            .map_err(|e| e.to_string())?;
            log.push(format!("{username} created ({role}) with its own password."));
            let new_id = conn.last_insert_rowid();
            // Personal account of an admin or reseller: linked again when that one exists
            // here and has no personal account yet.
            if let Some(m) = v["personal_of"].as_str().filter(|_| role == "user") {
                let linked = conn
                    .execute(
                        "UPDATE users SET personal_of = (SELECT m.id FROM users m WHERE m.username = ?1
                             AND (m.role = 'admin' OR (m.role = 'reseller' AND m.id = users.parent_id)))
                         WHERE id = ?2
                           AND EXISTS (SELECT 1 FROM users m WHERE m.username = ?1
                             AND (m.role = 'admin' OR (m.role = 'reseller' AND m.id = users.parent_id)))
                           AND NOT EXISTS (SELECT 1 FROM users x JOIN users mm ON mm.id = x.personal_of WHERE mm.username = ?1)",
                        params![m, new_id],
                    )
                    .unwrap_or(0);
                if linked > 0 {
                    log.push(format!("{username} is the personal account of {m} again."));
                }
            }
            (new_id, package_id, true)
        }
    };
    if role == "reseller" {
        let conn = db.get();
        for p in v["packages"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            ensure_package(&conn, p, Some(id))?;
        }
        if let Some(b) = v["brand"].as_object() {
            for (k, val) in b {
                if ["name", "color", "help_url", "ns1", "ns2", "logo"].contains(&k.as_str()) {
                    db::set_setting(&conn, &format!("brand:{id}:{k}"), val.as_str().unwrap_or(""));
                }
            }
        }
    }
    if system && created {
        if let Err(e) = proto::call(&Req::UserCreate { name: username.clone() }, Duration::from_secs(120)).await {
            db.get().execute("DELETE FROM users WHERE id = ?1", [id]).map_err(|x| x.to_string())?;
            return Err(format!("Could not create the Linux user {username}: {e}"));
        }
        if let Ok(Some(w)) = apply_limits(db, &username, package_id).await {
            log.push(w);
        }
        let limits = package_value(&db.get(), package_id);
        let out = hooks("account.created", json!({ "username": username, "role": role, "email": a["email"], "home": super::addons::home(&username), "package": limits })).await?;
        if !out.trim().is_empty() {
            log.push(out);
        }
    }
    // Domains: parents first (the export is ordered that way).
    let user = load_user(&db.get(), id).map_err(|e| e.to_string())?.ok_or("account vanished")?;
    let (ns1, ns2) = super::brand::nameservers_for(&db.get(), &user);
    for d in v["domains"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let name = d["name"].as_str().unwrap_or("");
        let kind = d["kind"].as_str().unwrap_or("domain");
        if name.is_empty() || !["domain", "subdomain", "alias"].contains(&kind) {
            continue;
        }
        let added = {
            let conn = db.get();
            let taken: Option<i64> = conn.query_row("SELECT user_id FROM domains WHERE name = ?1", [name], |r| r.get(0)).optional().map_err(|e| e.to_string())?;
            match taken {
                Some(owner) if owner != id => {
                    log.push(format!("{name}: already used by another account here, skipped."));
                    false
                }
                Some(_) => false,
                None => {
                    let parent_id: Option<i64> = match d["parent"].as_str() {
                        Some(p) => conn.query_row("SELECT id FROM domains WHERE name = ?1 AND user_id = ?2", params![p, id], |r| r.get(0)).optional().map_err(|e| e.to_string())?,
                        None => None,
                    };
                    conn.execute("INSERT INTO domains (user_id, name, kind, parent_id, created_at) VALUES (?1,?2,?3,?4,?5)", params![id, name, kind, parent_id, now()])
                        .map_err(|e| e.to_string())?;
                    true
                }
            }
        };
        if added {
            let out = hooks(
                "domain.added",
                json!({ "domain": name, "kind": kind, "parent": d["parent"], "username": username, "home": super::addons::home(&username), "ns1": ns1, "ns2": ns2 }),
            )
            .await?;
            log.push(format!("{name} added."));
            if !out.trim().is_empty() {
                log.push(out);
            }
        }
    }
    Ok(log.join("\n"))
}
