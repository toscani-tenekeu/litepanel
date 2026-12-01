//! Domains, subdomains and aliases. The core only keeps the records; web
//! server, DNS and mail addons act on them.

use super::*;
use crate::util::{now, valid_domain};
use axum::extract::{Path, Query, State};
use serde::Deserialize;

pub async fn list(State(app): State<App>, auth: Auth) -> Res {
    let conn = app.db.get();
    let base = "SELECT d.id, d.name, d.kind, d.created_at, d.user_id, u.username, p.name
                FROM domains d JOIN users u ON u.id = d.user_id LEFT JOIN domains p ON p.id = d.parent_id";
    let sql = match auth.user.role.as_str() {
        "admin" => format!("{base} ORDER BY COALESCE(p.name, d.name), d.kind != 'domain', d.name"),
        "reseller" => format!("{base} WHERE u.id = ?1 OR u.parent_id = ?1 ORDER BY COALESCE(p.name, d.name), d.kind != 'domain', d.name"),
        _ => format!("{base} WHERE u.id = ?1 ORDER BY COALESCE(p.name, d.name), d.kind != 'domain', d.name"),
    };
    let mut st = conn.prepare(&sql)?;
    let map = |r: &rusqlite::Row| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?,
            "created_at": r.get::<_, i64>(3)?, "user_id": r.get::<_, i64>(4)?, "owner": r.get::<_, String>(5)?,
            "parent": r.get::<_, Option<String>>(6)? }))
    };
    let rows = if auth.is_admin() {
        st.query_map([], map)?.collect::<Result<Vec<_>, _>>()?
    } else {
        st.query_map([auth.user.id], map)?.collect::<Result<Vec<_>, _>>()?
    };
    Ok(Json(Value::Array(rows)))
}

#[derive(Deserialize)]
pub struct CreateBody {
    name: String,
    kind: String,
    #[serde(default)]
    parent_id: Option<i64>,
    #[serde(default)]
    user_id: Option<i64>,
}

pub async fn create(State(app): State<App>, auth: Auth, Json(b): Json<CreateBody>) -> Res {
    let conn = app.db.get();
    let owner = match b.user_id {
        Some(uid) if uid != auth.user.id => {
            let u = load_user(&conn, uid)?.ok_or_else(not_found)?;
            if !auth.can_manage(&u) {
                return Err(forbidden());
            }
            u
        }
        _ => auth.user.clone(),
    };
    if owner.role != "user" {
        return Err(bad("Domains belong to user accounts"));
    }
    if owner.status != "active" {
        return Err(bad("This account is suspended"));
    }
    let mut name = b.name.trim().trim_end_matches('.').to_lowercase();
    let parent = match b.parent_id {
        Some(pid) => {
            let (pname, pkind, puser): (String, String, i64) =
                conn.query_row("SELECT name, kind, user_id FROM domains WHERE id = ?1", [pid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                    .optional()?
                    .ok_or_else(|| bad("Unknown parent domain"))?;
            if puser != owner.id || pkind != "domain" {
                return Err(bad("Pick one of this account's main domains"));
            }
            Some((pid, pname))
        }
        None => None,
    };
    match b.kind.as_str() {
        "domain" => {}
        "subdomain" => {
            let (_, pname) = parent.as_ref().ok_or_else(|| bad("Pick the parent domain"))?;
            if !name.ends_with(&format!(".{pname}")) {
                name = format!("{name}.{pname}");
            }
        }
        "alias" => {
            parent.as_ref().ok_or_else(|| bad("Pick the domain this alias points to"))?;
        }
        _ => return Err(bad("Invalid domain type")),
    }
    if !valid_domain(&name) {
        return Err(bad("Invalid domain name"));
    }
    let parent_id = if b.kind == "domain" { None } else { parent.as_ref().map(|p| p.0) };

    // Another account may not claim a name under someone else's domain, or above it.
    let clash: Option<String> = conn
        .query_row(
            "SELECT name FROM domains WHERE user_id != ?1 AND (name = ?2 OR ?2 LIKE '%.' || name OR name LIKE '%.' || ?2) LIMIT 1",
            params![owner.id, name],
            |r| r.get(0),
        )
        .optional()?;
    if clash.is_some() {
        return Err(bad("This domain belongs to another account"));
    }

    // Package limits (0 means unlimited).
    if let Some(pid) = owner.package_id {
        if let Some(p) = accounts::load_package(&conn, pid)? {
            let limit = match b.kind.as_str() {
                "domain" => p.l.domains,
                "subdomain" => p.l.subdomains,
                _ => p.l.aliases,
            };
            let used: i64 = conn.query_row("SELECT COUNT(*) FROM domains WHERE user_id = ?1 AND kind = ?2", params![owner.id, b.kind], |r| r.get(0))?;
            if limit > 0 && used >= limit {
                return Err(bad(format!("The package allows {limit} {}s", b.kind)));
            }
        }
    }
    conn.execute(
        "INSERT INTO domains (user_id, name, kind, parent_id, created_at) VALUES (?1,?2,?3,?4,?5)",
        params![owner.id, name, b.kind, parent_id, now()],
    )
    .map_err(|e| if e.to_string().contains("UNIQUE") { bad("This domain already exists") } else { ApiError::from(e) })?;
    let id = conn.last_insert_rowid();
    // A reseller's own name servers, for the DNS addon (empty: the server's).
    let (ns1, ns2) = super::brand::nameservers_for(&conn, &owner);
    drop(conn);
    addons::emit(
        "domain.added",
        json!({ "domain": name, "kind": b.kind, "parent": parent.as_ref().map(|p| p.1.clone()), "username": owner.username, "home": addons::home(&owner.username), "ns1": ns1, "ns2": ns2 }),
    );
    auth.audit(&app.db, "domain_add", &name);
    Ok(Json(json!({ "id": id, "name": name })))
}

/// What else goes with a domain. Nothing by default: its site files and mail stay in the
/// account's home unless asked.
#[derive(serde::Deserialize, Default)]
pub struct RemoveOpts {
    #[serde(default)]
    files: bool,
    #[serde(default)]
    mail: bool,
}

pub async fn remove(State(app): State<App>, auth: Auth, Path(id): Path<i64>, Query(o): Query<RemoveOpts>) -> Res {
    let conn = app.db.get();
    let (name, uid): (String, i64) = conn
        .query_row("SELECT name, user_id FROM domains WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(not_found)?;
    if uid != auth.user.id {
        let owner = load_user(&conn, uid)?.ok_or_else(not_found)?;
        if !auth.can_manage(&owner) {
            return Err(forbidden());
        }
    }
    // Subdomains and aliases go with their domain; tell addons about each.
    let owner_name: String = conn.query_row("SELECT username FROM users WHERE id = ?1", [uid], |r| r.get(0))?;
    let mut st = conn.prepare("SELECT name, kind FROM domains WHERE parent_id = ?1 ORDER BY name")?;
    let children = st.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<Result<Vec<_>, _>>()?;
    drop(st);
    let kind: String = conn.query_row("SELECT kind FROM domains WHERE id = ?1", [id], |r| r.get(0))?;
    conn.execute("DELETE FROM domains WHERE id = ?1", [id])?;
    drop(conn);
    for (child, ckind) in &children {
        addons::emit("domain.removed", json!({ "domain": child, "kind": ckind, "parent": name, "username": owner_name, "home": addons::home(&owner_name), "delete_files": o.files, "delete_mail": o.mail }));
    }
    addons::emit("domain.removed", json!({ "domain": name, "kind": kind, "parent": Value::Null, "username": owner_name, "home": addons::home(&owner_name), "delete_files": o.files, "delete_mail": o.mail }));
    auth.audit(&app.db, "domain_remove", &name);
    ok()
}
