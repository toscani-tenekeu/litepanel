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

// ---------- addons ----------

pub async fn addon(args: &[String]) -> Result<(), String> {
    let root = || {
        if unsafe { libc::geteuid() } != 0 { Err("run this as root".to_string()) } else { Ok(()) }
    };
    match args.first().map(String::as_str) {
        Some("list") => {
            let v = crate::proto::quick(crate::proto::Req::AddonList).await?;
            println!("{:<20}{:<10}{:<9}{}", "ID", "VERSION", "STATE", "NAME");
            for a in v.as_array().cloned().unwrap_or_default() {
                let state = if a["enabled"].as_bool().unwrap_or(false) { "on" } else { "off" };
                println!("{:<20}{:<10}{:<9}{}", a["id"].as_str().unwrap_or(""), a["version"].as_str().unwrap_or(""), state, a["name"].as_str().unwrap_or(""));
            }
            Ok(())
        }
        Some("install-dir") => {
            root()?;
            let dir = args.get(1).ok_or("usage: litepanel addon install-dir <path>")?;
            let v = crate::addons::install_from_dir(std::path::Path::new(dir)).await?;
            if let Some(log) = v["log"].as_str().filter(|l| !l.is_empty()) {
                println!("{log}");
            }
            println!("Installed {} {}{}", v["id"].as_str().unwrap_or(""), v["version"].as_str().unwrap_or(""), if v["upgrade"] == true { " (upgrade)" } else { "" });
            Ok(())
        }
        Some("keygen") => {
            use ring::signature::{Ed25519KeyPair, KeyPair};
            use std::os::unix::fs::OpenOptionsExt;
            let path = args.get(1).ok_or("usage: litepanel addon keygen <keyfile>")?;
            if std::path::Path::new(path).exists() {
                return Err(format!("{path} already exists"));
            }
            let rng = ring::rand::SystemRandom::new();
            let pk8 = Ed25519KeyPair::generate_pkcs8(&rng).map_err(|_| "key generation failed")?;
            let kp = Ed25519KeyPair::from_pkcs8(pk8.as_ref()).map_err(|_| "bad key")?;
            let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path).map_err(|e| e.to_string())?;
            std::io::Write::write_all(&mut f, crate::util::hex(pk8.as_ref()).as_bytes()).map_err(|e| e.to_string())?;
            println!("Private key written to {path} (keep it secret).");
            println!("Public key: {}", crate::util::hex(kp.public_key().as_ref()));
            Ok(())
        }
        Some("build-registry") => {
            let dir = std::path::Path::new(args.get(1).ok_or("usage: litepanel addon build-registry <dir> <keyfile>")?);
            let key = args.get(2).ok_or("usage: litepanel addon build-registry <dir> <keyfile>")?;
            build_registry(dir, key).await
        }
        _ => Err("usage: litepanel addon list | install-dir <path> | keygen <keyfile> | build-registry <dir> <keyfile>".into()),
    }
}

/// Packs each folder in <dir>/addons into <dir>/dist/<id>-<version>.tar.gz,
/// writes <dir>/index.json and signs it into <dir>/index.json.sig.
async fn build_registry(dir: &std::path::Path, keyfile: &str) -> Result<(), String> {
    use ring::signature::Ed25519KeyPair;
    use sha2::{Digest, Sha256};
    let key = crate::addons::unhex(&std::fs::read_to_string(keyfile).map_err(|e| format!("{keyfile}: {e}"))?).ok_or("bad key file")?;
    let kp = Ed25519KeyPair::from_pkcs8(&key).map_err(|_| "bad key file")?;
    let dist = dir.join("dist");
    std::fs::create_dir_all(&dist).map_err(|e| e.to_string())?;
    let mut ids: Vec<_> = std::fs::read_dir(dir.join("addons")).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    ids.sort();
    let mut entries = Vec::new();
    for p in ids {
        let m = crate::addons::read_manifest(&p)?;
        crate::addons::validate(&m, &p, if m.families.is_empty() { "debian" } else { &m.families[0] })
            .map_err(|e| format!("{}: {e}", p.display()))?;
        let name = format!("{}-{}.tar.gz", m.id, m.version);
        let out = dist.join(&name);
        let st = tokio::process::Command::new("tar")
            .args(["--sort=name", "--owner=0", "--group=0", "--numeric-owner", "--mtime=@0", "-czf"])
            .arg(&out)
            .arg("-C")
            .arg(&p)
            .arg(".")
            .status()
            .await
            .map_err(|e| e.to_string())?;
        if !st.success() {
            return Err(format!("tar failed for {}", m.id));
        }
        let bytes = std::fs::read(&out).map_err(|e| e.to_string())?;
        entries.push(serde_json::json!({
            "id": m.id, "name": m.name, "version": m.version, "description": m.description,
            "author": m.author, "homepage": m.homepage, "category": m.category, "core": m.core,
            "families": m.families, "permissions": m.permissions,
            "url": format!("dist/{name}"), "sha256": crate::util::hex(&Sha256::digest(&bytes)), "size": bytes.len(),
        }));
        println!("packed {} {} ({} bytes)", m.id, m.version, bytes.len());
    }
    let index = serde_json::to_vec_pretty(&serde_json::json!({ "version": 1, "generated": crate::util::now(), "addons": entries })).unwrap();
    std::fs::write(dir.join("index.json"), &index).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("index.json.sig"), crate::util::hex(kp.sign(&index).as_ref())).map_err(|e| e.to_string())?;
    println!("wrote and signed {}", dir.join("index.json").display());
    Ok(())
}
