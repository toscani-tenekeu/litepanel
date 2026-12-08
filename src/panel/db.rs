//! SQLite storage. One connection behind a mutex: queries take microseconds,
//! so this is faster and lighter than a pool for a control panel.

use rusqlite::{params, Connection, OptionalExtension};
use std::sync::{Arc, Mutex, MutexGuard};

pub const DB_PATH: &str = "/var/lib/litepanel/panel.db";

#[derive(Clone)]
pub struct Db(Arc<Mutex<Connection>>);

impl Db {
    pub fn open(path: &str) -> Result<Db, String> {
        // Setting up a brand-new file can meet another process doing the same (SQLite
        // does not wait while the journal mode changes): try again for a few seconds.
        let mut tries = 0;
        loop {
            match Self::open_once(path) {
                Err(e) if tries < 50 && (e.contains("locked") || e.contains("busy")) => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                r => return r,
            }
        }
    }

    fn open_once(path: &str) -> Result<Db, String> {
        let conn = Connection::open(path).map_err(|e| format!("open {path}: {e}"))?;
        conn.execute_batch(
            // The timeout first, so a second process waits instead of failing.
            "PRAGMA busy_timeout=5000; PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;
             PRAGMA foreign_keys=ON; PRAGMA temp_store=MEMORY;",
        )
        .map_err(|e| e.to_string())?;
        migrate(&conn)?;
        Ok(Db(Arc::new(Mutex::new(conn))))
    }

    pub fn get(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

const MIGRATIONS: &[&str] = &[
    // 1: core schema
    "
    CREATE TABLE packages (
        id INTEGER PRIMARY KEY,
        owner_id INTEGER,
        kind TEXT NOT NULL CHECK (kind IN ('user','reseller')),
        name TEXT NOT NULL,
        disk_mb INTEGER NOT NULL DEFAULT 0,
        bandwidth_mb INTEGER NOT NULL DEFAULT 0,
        domains INTEGER NOT NULL DEFAULT 0,
        subdomains INTEGER NOT NULL DEFAULT 0,
        aliases INTEGER NOT NULL DEFAULT 0,
        inodes INTEGER NOT NULL DEFAULT 0,
        cpu_pct INTEGER NOT NULL DEFAULT 0,
        ram_mb INTEGER NOT NULL DEFAULT 0,
        max_users INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL,
        UNIQUE (owner_id, name)
    );
    CREATE TABLE users (
        id INTEGER PRIMARY KEY,
        username TEXT NOT NULL UNIQUE,
        email TEXT NOT NULL DEFAULT '',
        password_hash TEXT NOT NULL,
        role TEXT NOT NULL CHECK (role IN ('admin','reseller','user')),
        parent_id INTEGER REFERENCES users(id),
        package_id INTEGER REFERENCES packages(id),
        status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','suspended')),
        totp_secret TEXT,
        totp_enabled INTEGER NOT NULL DEFAULT 0,
        system_user INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL
    );
    CREATE INDEX users_parent ON users(parent_id);
    CREATE TABLE sessions (
        id INTEGER PRIMARY KEY,
        token_hash TEXT NOT NULL UNIQUE,
        user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        impersonator_id INTEGER REFERENCES users(id) ON DELETE CASCADE,
        ip TEXT NOT NULL DEFAULT '',
        user_agent TEXT NOT NULL DEFAULT '',
        created_at INTEGER NOT NULL,
        last_seen INTEGER NOT NULL
    );
    CREATE TABLE api_tokens (
        id INTEGER PRIMARY KEY,
        user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        name TEXT NOT NULL,
        token_hash TEXT NOT NULL UNIQUE,
        scope TEXT NOT NULL CHECK (scope IN ('read','write')),
        created_at INTEGER NOT NULL,
        last_used INTEGER
    );
    CREATE TABLE domains (
        id INTEGER PRIMARY KEY,
        user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        name TEXT NOT NULL UNIQUE,
        kind TEXT NOT NULL CHECK (kind IN ('domain','subdomain','alias')),
        parent_id INTEGER REFERENCES domains(id) ON DELETE CASCADE,
        created_at INTEGER NOT NULL
    );
    CREATE INDEX domains_user ON domains(user_id);
    CREATE TABLE audit (
        id INTEGER PRIMARY KEY,
        ts INTEGER NOT NULL,
        actor_id INTEGER,
        actor TEXT NOT NULL,
        as_user TEXT,
        action TEXT NOT NULL,
        target TEXT NOT NULL DEFAULT '',
        ip TEXT NOT NULL DEFAULT ''
    );
    CREATE INDEX audit_ts ON audit(ts);
    CREATE TABLE tasks (
        id INTEGER PRIMARY KEY,
        kind TEXT NOT NULL,
        title TEXT NOT NULL,
        status TEXT NOT NULL CHECK (status IN ('queued','running','done','failed')),
        log TEXT NOT NULL DEFAULT '',
        created_by TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        finished_at INTEGER
    );
    CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
    CREATE TABLE firewall_rules (
        id INTEGER PRIMARY KEY,
        kind TEXT NOT NULL CHECK (kind IN ('tcp','udp','block')),
        value TEXT NOT NULL,
        note TEXT NOT NULL DEFAULT '',
        UNIQUE (kind, value)
    );
    ",
    // 2: one-time sign-in links for billing systems.
    "
    CREATE TABLE sso_codes (
        code_hash TEXT PRIMARY KEY,
        user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        created_by INTEGER NOT NULL,
        expires_at INTEGER NOT NULL
    );
    ",
    // 3: features a package turns off (addon ids and "terminal"), comma separated.
    "ALTER TABLE packages ADD COLUMN off TEXT NOT NULL DEFAULT ''",
    // 4: features turned off for one account, on top of its package.
    "ALTER TABLE users ADD COLUMN off TEXT NOT NULL DEFAULT ''",
    // 5: tasks can be stopped ("cancelled").
    "
    CREATE TABLE tasks_new (
        id INTEGER PRIMARY KEY,
        kind TEXT NOT NULL,
        title TEXT NOT NULL,
        status TEXT NOT NULL CHECK (status IN ('queued','running','done','failed','cancelled')),
        log TEXT NOT NULL DEFAULT '',
        created_by TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        finished_at INTEGER
    );
    INSERT INTO tasks_new SELECT id, kind, title, status, log, created_by, created_at, finished_at FROM tasks;
    DROP TABLE tasks;
    ALTER TABLE tasks_new RENAME TO tasks
    ",
    // 6: tasks belong to whoever started them; an addon's background job is a systemd unit.
    "ALTER TABLE tasks ADD COLUMN user_id INTEGER; ALTER TABLE tasks ADD COLUMN unit TEXT",
    // 7: limits that addons declare ({"vps": 2}); 0 or missing means unlimited.
    "ALTER TABLE packages ADD COLUMN limits TEXT NOT NULL DEFAULT '{}'",
    // 8: usage. Traffic per account and month (bytes sent, from the sites' access logs), where
    // the log reading stopped per site, and the last disk use read from the quotas.
    "
    CREATE TABLE traffic (
        user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        month TEXT NOT NULL,
        bytes INTEGER NOT NULL DEFAULT 0,
        notified INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (user_id, month)
    );
    CREATE TABLE traffic_pos (domain TEXT PRIMARY KEY, inode INTEGER NOT NULL, offset INTEGER NOT NULL);
    CREATE TABLE disk_usage (
        user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
        disk_mb INTEGER NOT NULL,
        inodes INTEGER NOT NULL,
        at INTEGER NOT NULL
    )
    ",
    // 9: an admin's or reseller's own hosting account ("personal account"), one per manager.
    "
    ALTER TABLE users ADD COLUMN personal_of INTEGER REFERENCES users(id) ON DELETE SET NULL;
    CREATE UNIQUE INDEX users_personal_of ON users(personal_of)
    ",
    // 10: who suspended an account (and through which reseller), and sessions opened by a
    // one-time sign-in link.
    "
    ALTER TABLE users ADD COLUMN suspended_by INTEGER;
    ALTER TABLE users ADD COLUMN suspended_via INTEGER;
    ALTER TABLE sessions ADD COLUMN sso INTEGER NOT NULL DEFAULT 0;
    UPDATE users SET suspended_via = parent_id
      WHERE status = 'suspended' AND parent_id IN (SELECT id FROM users WHERE status = 'suspended')
    ",
];

/// Brings the schema up to date. Several processes can open a new database at once
/// (the installer starts the panel, then runs `create-admin`), so each step takes the
/// write lock first and checks the version again inside it.
fn migrate(conn: &Connection) -> Result<(), String> {
    for (i, sql) in MIGRATIONS.iter().enumerate() {
        let target = i as i64 + 1;
        let current: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(|e| e.to_string())?;
        if current >= target {
            continue;
        }
        conn.execute_batch("BEGIN IMMEDIATE").map_err(|e| format!("migration {target}: {e}"))?;
        let step = (|| {
            let now: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
            if now < target {
                conn.execute_batch(&format!("{sql}; PRAGMA user_version = {target};"))?;
            }
            Ok::<_, rusqlite::Error>(())
        })();
        match step {
            Ok(()) => conn.execute_batch("COMMIT").map_err(|e| format!("migration {target}: {e}"))?,
            Err(e) => {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(format!("migration {target}: {e}"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn migrations_from_two_processes() {
        let dir = std::env::temp_dir().join(format!("lp-mig-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("panel.db");
        let p = path.to_str().unwrap().to_string();
        // Two connections race on a new database; both must succeed.
        let a = std::thread::spawn({ let p = p.clone(); move || super::Db::open(&p).map(|_| ()) });
        let b = std::thread::spawn({ let p = p.clone(); move || super::Db::open(&p).map(|_| ()) });
        let (ra, rb) = (a.join().unwrap(), b.join().unwrap());
        assert!(ra.is_ok() && rb.is_ok(), "{ra:?} {rb:?}");
        assert!(super::Db::open(&p).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

pub fn setting(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional().ok().flatten()
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) {
    let _ = conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    );
}
