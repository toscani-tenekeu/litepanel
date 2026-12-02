//! Usage per account: disk (from the quotas) and traffic per month (bytes sent, from the sites'
//! nginx access logs). A background job refreshes both every few minutes; the API only reads the
//! stored values, so no request runs `quota` or reads a log.

use super::*;
use crate::proto::{self, Req};
use rusqlite::Connection;
use std::time::Duration;

const EVERY: Duration = Duration::from_secs(300);
const MB: i64 = 1024 * 1024;

/// "2026-12" for a unix time.
pub fn month_of(t: i64) -> String {
    // Civil date from days since 1970 (Howard Hinnant's algorithm).
    let z = t.div_euclid(86400) + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}", if m <= 2 { y + 1 } else { y }, m)
}

pub async fn usage_loop(db: Db) {
    tokio::time::sleep(Duration::from_secs(20)).await;
    loop {
        refresh_disk(&db).await;
        refresh_traffic(&db).await;
        tokio::time::sleep(EVERY).await;
    }
}

async fn refresh_disk(db: &Db) {
    let users: Vec<(i64, String)> = {
        let conn = db.get();
        let Ok(mut st) = conn.prepare("SELECT id, username FROM users WHERE system_user = 1") else { return };
        let Ok(rows) = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))) else { return };
        rows.flatten().collect()
    };
    if users.is_empty() {
        return;
    }
    let names: Vec<String> = users.iter().map(|u| u.1.clone()).collect();
    let Ok(v) = proto::call(&Req::UsageAll { names }, Duration::from_secs(120)).await else { return };
    let conn = db.get();
    for (id, name) in users {
        let u = &v[&name];
        if u.is_null() {
            continue;
        }
        let _ = conn.execute(
            "INSERT INTO disk_usage (user_id, disk_mb, inodes, at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(user_id) DO UPDATE SET disk_mb = ?2, inodes = ?3, at = ?4",
            params![id, u["disk_mb"].as_i64().unwrap_or(0), u["inodes"].as_i64().unwrap_or(0), crate::util::now()],
        );
    }
}

async fn refresh_traffic(db: &Db) {
    // site -> owner, and where each log was read up to
    let (pos, owner): (Vec<(String, u64, u64)>, HashMap<String, i64>) = {
        let conn = db.get();
        let mut owner = HashMap::new();
        let mut pos = Vec::new();
        if let Ok(mut st) = conn.prepare(
            "SELECT d.name, d.user_id, COALESCE(p.inode, 0), COALESCE(p.offset, 0) FROM domains d
             JOIN users u ON u.id = d.user_id LEFT JOIN traffic_pos p ON p.domain = d.name WHERE u.system_user = 1",
        ) {
            if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?))) {
                for (d, uid, ino, off) in rows.flatten() {
                    owner.insert(d.clone(), uid);
                    pos.push((d, ino as u64, off as u64));
                }
            }
        }
        (pos, owner)
    };
    if pos.is_empty() {
        return;
    }
    let Ok(v) = proto::call(&Req::TrafficScan { pos }, Duration::from_secs(120)).await else { return };
    let Some(map) = v.as_object() else { return };
    let conn = db.get();
    for (d, r) in map {
        let Some(uid) = owner.get(d) else { continue };
        let _ = conn.execute(
            "INSERT INTO traffic_pos (domain, inode, offset) VALUES (?1, ?2, ?3)
             ON CONFLICT(domain) DO UPDATE SET inode = ?2, offset = ?3",
            params![d, r["inode"].as_i64().unwrap_or(0), r["offset"].as_i64().unwrap_or(0)],
        );
        if let Some(months) = r["months"].as_object() {
            for (m, b) in months {
                let _ = conn.execute(
                    "INSERT INTO traffic (user_id, month, bytes) VALUES (?1, ?2, ?3)
                     ON CONFLICT(user_id, month) DO UPDATE SET bytes = bytes + ?3",
                    params![uid, m, b.as_i64().unwrap_or(0)],
                );
            }
        }
    }
    check_limits(&conn);
}

/// Tells the addons once per account and month when its traffic passes the package limit.
fn check_limits(conn: &Connection) {
    let month = month_of(crate::util::now());
    let Ok(mut st) = conn.prepare(
        "SELECT u.id, u.username, p.bandwidth_mb, t.bytes FROM traffic t
         JOIN users u ON u.id = t.user_id JOIN packages p ON p.id = u.package_id
         WHERE t.month = ?1 AND t.notified = 0 AND p.bandwidth_mb > 0 AND t.bytes >= p.bandwidth_mb * 1048576",
    ) else {
        return;
    };
    let rows: Vec<(i64, String, i64, i64)> = match st.query_map([&month], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))) {
        Ok(r) => r.flatten().collect(),
        Err(_) => return,
    };
    for (id, name, limit, bytes) in rows {
        let _ = conn.execute("UPDATE traffic SET notified = 1 WHERE user_id = ?1 AND month = ?2", params![id, month]);
        addons::emit(
            "account.bandwidth_exceeded",
            json!({ "username": name, "home": addons::home(&name), "month": month, "used_mb": bytes / MB, "limit_mb": limit }),
        );
    }
}

/// Stored usage of one account for the API: disk (null until first read), this month's traffic
/// and, if asked, the last months.
pub fn usage_json(conn: &Connection, user_id: i64, with_history: bool) -> Value {
    let month = month_of(crate::util::now());
    let disk: Option<(i64, i64, i64)> = conn
        .query_row("SELECT disk_mb, inodes, at FROM disk_usage WHERE user_id = ?1", [user_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()
        .ok()
        .flatten();
    let bytes: i64 = conn.query_row("SELECT bytes FROM traffic WHERE user_id = ?1 AND month = ?2", params![user_id, month], |r| r.get(0)).unwrap_or(0);
    let mut v = json!({
        "disk_mb": disk.map(|d| d.0),
        "inodes": disk.map(|d| d.1),
        "at": disk.map(|d| d.2),
        "month": month,
        "bandwidth_mb": bytes / MB,
    });
    if with_history {
        let mut hist = Vec::new();
        if let Ok(mut st) = conn.prepare("SELECT month, bytes FROM traffic WHERE user_id = ?1 ORDER BY month DESC LIMIT 6") {
            if let Ok(rows) = st.query_map([user_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
                for (m, b) in rows.flatten() {
                    hist.push(json!({ "month": m, "bandwidth_mb": b / MB }));
                }
            }
        }
        v["history"] = json!(hist);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::month_of;

    #[test]
    fn months() {
        assert_eq!(month_of(0), "1970-01");
        assert_eq!(month_of(1_796_171_000), "2026-12");
        assert_eq!(month_of(1_709_251_200), "2024-03");
    }
}
