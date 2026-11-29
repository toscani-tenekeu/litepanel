//! Command-line tools for the server owner. They work on the database
//! directly, so they still help when the web interface is unreachable.

use crate::panel::{auth, db::Db};
use crate::util::{now, random_password, valid_username};
use rusqlite::{params, OptionalExtension};

/// Run as the panel user when started as root, so SQLite's side files
/// (-wal, -shm) never end up owned by root.
fn drop_to_panel_user() {
    if unsafe { libc::geteuid() } != 0 {
        return;
    }
    let name = std::ffi::CString::new("litepanel").unwrap();
    let pw = unsafe { libc::getpwnam(name.as_ptr()) };
    if pw.is_null() {
        return;
    }
    unsafe {
        let (uid, gid) = ((*pw).pw_uid, (*pw).pw_gid);
        if libc::setgroups(0, std::ptr::null()) != 0 || libc::setgid(gid) != 0 || libc::setuid(uid) != 0 {
            eprintln!("warning: could not switch to the litepanel user");
        }
    }
}

fn open() -> Result<Db, String> {
    drop_to_panel_user();
    let path = std::env::var("LP_DB").unwrap_or_else(|_| crate::panel::db::DB_PATH.to_string());
    Db::open(&path)
}

pub fn create_admin(username: &str) -> Result<(), String> {
    let username = username.trim().to_lowercase();
    if !valid_username(&username) && username != "admin" {
        return Err("usernames are 3 to 16 lowercase letters or digits, starting with a letter".into());
    }
    let db = open()?;
    let conn = db.get();
    let exists: Option<i64> = conn
        .query_row("SELECT id FROM users WHERE username = ?1", [&username], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    if exists.is_some() {
        return Err(format!("{username} already exists (use reset-password)"));
    }
    let pw = random_password(16);
    conn.execute(
        "INSERT INTO users (username, password_hash, role, created_at) VALUES (?1, ?2, 'admin', ?3)",
        params![username, auth::hash_password(&pw)?, now()],
    )
    .map_err(|e| e.to_string())?;
    println!("Admin account created.\n  Username: {username}\n  Password: {pw}");
    Ok(())
}

pub fn reset_password(username: &str, disable_2fa: bool) -> Result<(), String> {
    let db = open()?;
    let conn = db.get();
    let pw = random_password(16);
    let n = conn
        .execute("UPDATE users SET password_hash = ?1 WHERE username = ?2", params![auth::hash_password(&pw)?, username])
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err(format!("no account named {username}"));
    }
    if disable_2fa {
        conn.execute("UPDATE users SET totp_enabled = 0, totp_secret = NULL WHERE username = ?1", [username]).map_err(|e| e.to_string())?;
    }
    conn.execute("DELETE FROM sessions WHERE user_id = (SELECT id FROM users WHERE username = ?1)", [username]).map_err(|e| e.to_string())?;
    println!("New password for {username}: {pw}{}", if disable_2fa { "\n2FA is off for this account." } else { "" });
    Ok(())
}

pub fn accounts() -> Result<(), String> {
    let db = open()?;
    let conn = db.get();
    let mut st = conn
        .prepare("SELECT u.username, u.role, u.status, COALESCE(p.name, ''), COALESCE(r.username, '') FROM users u LEFT JOIN packages p ON p.id = u.package_id LEFT JOIN users r ON r.id = u.parent_id ORDER BY u.role, u.username")
        .map_err(|e| e.to_string())?;
    println!("{:<18}{:<10}{:<11}{:<20}{}", "USERNAME", "ROLE", "STATUS", "PACKAGE", "RESELLER");
    let rows = st
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?)))
        .map_err(|e| e.to_string())?;
    for r in rows.flatten() {
        println!("{:<18}{:<10}{:<11}{:<20}{}", r.0, r.1, r.2, r.3, r.4);
    }
    Ok(())
}

pub async fn status() -> Result<(), String> {
    let agent = crate::proto::quick(crate::proto::Req::Ping).await;
    println!("litePanel {}", crate::panel::VERSION);
    println!("  Panel port: {}", crate::util::panel_port());
    println!("  Agent:      {}", if agent.is_ok() { "running".to_string() } else { format!("not reachable ({})", agent.unwrap_err()) });
    if let Ok(db) = open() {
        let conn = db.get();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0)).unwrap_or(0);
        println!("  Accounts:   {n}");
    }
    Ok(())
}
