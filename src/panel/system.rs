//! Server management: live stats, services, firewall, updates, settings, audit.

use super::*;
use crate::proto::{self, Req};
use crate::util::{valid_hostname, valid_ip};
use axum::extract::{Path, Query, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use serde::Deserialize;
use std::convert::Infallible;
use std::time::Duration;

// ---------- live stats (read straight from /proc, no root needed) ----------

#[derive(Default, Clone, Copy)]
struct Sample {
    cpu_total: u64,
    cpu_idle: u64,
    rx: u64,
    tx: u64,
    at: f64,
}

fn read_sample() -> Sample {
    let mut s = Sample { at: std::time::UNIX_EPOCH.elapsed().map(|d| d.as_secs_f64()).unwrap_or(0.0), ..Default::default() };
    if let Ok(stat) = std::fs::read_to_string("/proc/stat")
        && let Some(l) = stat.lines().next() {
            let v: Vec<u64> = l.split_whitespace().skip(1).take(8).filter_map(|x| x.parse().ok()).collect();
            if v.len() >= 5 {
                s.cpu_total = v.iter().sum();
                s.cpu_idle = v[3] + v[4];
            }
        }
    if let Ok(net) = std::fs::read_to_string("/proc/net/dev") {
        for l in net.lines().skip(2) {
            let Some((iface, rest)) = l.split_once(':') else { continue };
            let iface = iface.trim();
            if iface == "lo" || iface.starts_with("veth") {
                continue;
            }
            let v: Vec<u64> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            if v.len() >= 9 {
                s.rx += v[0];
                s.tx += v[8];
            }
        }
    }
    s
}

fn meminfo() -> (u64, u64, u64, u64) {
    let mut m = std::collections::HashMap::new();
    for l in std::fs::read_to_string("/proc/meminfo").unwrap_or_default().lines() {
        if let Some((k, v)) = l.split_once(':') {
            m.insert(k.to_string(), v.split_whitespace().next().and_then(|x| x.parse::<u64>().ok()).unwrap_or(0) * 1024);
        }
    }
    let g = |k: &str| *m.get(k).unwrap_or(&0);
    (g("MemTotal"), g("MemAvailable"), g("SwapTotal"), g("SwapFree"))
}

fn disk(path: &str) -> (u64, u64) {
    let c = std::ffi::CString::new(path).unwrap();
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return (0, 0);
    }
    let total = st.f_blocks as u64 * st.f_frsize as u64;
    let free = st.f_bavail as u64 * st.f_frsize as u64;
    (total, total.saturating_sub(free))
}

fn snapshot(prev: &Sample, cur: &Sample) -> Value {
    let dt = (cur.cpu_total.saturating_sub(prev.cpu_total)) as f64;
    let di = (cur.cpu_idle.saturating_sub(prev.cpu_idle)) as f64;
    let cpu = if dt > 0.0 { ((dt - di) / dt * 1000.0).round() / 10.0 } else { 0.0 };
    let secs = (cur.at - prev.at).max(0.001);
    let (mt, ma, st, sf) = meminfo();
    let (dtot, dused) = disk("/");
    let load: Vec<f64> = std::fs::read_to_string("/proc/loadavg")
        .unwrap_or_default()
        .split_whitespace()
        .take(3)
        .filter_map(|x| x.parse().ok())
        .collect();
    let uptime = std::fs::read_to_string("/proc/uptime")
        .unwrap_or_default()
        .split_whitespace()
        .next()
        .and_then(|x| x.parse::<f64>().ok())
        .unwrap_or(0.0) as u64;
    json!({
        "cpu": cpu,
        "mem_total": mt, "mem_used": mt.saturating_sub(ma),
        "swap_total": st, "swap_used": st.saturating_sub(sf),
        "disk_total": dtot, "disk_used": dused,
        "load": load,
        "rx_rate": ((cur.rx.saturating_sub(prev.rx)) as f64 / secs) as u64,
        "tx_rate": ((cur.tx.saturating_sub(prev.tx)) as f64 / secs) as u64,
        "uptime": uptime,
    })
}

/// The server's main IPv4 address (the one used to reach the internet).
pub(super) async fn server_ip() -> Option<String> {
    let o = tokio::process::Command::new("ip").args(["-4", "route", "get", "1.1.1.1"]).output().await.ok()?;
    let t = String::from_utf8_lossy(&o.stdout);
    let mut it = t.split_whitespace();
    while let Some(w) = it.next() {
        if w == "src" {
            return it.next().map(str::to_string);
        }
    }
    None
}

fn host_info() -> Value {
    let cpuinfo = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let model = cpuinfo.lines().find(|l| l.starts_with("model name")).and_then(|l| l.split_once(':')).map(|x| x.1.trim().to_string());
    let rel = crate::util::read_env_file("/etc/os-release");
    let field = |k: &str| rel.iter().find(|(n, _)| n == k).map(|x| x.1.clone());
    let os = field("PRETTY_NAME");
    // For the distribution's logo: "ubuntu", "debian", "almalinux", "rocky"...
    let os_id = field("ID");
    json!({
        "hostname": std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default().trim(),
        "kernel": std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default().trim(),
        "os": os,
        "os_id": os_id,
        "cpu_model": model,
        "cpus": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
    })
}

pub async fn stats(auth: Auth) -> Res {
    auth.require_admin()?;
    let a = read_sample();
    tokio::time::sleep(Duration::from_millis(250)).await;
    let b = read_sample();
    Ok(Json(snapshot(&a, &b)))
}

pub async fn stream(auth: Auth) -> Result<Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>>, ApiError> {
    auth.require_admin()?;
    let s = futures_util::stream::unfold((read_sample(), true), |(prev, first)| async move {
        if !first {
            tokio::time::sleep(Duration::from_secs(2)).await;
        } else {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        let cur = read_sample();
        let ev = Event::default().data(snapshot(&prev, &cur).to_string());
        Some((Ok(ev), (cur, false)))
    });
    Ok(Sse::new(s).keep_alive(KeepAlive::default()))
}

// ---------- overview (every level) ----------

pub async fn overview(State(app): State<App>, auth: Auth) -> Res {
    // Everything from the database first, so the lock is released before the agent calls.
    let v = {
    let conn = app.db.get();
    let count = |sql: &str, arg: Option<i64>| -> Result<i64, ApiError> {
        Ok(match arg {
            Some(a) => conn.query_row(sql, [a], |r| r.get(0))?,
            None => conn.query_row(sql, [], |r| r.get(0))?,
        })
    };
    
    match auth.user.role.as_str() {
        "admin" => json!({
            "admins": count("SELECT COUNT(*) FROM users WHERE role='admin'", None)?,
            "resellers": count("SELECT COUNT(*) FROM users WHERE role='reseller'", None)?,
            "users": count("SELECT COUNT(*) FROM users WHERE role='user'", None)?,
            "suspended": count("SELECT COUNT(*) FROM users WHERE status='suspended'", None)?,
            "domains": count("SELECT COUNT(*) FROM domains", None)?,
            "packages": count("SELECT COUNT(*) FROM packages", None)?,
            "host": host_info(),
        }),
        "reseller" => {
            let id = Some(auth.user.id);
            let used = |f: &str| -> Result<i64, ApiError> {
                count(&format!("SELECT COALESCE(SUM(p.{f}),0) FROM users u JOIN packages p ON p.id=u.package_id WHERE u.parent_id=?1"), id)
            };
            json!({
                "users": count("SELECT COUNT(*) FROM users WHERE parent_id=?1", id)?,
                "suspended": count("SELECT COUNT(*) FROM users WHERE parent_id=?1 AND status='suspended'", id)?,
                "domains": count("SELECT COUNT(*) FROM domains d JOIN users u ON u.id=d.user_id WHERE u.parent_id=?1", id)?,
                "packages": count("SELECT COUNT(*) FROM packages WHERE owner_id=?1", id)?,
                "allocated": { "disk_mb": used("disk_mb")?, "bandwidth_mb": used("bandwidth_mb")?, "domains": used("domains")? },
                "package": match auth.user.package_id { Some(p) => accounts::package_json(&conn, p)?, None => Value::Null },
            })
        }
        _ => {
            let id = Some(auth.user.id);
            let ns: Vec<String> = {
                let (a, b) = super::brand::nameservers_for(&conn, &auth.user);
                [a, b].into_iter().filter(|x| !x.is_empty()).collect()
            };
            json!({
                "domains": count("SELECT COUNT(*) FROM domains WHERE user_id=?1 AND kind='domain'", id)?,
                "subdomains": count("SELECT COUNT(*) FROM domains WHERE user_id=?1 AND kind='subdomain'", id)?,
                "aliases": count("SELECT COUNT(*) FROM domains WHERE user_id=?1 AND kind='alias'", id)?,
                "package": match auth.user.package_id { Some(p) => accounts::package_json(&conn, p)?, None => Value::Null },
                "main_domain": conn.query_row("SELECT name FROM domains WHERE user_id=?1 AND kind='domain' ORDER BY id LIMIT 1", [auth.user.id], |r| r.get::<_, String>(0)).optional()?,
                "nameservers": ns,
            })
        }
    }
    };
    let mut v = v;
    // Where the server is, for every role; an account's disk use from its quota.
    v["ip"] = json!(server_ip().await);
    v["hostname"] = json!(std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default().trim());
    if auth.user.role == "user" && auth.user.system_user {
        v["usage"] = proto::quick(Req::UserUsage { name: auth.user.username.clone() }).await.unwrap_or(Value::Null);
        if v["usage"].is_object() {
            v["usage"]["bandwidth_mb"] = super::usage::usage_json(&app.db.get(), auth.user.id, false)["bandwidth_mb"].clone();
        }
    }
    Ok(Json(v))
}

// ---------- services ----------

pub async fn services(auth: Auth) -> Res {
    super::files::need_panel(&auth, "services").await?;
    auth.require_admin()?;
    Ok(Json(proto::quick(Req::ServiceList).await.map_err(agent_err)?))
}

#[derive(Deserialize)]
pub struct LogsQuery {
    #[serde(default)]
    lines: Option<u32>,
}

pub async fn service_logs(auth: Auth, Path(unit): Path<String>, Query(q): Query<LogsQuery>) -> Res {
    super::files::need_panel(&auth, "services").await?;
    auth.require_admin()?;
    let v = proto::quick(Req::ServiceLogs { unit, lines: q.lines.unwrap_or(200) }).await.map_err(agent_err)?;
    Ok(Json(json!({ "log": v })))
}

pub async fn service_action(State(app): State<App>, auth: Auth, Path((unit, action)): Path<(String, String)>) -> Res {
    super::files::need_panel(&auth, "services").await?;
    auth.require_admin()?;
    proto::call(&Req::ServiceAction { unit: unit.clone(), action: action.clone() }, Duration::from_secs(120)).await.map_err(agent_err)?;
    auth.audit(&app.db, &format!("service_{action}"), &unit);
    ok()
}

// ---------- firewall ----------

/// Open TCP ports, open UDP ports, and blocked addresses with their notes.
type FwRules = (Vec<u16>, Vec<u16>, Vec<(String, String)>);

fn fw_rules(conn: &rusqlite::Connection) -> Result<FwRules, ApiError> {
    let mut st = conn.prepare("SELECT kind, value, note FROM firewall_rules ORDER BY id")?;
    let rows: Vec<(String, String, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
    let (mut tcp, mut udp, mut blocked) = (vec![], vec![], vec![]);
    for (k, v, n) in rows {
        match k.as_str() {
            "tcp" => tcp.extend(v.parse::<u16>().ok()),
            "udp" => udp.extend(v.parse::<u16>().ok()),
            _ => blocked.push((v, n)),
        }
    }
    Ok((tcp, udp, blocked))
}

pub async fn firewall(State(app): State<App>, auth: Auth) -> Res {
    super::files::need_panel(&auth, "firewall").await?;
    auth.require_admin()?;
    let status = proto::quick(Req::FirewallStatus).await.map_err(agent_err)?;
    let conn = app.db.get();
    let (tcp, udp, blocked) = fw_rules(&conn)?;
    let enabled = db::setting(&conn, "fw_enabled").as_deref() == Some("1");
    Ok(Json(json!({
        "enabled": enabled,
        "status": status,
        "tcp": tcp, "udp": udp,
        "blocked": blocked.iter().map(|(v, n)| json!({ "value": v, "note": n })).collect::<Vec<_>>(),
    })))
}

#[derive(Deserialize, Clone)]
pub struct Blocked {
    value: String,
    #[serde(default)]
    note: String,
}

#[derive(Deserialize, Clone)]
pub struct FirewallBody {
    enabled: bool,
    #[serde(default)]
    tcp: Vec<u16>,
    #[serde(default)]
    udp: Vec<u16>,
    #[serde(default)]
    blocked: Vec<Blocked>,
}

pub async fn apply_firewall(db: &Db) -> Result<(), String> {
    let (enabled, tcp, udp, blocked) = {
        let conn = db.get();
        let (tcp, udp, blocked) = fw_rules(&conn).map_err(|e| e.1)?;
        (db::setting(&conn, "fw_enabled").as_deref() == Some("1"), tcp, udp, blocked)
    };
    proto::quick(Req::FirewallApply { enabled, tcp, udp, blocked: blocked.into_iter().map(|b| b.0).collect(), trial: false }).await?;
    Ok(())
}

/// The rules being tried (see FirewallApply's trial), saved to the database once confirmed.
static FW_PENDING: std::sync::Mutex<Option<FirewallBody>> = std::sync::Mutex::new(None);

/// True when ip is net, or inside the range net ("203.0.113.0/24").
fn ip_in(ip: &str, net: &str) -> bool {
    use std::net::IpAddr;
    let (addr, bits) = match net.split_once('/') {
        Some((a, b)) => (a, b.parse::<u32>().ok()),
        None => (net, None),
    };
    let (Ok(ip), Ok(addr)) = (ip.parse::<IpAddr>(), addr.parse::<IpAddr>()) else { return false };
    match (ip, addr) {
        (IpAddr::V4(i), IpAddr::V4(a)) => {
            let b = bits.unwrap_or(32).min(32);
            let m = if b == 0 { 0 } else { u32::MAX << (32 - b) };
            u32::from(i) & m == u32::from(a) & m
        }
        (IpAddr::V6(i), IpAddr::V6(a)) => {
            let b = bits.unwrap_or(128).min(128);
            let m = if b == 0 { 0 } else { u128::MAX << (128 - b) };
            u128::from(i) & m == u128::from(a) & m
        }
        _ => false,
    }
}

/// Tries new rules for a minute: the browser confirms (they are kept) or they undo themselves.
pub async fn firewall_save(auth: Auth, client: Client, Json(b): Json<FirewallBody>) -> Res {
    super::files::need_panel(&auth, "firewall").await?;
    auth.require_admin()?;
    if b.tcp.iter().chain(b.udp.iter()).any(|p| *p == 0) {
        return Err(bad("Port 0 is not valid"));
    }
    for x in &b.blocked {
        let v = x.value.trim();
        if !valid_ip(v) {
            return Err(bad(format!("Invalid IP address: {}", x.value)));
        }
        if ip_in(&client.ip, v) {
            return Err(bad(format!("{v} includes your own address ({}). You would lock yourself out.", client.ip)));
        }
    }
    let r = proto::quick(Req::FirewallApply {
        enabled: b.enabled,
        tcp: b.tcp.clone(),
        udp: b.udp.clone(),
        blocked: b.blocked.iter().map(|x| x.value.trim().to_string()).collect(),
        trial: true,
    })
    .await
    .map_err(agent_err)?;
    *FW_PENDING.lock().unwrap() = Some(b);
    Ok(Json(json!({ "trial": r["trial"] })))
}

/// Keeps the rules being tried.
pub async fn firewall_confirm(State(app): State<App>, auth: Auth) -> Res {
    super::files::need_panel(&auth, "firewall").await?;
    auth.require_admin()?;
    proto::quick(Req::FirewallConfirm).await.map_err(agent_err)?;
    let Some(b) = FW_PENDING.lock().unwrap().take() else { return Err(bad("Nothing to keep")) };
    let mut conn = app.db.get();
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM firewall_rules", [])?;
    for p in &b.tcp {
        tx.execute("INSERT OR IGNORE INTO firewall_rules (kind, value) VALUES ('tcp', ?1)", [p.to_string()])?;
    }
    for p in &b.udp {
        tx.execute("INSERT OR IGNORE INTO firewall_rules (kind, value) VALUES ('udp', ?1)", [p.to_string()])?;
    }
    for x in &b.blocked {
        tx.execute("INSERT OR IGNORE INTO firewall_rules (kind, value, note) VALUES ('block', ?1, ?2)", params![x.value.trim(), x.note.trim()])?;
    }
    db::set_setting(&tx, "fw_enabled", if b.enabled { "1" } else { "0" });
    tx.commit()?;
    drop(conn);
    auth.audit(&app.db, if b.enabled { "firewall_save" } else { "firewall_off" }, "");
    ok()
}

/// Undoes the rules being tried, now.
pub async fn firewall_revert(auth: Auth) -> Res {
    super::files::need_panel(&auth, "firewall").await?;
    auth.require_admin()?;
    FW_PENDING.lock().unwrap().take();
    proto::quick(Req::FirewallRevert).await.map_err(agent_err)?;
    ok()
}

#[cfg(test)]
mod tests {
    use super::ip_in;

    #[test]
    fn ranges() {
        assert!(ip_in("203.0.113.7", "203.0.113.0/24"));
        assert!(!ip_in("203.0.114.7", "203.0.113.0/24"));
        assert!(ip_in("203.0.113.7", "203.0.113.7"));
        assert!(ip_in("2001:db8::1", "2001:db8::/32"));
        assert!(!ip_in("2001:db9::1", "2001:db8::/32"));
        assert!(ip_in("10.1.2.3", "0.0.0.0/0"));
        assert!(!ip_in("10.1.2.3", "2001:db8::/32"));
    }
}

// ---------- updates ----------

pub async fn updates(State(app): State<App>, auth: Auth) -> Res {
    super::files::need_panel(&auth, "updates").await?;
    auth.require_admin()?;
    let conn = app.db.get();
    let last = db::setting(&conn, "updates_last").and_then(|s| serde_json::from_str::<Value>(&s).ok()).unwrap_or(Value::Null);
    Ok(Json(last))
}

async fn check_job(db: Db) -> Result<String, String> {
    let v = proto::call(&Req::UpdatesCheck, Duration::from_secs(600)).await?;
    let n = v["packages"].as_array().map(|a| a.len()).unwrap_or(0);
    db::set_setting(&db.get(), "updates_last", &v.to_string());
    Ok(format!("{n} updates available"))
}

pub async fn updates_check(State(app): State<App>, auth: Auth) -> Res {
    super::files::need_panel(&auth, "updates").await?;
    auth.require_admin()?;
    let id = tasks::spawn(&app.db, "updates", "Check for updates", &auth.user.username, check_job(app.db.clone()))?;
    Ok(Json(json!({ "task": id })))
}

#[derive(Deserialize)]
pub struct ApplyBody {
    packages: Vec<String>,
    #[serde(default)]
    confirm_risky: bool,
    /// The admin's own password, needed for risky updates (and panel updates).
    #[serde(default)]
    password: String,
}

/// Risky actions need the signed-in admin to type their password again.
pub async fn confirm_password(app: &App, auth: &Auth, pw: &str) -> Result<(), ApiError> {
    if pw.is_empty() {
        return Err(bad("Enter your password to confirm"));
    }
    let hash: String = app.db.get().query_row("SELECT password_hash FROM users WHERE id = ?1", [auth.user.id], |r| r.get(0))?;
    let pw = pw.to_string();
    let ok = tokio::task::spawn_blocking(move || super::auth::verify_password(&pw, &hash)).await.unwrap_or(false);
    if !ok {
        auth.audit(&app.db, "password_confirm_failed", "");
        return Err(ApiError(StatusCode::FORBIDDEN, "Wrong password".into()));
    }
    Ok(())
}

pub async fn updates_apply(State(app): State<App>, auth: Auth, Json(b): Json<ApplyBody>) -> Res {
    super::files::need_panel(&auth, "updates").await?;
    auth.require_admin()?;
    if b.packages.is_empty() {
        return Err(bad("Select at least one update"));
    }
    // Only updates from the last check, and risky ones only when confirmed.
    let last = db::setting(&app.db.get(), "updates_last").and_then(|s| serde_json::from_str::<Value>(&s).ok()).unwrap_or(Value::Null);
    let known = last["packages"].as_array().cloned().unwrap_or_default();
    let mut risky = Vec::new();
    for name in &b.packages {
        let p = known.iter().find(|p| p["name"].as_str() == Some(name.as_str())).ok_or_else(|| bad(format!("{name} is not in the last check. Check for updates again.")))?;
        if p["level"] == json!("blocked") {
            return Err(bad(format!("{name} can't be updated from the panel: {}", p["blocked"].as_str().unwrap_or("too risky"))));
        }
        if !p["risk"].is_null() {
            risky.push(name.clone());
        }
    }
    if !risky.is_empty() {
        if !b.confirm_risky {
            return Err(bad(format!("These updates need your confirmation: {}", risky.join(", "))));
        }
        confirm_password(&app, &auth, &b.password).await?;
    }
    let db = app.db.clone();
    let n = b.packages.len();
    let packages = b.packages.clone();
    let id = tasks::spawn(&app.db, "updates", &format!("Install {n} update{}", if n == 1 { "" } else { "s" }), &auth.user.username, async move {
        let v = proto::call(&Req::UpdatesApply { packages }, Duration::from_secs(3600)).await?;
        let log = v["log"].as_str().unwrap_or("").to_string();
        let summary = check_job(db).await.unwrap_or_default();
        Ok(format!("{log}\n\n{summary}"))
    })?;
    let target = if risky.is_empty() { format!("{n} safe") } else { format!("{n}, including risky: {}", risky.join(" ")) };
    auth.audit(&app.db, "updates_apply", &target);
    Ok(Json(json!({ "task": id })))
}

// ---------- litePanel itself ----------

pub async fn panel_version(auth: Auth) -> Res {
    auth.require_admin()?;
    Ok(Json(proto::call(&Req::PanelVersions, Duration::from_secs(40)).await.map_err(agent_err)?))
}

#[derive(Deserialize)]
pub struct PanelSwitch {
    #[serde(default)]
    version: String,
    password: String,
}

/// Updates litePanel to the latest release (password needed). The panel restarts.
pub async fn panel_update(State(app): State<App>, auth: Auth, Json(b): Json<PanelSwitch>) -> Res {
    auth.require_admin()?;
    confirm_password(&app, &auth, &b.password).await?;
    let v = proto::call(&Req::PanelVersions, Duration::from_secs(40)).await.map_err(agent_err)?;
    let latest = v["latest"].as_str().ok_or_else(|| bad("Could not reach GitHub to find the latest version"))?.to_string();
    let r = proto::call(&Req::PanelUpdate { version: latest.clone() }, Duration::from_secs(600)).await.map_err(agent_err)?;
    auth.audit(&app.db, "panel_update", &format!("{} -> {latest}", VERSION));
    Ok(Json(r))
}

/// Goes back to one of the two versions kept before (password needed). The panel restarts.
pub async fn panel_rollback(State(app): State<App>, auth: Auth, Json(b): Json<PanelSwitch>) -> Res {
    auth.require_admin()?;
    confirm_password(&app, &auth, &b.password).await?;
    let r = proto::call(&Req::PanelRollback { version: b.version.clone() }, Duration::from_secs(120)).await.map_err(agent_err)?;
    auth.audit(&app.db, "panel_rollback", &format!("{} -> {}", VERSION, b.version));
    Ok(Json(r))
}

pub async fn reboot(State(app): State<App>, auth: Auth) -> Res {
    auth.require_admin()?;
    auth.audit(&app.db, "reboot", "");
    proto::quick(Req::Reboot).await.map_err(agent_err)?;
    ok()
}

// ---------- settings ----------

pub async fn settings(State(app): State<App>, auth: Auth) -> Res {
    auth.require_admin()?;
    let conn = app.db.get();
    let s = |k: &str| db::setting(&conn, k);
    Ok(Json(json!({
        "hostname": host_info()["hostname"],
        "port": crate::util::panel_port(),
        "version": VERSION,
        "tls": {
            "enabled": s("tls_enabled").as_deref() == Some("1"),
            "active": app.tls,
            "domain": s("tls_domain"),
            "email": s("tls_email"),
            "issued_at": s("tls_issued_at").and_then(|x| x.parse::<i64>().ok()),
        },
    })))
}

#[derive(Deserialize)]
pub struct SettingsBody {
    hostname: String,
}

pub async fn settings_save(State(app): State<App>, auth: Auth, Json(b): Json<SettingsBody>) -> Res {
    auth.require_admin()?;
    let h = b.hostname.trim().to_lowercase();
    if !valid_hostname(&h) {
        return Err(bad("Invalid hostname"));
    }
    let previous = host_info()["hostname"].as_str().unwrap_or("").to_string();
    proto::quick(Req::SetHostname { name: h.clone() }).await.map_err(agent_err)?;
    auth.audit(&app.db, "hostname", &h);
    if previous != h {
        crate::panel::addons::emit("server.hostname_changed", json!({ "hostname": h, "previous": previous }));
    }
    ok()
}

#[derive(Deserialize)]
pub struct PortBody {
    port: u16,
}

pub async fn set_port(State(app): State<App>, auth: Auth, Json(b): Json<PortBody>) -> Res {
    auth.require_admin()?;
    proto::quick(Req::SetPanelPort { port: b.port }).await.map_err(agent_err)?;
    // Open the new port in our firewall before the panel moves to it.
    if db::setting(&app.db.get(), "fw_enabled").as_deref() == Some("1") {
        apply_firewall(&app.db).await.map_err(agent_err)?;
    }
    auth.audit(&app.db, "panel_port", &b.port.to_string());
    proto::quick(Req::RestartPanel).await.map_err(agent_err)?;
    ok()
}

#[derive(Deserialize)]
pub struct TlsBody {
    domain: String,
    #[serde(default)]
    email: String,
}

pub async fn enable_tls(State(app): State<App>, auth: Auth, Json(b): Json<TlsBody>) -> Res {
    auth.require_admin()?;
    let domain = b.domain.trim().to_lowercase();
    if !crate::util::valid_domain(&domain) {
        return Err(bad("Enter the domain name that points to this server"));
    }
    let email = b.email.trim().to_string();
    if !email.is_empty() && !email.contains('@') {
        return Err(bad("Invalid email address"));
    }
    let db = app.db.clone();
    let id = tasks::spawn(&app.db, "tls", &format!("HTTPS certificate for {domain}"), &auth.user.username, async move {
        acme::issue(&db, &domain, &email).await?;
        db::set_setting(&db.get(), "tls_enabled", "1");
        proto::quick(Req::RestartPanel).await?;
        Ok(format!("Certificate issued for {domain}. The panel now restarts on HTTPS."))
    })?;
    auth.audit(&app.db, "tls_enable", b.domain.trim());
    Ok(Json(json!({ "task": id })))
}

pub async fn disable_tls(State(app): State<App>, auth: Auth) -> Res {
    auth.require_admin()?;
    db::set_setting(&app.db.get(), "tls_enabled", "0");
    auth.audit(&app.db, "tls_disable", "");
    proto::quick(Req::RestartPanel).await.map_err(agent_err)?;
    ok()
}

// ---------- audit log ----------

#[derive(Deserialize)]
pub struct AuditQuery {
    #[serde(default)]
    q: Option<String>,
    #[serde(default)]
    before: Option<i64>,
}

pub async fn audit(State(app): State<App>, auth: Auth, Query(q): Query<AuditQuery>) -> Res {
    let conn = app.db.get();
    let mut sql = String::from("SELECT a.id, a.ts, a.actor, a.as_user, a.action, a.target, a.ip FROM audit a WHERE a.id < ?1");
    match auth.user.role.as_str() {
        "admin" => {}
        "reseller" => sql.push_str(" AND (a.actor_id = ?2 OR a.actor_id IN (SELECT id FROM users WHERE parent_id = ?2))"),
        _ => sql.push_str(" AND a.actor_id = ?2"),
    }
    let needle = q.q.unwrap_or_default().trim().to_string();
    if !needle.is_empty() {
        sql.push_str(" AND (a.actor LIKE ?3 OR a.action LIKE ?3 OR a.target LIKE ?3 OR a.ip LIKE ?3)");
    }
    sql.push_str(" ORDER BY a.id DESC LIMIT 100");
    let mut st = conn.prepare(&sql)?;
    let before = q.before.unwrap_or(i64::MAX);
    let like = format!("%{needle}%");
    let map = |r: &rusqlite::Row| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "ts": r.get::<_, i64>(1)?, "actor": r.get::<_, String>(2)?,
            "as_user": r.get::<_, Option<String>>(3)?, "action": r.get::<_, String>(4)?,
            "target": r.get::<_, String>(5)?, "ip": r.get::<_, String>(6)? }))
    };
    // SQLite ignores unused numbered parameters only if they are bound in order,
    // so bind exactly the ones the query uses.
    let rows = match (auth.is_admin(), needle.is_empty()) {
        (true, true) => st.query_map(params![before], map)?.collect::<Result<Vec<_>, _>>()?,
        (true, false) => {
            let sql2 = sql.replace("?3", "?2");
            let mut st2 = conn.prepare(&sql2)?;
            st2.query_map(params![before, like], map)?.collect::<Result<Vec<_>, _>>()?
        }
        (false, true) => st.query_map(params![before, auth.user.id], map)?.collect::<Result<Vec<_>, _>>()?,
        (false, false) => st.query_map(params![before, auth.user.id, like], map)?.collect::<Result<Vec<_>, _>>()?,
    };
    Ok(Json(Value::Array(rows)))
}
