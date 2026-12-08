//! Accounts (admin, reseller, user) and packages.

use super::*;
use crate::proto::{self, Req};
use crate::util::{now, random_password, valid_username};
use axum::extract::{Path, Query, State};
use rusqlite::Connection;
use serde::Deserialize;
use std::collections::BTreeMap;

// ---------- packages ----------

#[derive(Deserialize, Clone, Default)]
pub struct Limits {
    #[serde(default)]
    pub disk_mb: i64,
    #[serde(default)]
    pub bandwidth_mb: i64,
    #[serde(default)]
    pub domains: i64,
    #[serde(default)]
    pub subdomains: i64,
    #[serde(default)]
    pub aliases: i64,
    #[serde(default)]
    pub inodes: i64,
    #[serde(default)]
    pub cpu_pct: i64,
    #[serde(default)]
    pub ram_mb: i64,
    #[serde(default)]
    pub max_users: i64,
}

fn label(field: &str) -> &'static str {
    match field {
        "disk_mb" => "Disk",
        "bandwidth_mb" => "Bandwidth",
        "domains" => "Domains",
        "subdomains" => "Subdomains",
        "aliases" => "Aliases",
        "inodes" => "Files (inodes)",
        "cpu_pct" => "CPU",
        "ram_mb" => "Memory",
        _ => "Accounts",
    }
}

impl Limits {
    fn fields(&self) -> [(&'static str, i64); 9] {
        [
            ("disk_mb", self.disk_mb),
            ("bandwidth_mb", self.bandwidth_mb),
            ("domains", self.domains),
            ("subdomains", self.subdomains),
            ("aliases", self.aliases),
            ("inodes", self.inodes),
            ("cpu_pct", self.cpu_pct),
            ("ram_mb", self.ram_mb),
            ("max_users", self.max_users),
        ]
    }
}

pub struct Package {
    pub id: i64,
    pub owner_id: Option<i64>,
    pub kind: String,
    pub name: String,
    pub l: Limits,
    /// Features this package turns off: addon ids and "terminal".
    pub off: Vec<String>,
    /// Limits declared by addons ([[limits]] in addon.toml), only those above 0.
    pub addon_limits: BTreeMap<String, i64>,
}

/// Keeps valid ids with a number above 0: 0 and missing both mean unlimited.
fn clean_limits(m: &BTreeMap<String, i64>) -> BTreeMap<String, i64> {
    m.iter().filter(|(k, v)| **v > 0 && crate::addons::valid_limit_id(k)).map(|(k, v)| (k.clone(), *v)).collect()
}

/// Labels of the limits enabled addons declare, for error messages ("vps" -> "Servers (VPS)").
pub async fn limit_labels() -> BTreeMap<String, String> {
    let list = proto::quick(Req::AddonList).await.unwrap_or(Value::Null);
    let mut out = BTreeMap::new();
    for a in list.as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        for l in a["limits"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            if let (Some(id), Some(label)) = (l["id"].as_str(), l["label"].as_str()) {
                out.insert(id.to_string(), label.to_string());
            }
        }
    }
    out
}

/// A reseller's package caps each addon limit of the packages it hands out (unlimited caps nothing).
fn check_addon_limits(own: &Package, theirs: &BTreeMap<String, i64>, labels: &BTreeMap<String, String>) -> Result<(), ApiError> {
    for (k, mine) in &own.addon_limits {
        let n = theirs.get(k).copied().unwrap_or(0);
        if n == 0 || n > *mine {
            let name = labels.get(k).map(String::as_str).unwrap_or(k);
            return Err(bad(format!("{name} cannot be above your own limit ({mine})")));
        }
    }
    Ok(())
}

/// Tells addons the effective off-list of these accounts (and, for a reseller, of every
/// account it created, since they inherit from it). System accounts only.
fn emit_features(conn: &Connection, ids: &[i64]) {
    let mut all: Vec<i64> = Vec::new();
    for id in ids {
        all.push(*id);
        if let Ok(mut st) = conn.prepare("SELECT id FROM users WHERE parent_id = ?1") {
            if let Ok(rows) = st.query_map([id], |r| r.get::<_, i64>(0)) {
                all.extend(rows.flatten());
            }
        }
    }
    all.sort();
    all.dedup();
    for id in all {
        let row: Option<(String, i64)> = conn.query_row("SELECT username, system_user FROM users WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional().ok().flatten();
        if let Some((username, 1)) = row {
            addons::emit("account.features_changed", json!({ "username": username, "home": addons::home(&username), "off": features_off(conn, id) }));
        }
    }
}

/// "vps, docker" -> ["vps", "docker"]: trimmed, valid ids only, no repeats.
pub fn parse_off(s: &str) -> Vec<String> {
    let mut v: Vec<String> = s
        .split(',')
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty() && x.len() <= 40 && x.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_'))
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Features turned off for an account: its own choice, its package's, and the same for
/// its reseller above it. Nobody can turn on what is off above them.
pub fn features_off(conn: &Connection, user_id: i64) -> Vec<String> {
    off_chain(conn, user_id, true)
}

/// Features off from above an account (its package, its reseller): what it can't get back.
pub fn features_off_above(conn: &Connection, user_id: i64) -> Vec<String> {
    off_chain(conn, user_id, false)
}

fn off_chain(conn: &Connection, user_id: i64, with_own: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut id = Some(user_id);
    for step in 0..3 {
        let Some(u) = id else { break };
        let row: Option<(Option<i64>, Option<i64>, String)> = conn
            .query_row("SELECT package_id, parent_id, off FROM users WHERE id = ?1", [u], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()
            .ok()
            .flatten();
        let Some((pkg, parent, own)) = row else { break };
        if with_own || step > 0 {
            out.extend(parse_off(&own));
        }
        if let Some(p) = pkg {
            if let Ok(Some(off)) = conn.query_row("SELECT off FROM packages WHERE id = ?1", [p], |r| r.get::<_, String>(0)).optional() {
                out.extend(parse_off(&off));
            }
        }
        id = parent;
    }
    out.sort();
    out.dedup();
    out
}

const PKG_COLS: &str =
    "id, owner_id, kind, name, disk_mb, bandwidth_mb, domains, subdomains, aliases, inodes, cpu_pct, ram_mb, max_users, off, limits";

fn pkg_row(r: &rusqlite::Row) -> rusqlite::Result<Package> {
    Ok(Package {
        id: r.get(0)?,
        owner_id: r.get(1)?,
        kind: r.get(2)?,
        name: r.get(3)?,
        l: Limits {
            disk_mb: r.get(4)?,
            bandwidth_mb: r.get(5)?,
            domains: r.get(6)?,
            subdomains: r.get(7)?,
            aliases: r.get(8)?,
            inodes: r.get(9)?,
            cpu_pct: r.get(10)?,
            ram_mb: r.get(11)?,
            max_users: r.get(12)?,
        },
        off: parse_off(&r.get::<_, String>(13)?),
        addon_limits: clean_limits(&serde_json::from_str(&r.get::<_, String>(14)?).unwrap_or_default()),
    })
}

pub fn load_package(conn: &Connection, id: i64) -> rusqlite::Result<Option<Package>> {
    conn.query_row(&format!("SELECT {PKG_COLS} FROM packages WHERE id = ?1"), [id], pkg_row).optional()
}

pub(crate) fn pkg_json(p: &Package) -> Value {
    let mut v = json!({ "id": p.id, "owner_id": p.owner_id, "kind": p.kind, "name": p.name, "off": p.off, "limits": p.addon_limits });
    for (k, n) in p.l.fields() {
        v[k] = json!(n);
    }
    v
}

pub fn package_json(conn: &Connection, id: i64) -> Result<Value, ApiError> {
    Ok(load_package(conn, id)?.map(|p| pkg_json(&p)).unwrap_or(Value::Null))
}

/// Who owns the packages this account can use: NULL for admins.
fn pkg_owner(auth: &Auth) -> Option<i64> {
    if auth.is_reseller() { Some(auth.user.id) } else { None }
}

/// The admin manages every package; a reseller its own.
fn can_use_package(auth: &Auth, p: &Package) -> bool {
    auth.is_admin() || p.owner_id == pkg_owner(auth)
}

pub async fn packages(State(app): State<App>, auth: Auth) -> Res {
    auth.require_manager()?;
    let conn = app.db.get();
    let (sql, arg) = if auth.is_admin() {
        (format!("SELECT {PKG_COLS} FROM packages ORDER BY owner_id IS NOT NULL, kind, name"), None)
    } else {
        (format!("SELECT {PKG_COLS} FROM packages WHERE owner_id = ?1 ORDER BY name"), Some(auth.user.id))
    };
    let mut st = conn.prepare(&sql)?;
    let rows: Vec<Package> = match arg {
        Some(a) => st.query_map([a], pkg_row)?.collect::<Result<_, _>>()?,
        None => st.query_map([], pkg_row)?.collect::<Result<_, _>>()?,
    };
    let mut out = Vec::new();
    for p in rows {
        let mut v = pkg_json(&p);
        v["users"] = json!(conn.query_row("SELECT COUNT(*) FROM users WHERE package_id = ?1", [p.id], |r| r.get::<_, i64>(0))?);
        v["owner"] = match p.owner_id {
            Some(o) => json!(conn.query_row("SELECT username FROM users WHERE id = ?1", [o], |r| r.get::<_, String>(0)).ok()),
            None => Value::Null,
        };
        out.push(v);
    }
    Ok(Json(Value::Array(out)))
}

#[derive(Deserialize)]
pub struct PackageBody {
    name: String,
    #[serde(default = "user_kind")]
    kind: String,
    #[serde(flatten)]
    limits: Limits,
    #[serde(default)]
    off: Vec<String>,
    /// Addon limits ({"vps": 2}).
    #[serde(default, rename = "limits")]
    addon_limits: BTreeMap<String, i64>,
    /// Admin only: make the package for a reseller (it appears in its list).
    #[serde(default)]
    owner_id: Option<i64>,
}

fn user_kind() -> String {
    "user".into()
}

fn check_package(conn: &Connection, auth: &Auth, b: &PackageBody, labels: &BTreeMap<String, String>) -> Result<(), ApiError> {
    let name = b.name.trim();
    if name.is_empty() || name.len() > 60 {
        return Err(bad("Give the package a name"));
    }
    if b.kind != "user" && b.kind != "reseller" {
        return Err(bad("Invalid package type"));
    }
    if auth.is_reseller() && b.kind != "user" {
        return Err(forbidden());
    }
    if b.limits.fields().iter().any(|(_, v)| *v < 0) || b.addon_limits.values().any(|v| *v < 0) {
        return Err(bad("Limits cannot be negative"));
    }
    if b.limits.cpu_pct > 100 * 1024 {
        return Err(bad("CPU limit is too high"));
    }
    // A reseller cannot sell a single package bigger than its own.
    if auth.is_reseller() {
        let own = auth.user.package_id.and_then(|p| load_package(conn, p).ok().flatten()).ok_or_else(|| bad("Your account has no package"))?;
        for ((k, mine), (_, theirs)) in own.l.fields().iter().zip(b.limits.fields().iter()) {
            if *k == "max_users" {
                continue;
            }
            if *mine > 0 && (*theirs == 0 || theirs > mine) {
                return Err(bad(format!("{} cannot be above your own limit ({mine})", label(k))));
            }
        }
        check_addon_limits(&own, &b.addon_limits, labels)?;
        let given = parse_off(&b.off.join(","));
        if let Some(f) = own.off.iter().find(|f| !given.contains(f)) {
            return Err(bad(format!("Your own package does not include {f}, so this one cannot either")));
        }
    }
    Ok(())
}

// ---------- what the admin lets resellers do ----------

pub const POLICIES: [(&str, &str); 2] = [("reseller_packages", "Resellers can create their own packages"), ("reseller_login_as", "Resellers can log in as their accounts")];

/// A policy is on unless the admin turned it off.
pub fn policy(conn: &Connection, key: &str) -> bool {
    db::setting(conn, &format!("policy:{key}")).as_deref() != Some("0")
}

pub async fn get_policies(State(app): State<App>, auth: Auth) -> Res {
    auth.require_admin()?;
    let conn = app.db.get();
    Ok(Json(Value::Array(POLICIES.iter().map(|(k, label)| json!({ "key": k, "label": label, "on": policy(&conn, k) })).collect())))
}

pub async fn set_policies(State(app): State<App>, auth: Auth, Json(b): Json<serde_json::Map<String, Value>>) -> Res {
    auth.require_admin()?;
    let conn = app.db.get();
    for (k, _) in POLICIES {
        if let Some(v) = b.get(k).and_then(|v| v.as_bool()) {
            db::set_setting(&conn, &format!("policy:{k}"), if v { "1" } else { "0" });
        }
    }
    drop(conn);
    auth.audit(&app.db, "policies_update", "");
    Ok(Json(json!({ "ok": true })))
}

fn reseller_may(conn: &Connection, auth: &Auth, key: &str, what: &str) -> Result<(), ApiError> {
    if auth.is_reseller() && !policy(conn, key) {
        return Err(ApiError(StatusCode::FORBIDDEN, format!("The server admin does not let resellers {what}")));
    }
    Ok(())
}

pub async fn create_package(State(app): State<App>, auth: Auth, Json(b): Json<PackageBody>) -> Res {
    auth.require_manager()?;
    let labels = limit_labels().await;
    let conn = app.db.get();
    reseller_may(&conn, &auth, "reseller_packages", "create packages")?;
    let owner = match (auth.is_admin(), b.owner_id) {
        (true, Some(rid)) => {
            let r = load_user(&conn, rid)?.ok_or_else(|| bad("Unknown reseller"))?;
            if r.role != "reseller" || b.kind != "user" {
                return Err(bad("Only user packages can be made for a reseller"));
            }
            Some(rid)
        }
        _ => pkg_owner(&auth),
    };
    check_package(&conn, &auth, &b, &labels)?;
    let l = &b.limits;
    let max_users = if b.kind == "reseller" { l.max_users } else { 0 };
    conn.execute(
        "INSERT INTO packages (owner_id, kind, name, disk_mb, bandwidth_mb, domains, subdomains, aliases, inodes, cpu_pct, ram_mb, max_users, created_at, off, limits)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
        params![owner, b.kind, b.name.trim(), l.disk_mb, l.bandwidth_mb, l.domains, l.subdomains, l.aliases, l.inodes, l.cpu_pct, l.ram_mb, max_users, now(), parse_off(&b.off.join(",")).join(","), json!(clean_limits(&b.addon_limits)).to_string()],
    )
    .map_err(|e| if e.to_string().contains("UNIQUE") { bad("A package with this name already exists") } else { ApiError::from(e) })?;
    let id = conn.last_insert_rowid();
    drop(conn);
    auth.audit(&app.db, "package_create", b.name.trim());
    Ok(Json(json!({ "id": id })))
}

pub async fn update_package(State(app): State<App>, auth: Auth, Path(id): Path<i64>, Json(b): Json<PackageBody>) -> Res {
    auth.require_manager()?;
    reseller_may(&app.db.get(), &auth, "reseller_packages", "change packages")?;
    let labels = limit_labels().await;
    let users: Vec<(String, bool)> = {
        let conn = app.db.get();
        let p = load_package(&conn, id)?.ok_or_else(not_found)?;
        if !can_use_package(&auth, &p) {
            return Err(forbidden());
        }
        let b2 = PackageBody { kind: p.kind.clone(), ..b };
        check_package(&conn, &auth, &b2, &labels)?;
        let l = &b2.limits;
        if auth.is_reseller() {
            check_reseller_totals(&conn, &auth.user, id, l)?;
        }
        conn.execute(
            "UPDATE packages SET name=?1, disk_mb=?2, bandwidth_mb=?3, domains=?4, subdomains=?5, aliases=?6, inodes=?7, cpu_pct=?8, ram_mb=?9, max_users=?10, off=?12, limits=?13 WHERE id=?11",
            params![b2.name.trim(), l.disk_mb, l.bandwidth_mb, l.domains, l.subdomains, l.aliases, l.inodes, l.cpu_pct, l.ram_mb, if p.kind == "reseller" { l.max_users } else { 0 }, id, parse_off(&b2.off.join(",")).join(","), json!(clean_limits(&b2.addon_limits)).to_string()],
        )
        .map_err(|e| if e.to_string().contains("UNIQUE") { bad("A package with this name already exists") } else { ApiError::from(e) })?;
        let mut st = conn.prepare("SELECT username, system_user FROM users WHERE package_id = ?1")?;
        let rows = st.query_map([id], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0)))?.collect::<Result<_, _>>()?;
        if p.off.join(",") != parse_off(&b2.off.join(",")).join(",") {
            let ids: Vec<i64> = conn.prepare("SELECT id FROM users WHERE package_id = ?1")?.query_map([id], |r| r.get(0))?.flatten().collect();
            emit_features(&conn, &ids);
        }
        rows
    };
    // Apply the new limits to every system account on this package.
    let mut warnings = Vec::new();
    for (name, sys) in users {
        if sys {
            if let Err(e) = apply_limits(&app.db, &name, Some(id)).await {
                warnings.push(format!("{name}: {e}"));
            }
        }
    }
    auth.audit(&app.db, "package_update", &id.to_string());
    Ok(Json(json!({ "ok": true, "warnings": warnings })))
}

pub async fn delete_package(State(app): State<App>, auth: Auth, Path(id): Path<i64>) -> Res {
    auth.require_manager()?;
    reseller_may(&app.db.get(), &auth, "reseller_packages", "change packages")?;
    let conn = app.db.get();
    let p = load_package(&conn, id)?.ok_or_else(not_found)?;
    if !can_use_package(&auth, &p) {
        return Err(forbidden());
    }
    let used: i64 = conn.query_row("SELECT COUNT(*) FROM users WHERE package_id = ?1", [id], |r| r.get(0))?;
    if used > 0 {
        return Err(bad("Move the accounts on this package to another package first"));
    }
    conn.execute("DELETE FROM packages WHERE id = ?1", [id])?;
    drop(conn);
    auth.audit(&app.db, "package_delete", &p.name);
    ok()
}

/// Sends a package's CPU, RAM and disk limits to the agent.
pub async fn apply_limits(db: &Db, username: &str, package_id: Option<i64>) -> Result<Option<String>, String> {
    let l = match package_id {
        Some(p) => load_package(&db.get(), p).ok().flatten().map(|p| p.l).unwrap_or_default(),
        None => Limits::default(),
    };
    let v = proto::quick(Req::UserLimits {
        name: username.to_string(),
        disk_mb: l.disk_mb as u64,
        inodes: l.inodes as u64,
        cpu_pct: l.cpu_pct as u32,
        ram_mb: l.ram_mb as u64,
    })
    .await?;
    Ok(v.get("warning").and_then(|w| w.as_str()).map(String::from))
}

// ---------- reseller limits ----------

/// Changing a package changes every account on it: the reseller's totals must still fit.
fn check_reseller_totals(conn: &Connection, reseller: &User, package: i64, new: &Limits) -> Result<(), ApiError> {
    let own = reseller.package_id.and_then(|p| load_package(conn, p).ok().flatten()).ok_or_else(|| bad("Your account has no package"))?;
    let on_it: i64 = conn.query_row("SELECT COUNT(*) FROM users WHERE parent_id = ?1 AND package_id = ?2", params![reseller.id, package], |r| r.get(0))?;
    for (field, mine) in [("disk_mb", own.l.disk_mb), ("bandwidth_mb", own.l.bandwidth_mb), ("domains", own.l.domains)] {
        if mine == 0 || on_it == 0 {
            continue;
        }
        let each = new.fields().iter().find(|f| f.0 == field).unwrap().1;
        let others: i64 = conn.query_row(
            &format!("SELECT COALESCE(SUM(p.{field}), 0) FROM users u JOIN packages p ON p.id = u.package_id WHERE u.parent_id = ?1 AND p.id != ?2"),
            params![reseller.id, package],
            |r| r.get(0),
        )?;
        if others.saturating_add(each.saturating_mul(on_it)) > mine {
            return Err(bad(format!("Not enough {} left in your package for the {on_it} accounts on this one ({others} of {mine} given to the others)", label(field).to_lowercase())));
        }
    }
    Ok(())
}

/// Checks that giving `new_pkg` to one more account (or swapping `old_pkg`
/// for it) keeps a reseller inside its own package.
fn check_reseller_room(conn: &Connection, reseller: &User, new_pkg: &Package, old_pkg: Option<i64>, adding: bool, labels: &BTreeMap<String, String>) -> Result<(), ApiError> {
    let own = reseller.package_id.and_then(|p| load_package(conn, p).ok().flatten()).ok_or_else(|| bad("Your account has no package"))?;
    // Also catches packages made before the admin lowered the reseller's own limits.
    check_addon_limits(&own, &new_pkg.addon_limits, labels)?;
    if adding && own.l.max_users > 0 {
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM users WHERE parent_id = ?1", [reseller.id], |r| r.get(0))?;
        if n + 1 > own.l.max_users {
            return Err(bad(format!("Your package allows {} accounts", own.l.max_users)));
        }
    }
    for (field, mine) in [("disk_mb", own.l.disk_mb), ("bandwidth_mb", own.l.bandwidth_mb), ("domains", own.l.domains)] {
        if mine == 0 {
            continue;
        }
        let new_val = new_pkg.l.fields().iter().find(|f| f.0 == field).unwrap().1;
        if new_val == 0 {
            return Err(bad(format!("Pick a package with a {} limit, because your own is limited", label(field).to_lowercase())));
        }
        let mut used: i64 = conn.query_row(
            &format!("SELECT COALESCE(SUM(p.{field}), 0) FROM users u JOIN packages p ON p.id = u.package_id WHERE u.parent_id = ?1"),
            [reseller.id],
            |r| r.get(0),
        )?;
        if let Some(old) = old_pkg.and_then(|o| load_package(conn, o).ok().flatten()) {
            used -= old.l.fields().iter().find(|f| f.0 == field).unwrap().1;
        }
        if used + new_val > mine {
            return Err(bad(format!("Not enough {} left in your package ({used} of {mine} given out)", label(field).to_lowercase())));
        }
    }
    Ok(())
}

// ---------- accounts ----------

fn account_json(conn: &Connection, u: &User, with_history: bool) -> Result<Value, ApiError> {
    let mut v = serde_json::to_value(u).unwrap();
    v["package"] = match u.package_id {
        Some(p) => json!(conn.query_row("SELECT name FROM packages WHERE id = ?1", [p], |r| r.get::<_, String>(0)).ok()),
        None => Value::Null,
    };
    v["parent"] = match u.parent_id {
        Some(p) => json!(conn.query_row("SELECT username FROM users WHERE id = ?1", [p], |r| r.get::<_, String>(0)).ok()),
        None => Value::Null,
    };
    v["personal_of_name"] = match u.personal_of {
        Some(p) => json!(conn.query_row("SELECT username FROM users WHERE id = ?1", [p], |r| r.get::<_, String>(0)).ok()),
        None => Value::Null,
    };
    v["domains"] = json!(conn.query_row("SELECT COUNT(*) FROM domains WHERE user_id = ?1", [u.id], |r| r.get::<_, i64>(0))?);
    let own: String = conn.query_row("SELECT off FROM users WHERE id = ?1", [u.id], |r| r.get(0)).unwrap_or_default();
    v["off"] = json!(parse_off(&own));
    v["off_above"] = json!(features_off_above(conn, u.id));
    if u.system_user {
        v["usage"] = super::usage::usage_json(conn, u.id, with_history);
    }
    if u.role == "reseller" {
        v["users"] = json!(conn.query_row("SELECT COUNT(*) FROM users WHERE parent_id = ?1", [u.id], |r| r.get::<_, i64>(0))?);
    }
    Ok(v)
}

#[derive(Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    role: Option<String>,
    #[serde(default)]
    username: Option<String>,
}

pub async fn list(State(app): State<App>, auth: Auth, Query(q): Query<ListQuery>) -> Res {
    auth.require_manager()?;
    let conn = app.db.get();
    let mut sql = format!("SELECT {USER_COLS} FROM users WHERE 1=1");
    if auth.is_reseller() {
        sql.push_str(&format!(" AND parent_id = {}", auth.user.id));
    }
    let role = q.role.filter(|r| ["admin", "reseller", "user"].contains(&r.as_str()));
    if let Some(r) = &role {
        sql.push_str(&format!(" AND role = '{r}'"));
    }
    let name = q.username.map(|n| n.trim().to_lowercase()).unwrap_or_default();
    if !name.is_empty() {
        sql.push_str(" AND username = ?1");
    }
    sql.push_str(" ORDER BY username");
    let mut st = conn.prepare(&sql)?;
    let users: Vec<User> = if name.is_empty() {
        st.query_map([], user_from_row)?.collect::<Result<_, _>>()?
    } else {
        st.query_map([&name], user_from_row)?.collect::<Result<_, _>>()?
    };
    let out = users.iter().map(|u| account_json(&conn, u, false)).collect::<Result<Vec<_>, _>>()?;
    Ok(Json(Value::Array(out)))
}

pub async fn get_one(State(app): State<App>, auth: Auth, Path(id): Path<i64>) -> Res {
    let conn = app.db.get();
    let u = load_user(&conn, id)?.ok_or_else(not_found)?;
    if !auth.can_manage(&u) && u.id != auth.user.id {
        return Err(forbidden());
    }
    let mut v = account_json(&conn, &u, true)?;
    v["package_limits"] = match u.package_id {
        Some(p) => package_json(&conn, p)?,
        None => Value::Null,
    };
    Ok(Json(v))
}

#[derive(Deserialize)]
pub struct CreateBody {
    username: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    password: String,
    role: String,
    #[serde(default)]
    package_id: Option<i64>,
    /// Features turned off for this account only (on top of its package).
    #[serde(default)]
    off: Vec<String>,
}

pub async fn create(State(app): State<App>, auth: Auth, Json(b): Json<CreateBody>) -> Res {
    let generated = b.password.is_empty();
    let password = if generated { random_password(24) } else { b.password.clone() };
    let new = NewAccount { username: b.username, email: b.email, password: password.clone(), role: b.role, package_id: b.package_id, off: b.off, personal_of: None };
    let (id, warning) = create_account(&app, &auth, new).await?;
    Ok(Json(json!({ "id": id, "password": if generated { Some(password) } else { None }, "warning": warning })))
}

/// What `create_account` needs; `password` is the plain password to set.
pub struct NewAccount {
    pub username: String,
    pub email: String,
    pub password: String,
    pub role: String,
    pub package_id: Option<i64>,
    pub off: Vec<String>,
    /// For a personal account: the admin or reseller it belongs to.
    pub personal_of: Option<i64>,
}

/// Creates an account for the signed-in admin or reseller: checks, the database row,
/// the Linux user for a hosting account, its limits and the addon event.
/// Returns the new id and a warning from applying the limits, if any.
pub async fn create_account(app: &App, auth: &Auth, b: NewAccount) -> Result<(i64, Option<String>), ApiError> {
    auth.require_manager()?;
    let username = b.username.trim().to_lowercase();
    if !valid_username(&username) {
        return Err(bad("Usernames are 3 to 16 lowercase letters or digits, starting with a letter, and not a reserved name"));
    }
    if !["admin", "reseller", "user"].contains(&b.role.as_str()) {
        return Err(bad("Invalid role"));
    }
    if auth.is_reseller() && b.role != "user" {
        return Err(forbidden());
    }
    let email = b.email.trim().to_string();
    if !email.is_empty() && !email.contains('@') {
        return Err(bad("Invalid email address"));
    }
    auth::check_password_strength(&b.password)?;
    let hash = auth::hash_async(b.password).await?;
    let system = b.role == "user";
    let labels = if auth.is_reseller() { limit_labels().await } else { BTreeMap::new() };

    let id = {
        let conn = app.db.get();
        let package_id = if b.role == "admin" {
            None
        } else {
            let p = load_package(&conn, b.package_id.ok_or_else(|| bad("Pick a package"))?)?.ok_or_else(|| bad("Unknown package"))?;
            if !can_use_package(auth, &p) || p.kind != b.role {
                return Err(bad("This package cannot be used for this account"));
            }
            if auth.is_reseller() {
                check_reseller_room(&conn, &auth.user, &p, None, true, &labels)?;
            }
            Some(p.id)
        };
        let parent = if auth.is_reseller() { Some(auth.user.id) } else { None };
        conn.execute(
            "INSERT INTO users (username, email, password_hash, role, parent_id, package_id, system_user, created_at, off, personal_of) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![username, email, hash, b.role, parent, package_id, system as i64, now(), parse_off(&b.off.join(",")).join(","), b.personal_of],
        )
        .map_err(|e| {
            let m = e.to_string();
            if m.contains("personal_of") {
                bad("You already have a personal account")
            } else if m.contains("UNIQUE") {
                bad("This username is taken")
            } else {
                ApiError::from(e)
            }
        })?;
        let id = conn.last_insert_rowid();
        (id, package_id)
    };

    let mut warning = None;
    if system {
        // Longer than a quick call: on a busy disk (just after install, for example) useradd can be slow.
        if let Err(e) = proto::call(&Req::UserCreate { name: username.clone() }, std::time::Duration::from_secs(90)).await {
            app.db.get().execute("DELETE FROM users WHERE id = ?1", [id.0])?;
            return Err(agent_err(e));
        }
        warning = apply_limits(&app.db, &username, id.1).await.unwrap_or_else(Some);
    }
    if system {
        let limits = id.1.and_then(|p| load_package(&app.db.get(), p).ok().flatten()).map(|p| pkg_json(&p)).unwrap_or(Value::Null);
        addons::emit("account.created", json!({ "username": username, "role": b.role, "email": email, "home": addons::home(&username), "package": limits }));
    }
    auth.audit(&app.db, "account_create", &username);
    Ok((id.0, warning))
}

#[derive(Deserialize)]
pub struct UpdateBody {
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    package_id: Option<i64>,
    #[serde(default)]
    off: Option<Vec<String>>,
}

pub async fn update(State(app): State<App>, auth: Auth, Path(id): Path<i64>, Json(b): Json<UpdateBody>) -> Res {
    let target = load_user(&app.db.get(), id)?.ok_or_else(not_found)?;
    if !auth.can_manage(&target) {
        return Err(forbidden());
    }
    if let Some(off) = &b.off {
        // Only ever removes features: what is off above stays off whatever is sent.
        let new = parse_off(&off.join(",")).join(",");
        let conn = app.db.get();
        let old: String = conn.query_row("SELECT off FROM users WHERE id = ?1", [id], |r| r.get(0)).unwrap_or_default();
        let changed = new != parse_off(&old).join(",");
        conn.execute("UPDATE users SET off = ?1 WHERE id = ?2", params![new, id])?;
        if changed {
            emit_features(&conn, &[id]);
        }
    }
    if let Some(email) = &b.email {
        let email = email.trim();
        if !email.is_empty() && !email.contains('@') {
            return Err(bad("Invalid email address"));
        }
        app.db.get().execute("UPDATE users SET email = ?1 WHERE id = ?2", params![email, id])?;
    }
    if let Some(pw) = b.password.filter(|p| !p.is_empty()) {
        auth::check_password_strength(&pw)?;
        let h = auth::hash_async(pw).await?;
        let conn = app.db.get();
        conn.execute("UPDATE users SET password_hash = ?1 WHERE id = ?2", params![h, id])?;
        conn.execute("DELETE FROM sessions WHERE user_id = ?1", [id])?;
        conn.execute("DELETE FROM api_tokens WHERE user_id = ?1", [id])?;
        conn.execute("DELETE FROM sso_codes WHERE user_id = ?1", [id])?;
        drop(conn);
        auth.audit(&app.db, "password_reset", &target.username);
    }
    let mut warning = None;
    if let Some(pid) = b.package_id.filter(|p| Some(*p) != target.package_id) {
        let labels = if auth.is_reseller() { limit_labels().await } else { BTreeMap::new() };
        {
            let conn = app.db.get();
            let p = load_package(&conn, pid)?.ok_or_else(|| bad("Unknown package"))?;
            if !can_use_package(&auth, &p) || p.kind != target.role {
                return Err(bad("This package cannot be used for this account"));
            }
            if auth.is_reseller() {
                check_reseller_room(&conn, &auth.user, &p, target.package_id, false, &labels)?;
            }
            conn.execute("UPDATE users SET package_id = ?1 WHERE id = ?2", params![pid, id])?;
        }
        if target.system_user {
            warning = apply_limits(&app.db, &target.username, Some(pid)).await.map_err(agent_err)?;
            let limits = load_package(&app.db.get(), pid)?.map(|p| pkg_json(&p)).unwrap_or(Value::Null);
            addons::emit("account.package_changed", json!({ "username": target.username, "home": addons::home(&target.username), "package": limits }));
            emit_features(&app.db.get(), &[id]);
        }
        auth.audit(&app.db, "package_change", &target.username);
    }
    Ok(Json(json!({ "ok": true, "warning": warning })))
}

/// The account plus, for a reseller, every account it created.
fn with_children(conn: &Connection, u: &User) -> Result<Vec<User>, ApiError> {
    let mut out = vec![u.clone()];
    if u.role == "reseller" {
        let mut st = conn.prepare(&format!("SELECT {USER_COLS} FROM users WHERE parent_id = ?1"))?;
        out.extend(st.query_map([u.id], user_from_row)?.collect::<Result<Vec<_>, _>>()?);
    }
    Ok(out)
}

/// Who suspended an account, and the reseller it was suspended with.
fn suspension(conn: &Connection, id: i64) -> rusqlite::Result<(Option<i64>, Option<i64>)> {
    conn.query_row("SELECT suspended_by, suspended_via FROM users WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
}

/// A reseller lifts only the suspensions it made itself: not the admin's, nor one whose
/// author is unknown or gone.
fn may_unsuspend(conn: &Connection, auth: &Auth, id: i64) -> Result<(), ApiError> {
    if auth.is_admin() {
        return Ok(());
    }
    let status: String = conn.query_row("SELECT status FROM users WHERE id = ?1", [id], |r| r.get(0))?;
    if status != "suspended" || suspension(conn, id)?.0 == Some(auth.user.id) {
        return Ok(());
    }
    Err(ApiError(StatusCode::FORBIDDEN, "The server admin suspended this account, and only they can lift it".into()))
}

async fn set_status(app: &App, auth: &Auth, id: i64, suspend: bool) -> Res {
    let (target, all) = {
        let conn = app.db.get();
        let target = load_user(&conn, id)?.ok_or_else(not_found)?;
        if !auth.can_manage(&target) || target.id == auth.user.id {
            return Err(forbidden());
        }
        if !suspend {
            may_unsuspend(&conn, auth, id)?;
        }
        let all = with_children(&conn, &target)?;
        (target, all)
    };
    let status = if suspend { "suspended" } else { "active" };
    for u in &all {
        let child = u.id != target.id;
        if child {
            let via = suspension(&app.db.get(), u.id)?.1;
            // Suspending a reseller leaves accounts already suspended as they are; lifting it
            // only brings back those that were suspended with the reseller.
            if (suspend && u.status == "suspended") || (!suspend && via != Some(target.id)) {
                continue;
            }
        }
        if u.system_user {
            let req = if suspend { Req::UserSuspend { name: u.username.clone() } } else { Req::UserUnsuspend { name: u.username.clone() } };
            proto::quick(req).await.map_err(agent_err)?;
            addons::emit(if suspend { "account.suspended" } else { "account.unsuspended" }, json!({ "username": u.username, "home": addons::home(&u.username) }));
        }
        let conn = app.db.get();
        conn.execute("UPDATE users SET status = ?1 WHERE id = ?2", params![status, u.id])?;
        if suspend {
            // The admin's suspension is never replaced by a reseller's.
            if u.status != "suspended" || auth.is_admin() {
                conn.execute("UPDATE users SET suspended_by = ?1, suspended_via = ?2 WHERE id = ?3", params![auth.user.id, child.then_some(target.id), u.id])?;
            }
            conn.execute("DELETE FROM sessions WHERE user_id = ?1", [u.id])?;
        } else {
            conn.execute("UPDATE users SET suspended_by = NULL, suspended_via = NULL WHERE id = ?1", [u.id])?;
        }
    }
    auth.audit(&app.db, if suspend { "suspend" } else { "unsuspend" }, &target.username);
    ok()
}

pub async fn suspend(State(app): State<App>, auth: Auth, Path(id): Path<i64>) -> Res {
    set_status(&app, &auth, id, true).await
}

pub async fn unsuspend(State(app): State<App>, auth: Auth, Path(id): Path<i64>) -> Res {
    set_status(&app, &auth, id, false).await
}

pub async fn remove(State(app): State<App>, auth: Auth, Path(id): Path<i64>) -> Res {
    let target = {
        let conn = app.db.get();
        let target = load_user(&conn, id)?.ok_or_else(not_found)?;
        if !auth.can_manage(&target) || target.id == auth.user.id {
            return Err(forbidden());
        }
        if target.role == "reseller" {
            let n: i64 = conn.query_row("SELECT COUNT(*) FROM users WHERE parent_id = ?1", [id], |r| r.get(0))?;
            if n > 0 {
                return Err(bad("Delete or move this reseller's accounts first"));
            }
        }
        if target.role == "admin" {
            let n: i64 = conn.query_row("SELECT COUNT(*) FROM users WHERE role = 'admin'", [], |r| r.get(0))?;
            if n <= 1 {
                return Err(bad("The last admin cannot be deleted"));
            }
        }
        target
    };
    let domains: Vec<String> = {
        let conn = app.db.get();
        let mut st = conn.prepare("SELECT name FROM domains WHERE user_id = ?1 ORDER BY kind = 'domain', name")?;
        let rows = st.query_map([id], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
        rows
    };
    if target.system_user {
        if let Err(e) = proto::quick(Req::UserDelete { name: target.username.clone() }).await {
            if !e.contains("No such system user") {
                return Err(agent_err(e));
            }
        }
    }
    let conn = app.db.get();
    conn.execute("DELETE FROM packages WHERE owner_id = ?1", [id])?;
    conn.execute("DELETE FROM users WHERE id = ?1", [id])?;
    drop(conn);
    if target.system_user {
        addons::emit("account.deleted", json!({ "username": target.username, "home": addons::home(&target.username), "domains": domains }));
    }
    auth.audit(&app.db, "account_delete", &target.username);
    ok()
}

#[cfg(test)]
mod reseller_tests {
    use super::*;

    #[test]
    fn totals_and_suspensions() {
        let dir = std::env::temp_dir().join(format!("lp-resel-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = db::Db::open(dir.join("p.db").to_str().unwrap()).unwrap();
        let conn = db.get();
        conn.execute_batch(
            "INSERT INTO packages (id, kind, name, disk_mb, created_at) VALUES (1,'reseller','r',300,0);
             INSERT INTO packages (id, owner_id, kind, name, disk_mb, created_at) VALUES (2,NULL,'user','tiny',100,0);
             INSERT INTO users (id, username, password_hash, role, created_at) VALUES (1,'adm','x','admin',0);
             INSERT INTO users (id, username, password_hash, role, package_id, created_at) VALUES (2,'res','x','reseller',1,0);
             INSERT INTO users (id, username, password_hash, role, parent_id, package_id, created_at) VALUES (3,'one','x','user',2,2,0),(4,'two','x','user',2,2,0),(5,'three','x','user',2,2,0);",
        )
        .unwrap();
        let user = |id| load_user(&conn, id).unwrap().unwrap();
        let disk = |mb| Limits { disk_mb: mb, ..Default::default() };
        assert!(check_reseller_totals(&conn, &user(2), 2, &disk(100)).is_ok());
        assert!(check_reseller_totals(&conn, &user(2), 2, &disk(300)).is_err());

        let auth = |id| Auth { user: user(id), impersonator: None, session_id: None, ip: String::new(), off: Vec::new() };
        conn.execute("UPDATE users SET status = 'suspended', suspended_by = 1 WHERE id = 3", []).unwrap();
        conn.execute("UPDATE users SET status = 'suspended', suspended_by = 2 WHERE id = 4", []).unwrap();
        conn.execute("UPDATE users SET status = 'suspended', suspended_by = NULL WHERE id = 5", []).unwrap();
        assert!(may_unsuspend(&conn, &auth(2), 3).is_err());
        assert!(may_unsuspend(&conn, &auth(2), 4).is_ok());
        // No known author: only the admin.
        assert!(may_unsuspend(&conn, &auth(2), 5).is_err());
        assert!(may_unsuspend(&conn, &auth(1), 5).is_ok());
        assert!(may_unsuspend(&conn, &auth(1), 3).is_ok());
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
