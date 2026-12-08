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
    let pw = random_password(32);
    conn.execute(
        "INSERT INTO users (username, password_hash, role, created_at) VALUES (?1, ?2, 'admin', ?3)",
        params![username, auth::hash_password(&pw)?, now()],
    )
    .map_err(|e| e.to_string())?;
    println!("Admin account created.\n  Username: {username}\n  Password: {pw}");
    Ok(())
}

/// Makes a certificate for this server's address and turns HTTPS on, so a new
/// panel never takes a password over plain HTTP. Refuses to replace an existing choice.
pub fn tls_self_signed() -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let db = open()?;
    let conn = db.get();
    if crate::panel::db::setting(&conn, "tls_enabled").is_some() {
        return Err("HTTPS is already configured; change it in Settings".into());
    }
    // Not the hostname: addons reuse the panel's certificate for a name it covers, and
    // would then prefer this one to a Let's Encrypt certificate.
    let names = vec![server_address(), "localhost".to_string()];
    let made = rcgen::generate_simple_self_signed(names).map_err(|e| e.to_string())?;
    let dir = crate::panel::acme::tls_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for (file, text) in [("cert.pem", made.cert.pem()), ("key.pem", made.signing_key.serialize_pem())] {
        let path = format!("{dir}/{file}");
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&path).map_err(|e| e.to_string())?;
        f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    }
    crate::panel::db::set_setting(&conn, "tls_enabled", "1");
    let print: Vec<String> = {
        use sha2::Digest;
        sha2::Sha256::digest(made.cert.der().as_ref()).iter().map(|b| format!("{b:02X}")).collect()
    };
    println!("Certificate SHA-256 fingerprint: {}", print.join(":"));
    Ok(())
}

/// Prints a new one-time setup link (valid 24 hours) while no admin exists.
pub fn setup_link() -> Result<(), String> {
    let db = open()?;
    let conn = db.get();
    if crate::panel::setup::admin_exists(&conn) {
        return Err("an admin already exists; use reset-password to get back in".into());
    }
    let token = crate::panel::setup::make_token(&conn);
    let tls = crate::panel::db::setting(&conn, "tls_enabled").as_deref() == Some("1");
    let host = crate::panel::db::setting(&conn, "tls_domain").filter(|_| tls).unwrap_or_else(server_address);
    println!(
        "Open this link to set up litePanel (works once, valid 24 hours):\n  {}://{host}:{}/setup/{token}",
        if tls { "https" } else { "http" },
        crate::util::panel_port()
    );
    Ok(())
}

/// The server's main address, found without sending anything.
pub fn server_address() -> String {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| s.connect("1.1.1.1:80").map(|_| s))
        .and_then(|s| s.local_addr())
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| "your-server-ip".into())
}

pub fn reset_password(username: &str, disable_2fa: bool) -> Result<(), String> {
    let db = open()?;
    let conn = db.get();
    let pw = random_password(32);
    let n = conn
        .execute("UPDATE users SET password_hash = ?1 WHERE username = ?2", params![auth::hash_password(&pw)?, username])
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err(format!("no account named {username}"));
    }
    if disable_2fa {
        conn.execute("UPDATE users SET totp_enabled = 0, totp_secret = NULL WHERE username = ?1", [username]).map_err(|e| e.to_string())?;
    }
    // Signed out everywhere, and nothing made before the reset keeps working: API tokens and
    // one-time links go too.
    for table in ["sessions", "api_tokens", "sso_codes"] {
        conn.execute(&format!("DELETE FROM {table} WHERE user_id = (SELECT id FROM users WHERE username = ?1)"), [username]).map_err(|e| e.to_string())?;
    }
    println!("New password for {username}: {pw}{}", if disable_2fa { "\n2FA is off for this account." } else { "" });
    Ok(())
}

pub fn accounts(args: &[String]) -> Result<(), String> {
    let db = open()?;
    let conn = db.get();
    if args.first().map(String::as_str) == Some("--features") {
        // For addon scripts: "username status off1,off2" for every system account.
        let mut st = conn.prepare("SELECT id, username, status FROM users WHERE system_user = 1 ORDER BY username").map_err(|e| e.to_string())?;
        let rows: Vec<(i64, String, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(|e| e.to_string())?.flatten().collect();
        for (id, name, status) in rows {
            println!("{name} {status} {}", crate::panel::accounts::features_off(&conn, id).join(","));
        }
        return Ok(());
    }
    let mut st = conn
        .prepare("SELECT u.username, u.role, u.status, COALESCE(p.name, ''), COALESCE(r.username, ''), COALESCE(m.username, '') FROM users u LEFT JOIN packages p ON p.id = u.package_id LEFT JOIN users r ON r.id = u.parent_id LEFT JOIN users m ON m.id = u.personal_of ORDER BY u.role, u.username")
        .map_err(|e| e.to_string())?;
    println!("{:<18}{:<10}{:<11}{:<20}{}", "USERNAME", "ROLE", "STATUS", "PACKAGE", "RESELLER");
    let rows = st
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?)))
        .map_err(|e| e.to_string())?;
    for r in rows.flatten() {
        let note = if r.5.is_empty() { String::new() } else { format!("  (personal of {})", r.5) };
        println!("{:<18}{:<10}{:<11}{:<20}{}{note}", r.0, r.1, r.2, r.3, r.4);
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
        Some("install") => {
            // From the official catalog (or --registry <name>), optionally with settings
            // saved from another server (--settings <file.json>).
            root()?;
            let id = args.get(1).ok_or("usage: litepanel addon install <id> [--registry <name>] [--settings <file.json>]")?;
            let opt = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
            let reg = opt("--registry").unwrap_or_else(|| "official".into());
            let v = crate::addons::install_from_registry(id, &reg).await?;
            if let Some(log) = v["log"].as_str().filter(|l| !l.is_empty()) {
                println!("{log}");
            }
            println!("Installed {} {}", v["id"].as_str().unwrap_or(id), v["version"].as_str().unwrap_or(""));
            if let Some(f) = opt("--settings") {
                let text = std::fs::read_to_string(&f).map_err(|e| format!("{f}: {e}"))?;
                let map: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&text).map_err(|e| format!("{f}: {e}"))?;
                if !map.is_empty() {
                    crate::addons::configure(id, map).await?;
                    println!("Settings of {id} restored");
                }
            }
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
        // The catalog only shows the name, description, category and permissions.
        let shown: Vec<&String> = [&m.name, &m.description, &m.category].into_iter().chain(m.permissions.iter()).collect();
        let translations: std::collections::BTreeMap<&String, std::collections::BTreeMap<&String, &String>> = m
            .translations
            .iter()
            .map(|(lang, t)| (lang, t.iter().filter(|(k, _)| shown.contains(k)).collect()))
            .collect();
        entries.push(serde_json::json!({
            "translations": translations,
            "id": m.id, "name": m.name, "version": m.version, "description": m.description,
            "author": m.author, "homepage": m.homepage, "category": m.category, "core": m.core, "logo": m.logo, "publisher": m.publisher,
            "families": m.families, "permissions": m.permissions,
            "requires": m.requires, "url": format!("dist/{name}"), "sha256": crate::util::hex(&Sha256::digest(&bytes)), "size": bytes.len(),
        }));
        println!("packed {} {} ({} bytes)", m.id, m.version, bytes.len());
    }
    let index = serde_json::to_vec_pretty(&serde_json::json!({ "version": 1, "generated": crate::util::now(), "addons": entries })).unwrap();
    std::fs::write(dir.join("index.json"), &index).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("index.json.sig"), crate::util::hex(kp.sign(&index).as_ref())).map_err(|e| e.to_string())?;
    println!("wrote and signed {}", dir.join("index.json").display());
    Ok(())
}

// ---------- certificates (used by the SSL addon) ----------

struct CertArgs {
    webroot: String,
    dir: String,
    email: String,
    staging: bool,
    days: i64,
    names: Vec<String>,
}

fn cert_args(args: &[String]) -> Result<CertArgs, String> {
    let mut a = CertArgs { webroot: String::new(), dir: String::new(), email: String::new(), staging: false, days: 30, names: vec![] };
    let mut it = args.iter();
    while let Some(x) = it.next() {
        match x.as_str() {
            "--webroot" => a.webroot = it.next().cloned().unwrap_or_default(),
            "--dir" => a.dir = it.next().cloned().unwrap_or_default(),
            "--email" => a.email = it.next().cloned().unwrap_or_default(),
            "--days" => a.days = it.next().and_then(|d| d.parse().ok()).unwrap_or(30),
            "--staging" => a.staging = true,
            n => {
                let n = n.trim().trim_end_matches('.').to_lowercase();
                if !crate::util::valid_domain(&n) {
                    return Err(format!("invalid domain name: {n}"));
                }
                if !a.names.contains(&n) {
                    a.names.push(n);
                }
            }
        }
    }
    if a.webroot.is_empty() || a.dir.is_empty() {
        return Err("--webroot and --dir are required".into());
    }
    Ok(a)
}

/// Issues one certificate for `names` and writes <dir>/<first name>/.
async fn issue_cert(a: &CertArgs, names: &[String]) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let acct_file = format!("{}/{}", a.dir, if a.staging { "account-staging.json" } else { "account.json" });
    std::fs::create_dir_all(&a.dir).map_err(|e| e.to_string())?;
    std::fs::set_permissions(&a.dir, std::fs::Permissions::from_mode(0o700)).ok();
    let saved = std::fs::read_to_string(&acct_file).ok().and_then(|s| serde_json::from_str(&s).ok());
    let (account, creds) = crate::panel::acme::account(saved, &a.email, a.staging).await?;
    if let Some(c) = creds {
        crate::panel::acme::write_key(&acct_file, &serde_json::to_string(&c).unwrap_or_default())?;
    }
    let chal = format!("{}/.well-known/acme-challenge", a.webroot);
    std::fs::create_dir_all(&chal).map_err(|e| e.to_string())?;
    for d in [a.webroot.clone(), format!("{}/.well-known", a.webroot), chal.clone()] {
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).ok();
    }
    let written = std::sync::Mutex::new(Vec::new());
    let res = crate::panel::acme::order(&account, names, |tok, ka| {
        if !tok.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_') {
            return Err("unexpected challenge token".into());
        }
        let p = format!("{chal}/{tok}");
        std::fs::write(&p, ka).map_err(|e| e.to_string())?;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).ok();
        written.lock().unwrap().push(p);
        Ok(())
    })
    .await;
    for p in written.into_inner().unwrap() {
        let _ = std::fs::remove_file(p);
    }
    let (key, chain) = res?;
    let out = format!("{}/{}", a.dir, names[0]);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    crate::panel::acme::write_key(&format!("{out}/privkey.pem"), &key)?;
    std::fs::write(format!("{out}/fullchain.pem"), chain).map_err(|e| e.to_string())?;
    std::fs::write(format!("{out}/names"), names.join(" ") + "\n").map_err(|e| e.to_string())?;
    std::fs::write(format!("{out}/issued_at"), format!("{}\n", now())).map_err(|e| e.to_string())?;
    std::fs::write(format!("{out}/staging"), if a.staging { "1\n" } else { "0\n" }).map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn cert(args: &[String]) -> Result<(), String> {
    if unsafe { libc::geteuid() } != 0 {
        return Err("run this as root".into());
    }
    match args.first().map(String::as_str) {
        Some("issue") => {
            let a = cert_args(&args[1..])?;
            if a.names.is_empty() {
                return Err("give at least one domain name".into());
            }
            issue_cert(&a, &a.names).await?;
            println!("issued {}", a.names.join(" "));
            Ok(())
        }
        Some("renew") => {
            // Renews every certificate under --dir issued more than (90 - days) days ago.
            let a = cert_args(&args[1..])?;
            let mut failed = 0;
            let mut dirs: Vec<_> = std::fs::read_dir(&a.dir).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).filter(|p| p.join("names").exists()).collect();
            dirs.sort();
            for d in dirs {
                let names: Vec<String> = std::fs::read_to_string(d.join("names")).unwrap_or_default().split_whitespace().map(String::from).collect();
                let issued: i64 = std::fs::read_to_string(d.join("issued_at")).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
                if names.is_empty() || now() - issued < (90 - a.days) * 86400 {
                    continue;
                }
                let staging = std::fs::read_to_string(d.join("staging")).map(|s| s.trim() == "1").unwrap_or(false);
                let one = CertArgs { webroot: a.webroot.clone(), dir: a.dir.clone(), email: a.email.clone(), staging, days: a.days, names: names.clone() };
                match issue_cert(&one, &names).await {
                    Ok(()) => println!("renewed {}", names.join(" ")),
                    Err(e) => {
                        failed += 1;
                        eprintln!("could not renew {}: {e}", names.join(" "));
                    }
                }
            }
            if failed > 0 { Err(format!("{failed} certificate(s) could not be renewed")) } else { Ok(()) }
        }
        _ => Err("usage: litepanel cert issue|renew --webroot <dir> --dir <dir> [--email <e>] [--staging] [--days 30] [names...]".into()),
    }
}

/// One line per domain: name, kind, parent, owner, owner status.
/// Addons use it to catch up with domains that existed before they were installed.
/// Disk limits of every hosting account, one "username disk_mb inodes" line each
/// (0 = no limit). Used by the quota setup to apply limits made before quotas were on.
pub fn quotas() -> Result<(), String> {
    let db = open()?;
    let conn = db.get();
    let mut st = conn
        .prepare("SELECT u.username, COALESCE(p.disk_mb, 0), COALESCE(p.inodes, 0) FROM users u LEFT JOIN packages p ON p.id = u.package_id WHERE u.system_user = 1 ORDER BY u.username")
        .map_err(|e| e.to_string())?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))).map_err(|e| e.to_string())?;
    for r in rows.flatten() {
        println!("{} {} {}", r.0, r.1, r.2);
    }
    Ok(())
}

pub fn domains() -> Result<(), String> {
    let db = open()?;
    let conn = db.get();
    let mut st = conn
        .prepare(
            "SELECT d.name, d.kind, COALESCE(p.name, '-'), u.username, u.status FROM domains d
             JOIN users u ON u.id = d.user_id LEFT JOIN domains p ON p.id = d.parent_id
             ORDER BY d.kind = 'alias', d.name",
        )
        .map_err(|e| e.to_string())?;
    let rows = st
        .query_map([], |r| Ok([r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?]))
        .map_err(|e| e.to_string())?;
    for r in rows.flatten() {
        println!("{}", r.join(" "));
    }
    Ok(())
}

/// Backup building blocks, used by the backup addons (run as root).
pub async fn backup(args: &[String]) -> Result<(), String> {
    use crate::panel::transfer;
    if unsafe { libc::geteuid() } != 0 {
        return Err("run this as root".into());
    }
    let read = |p: &str| -> Result<serde_json::Value, String> {
        let text = std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?;
        serde_json::from_str(&text).map_err(|e| format!("{p}: {e}"))
    };
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    match args.first().map(String::as_str) {
        Some("export-account") => {
            let u = args.get(1).ok_or("usage: litepanel backup export-account <username>")?;
            let db = open()?;
            let v = transfer::export_account(&db.get(), u)?;
            println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
            Ok(())
        }
        Some("import-account") => {
            let f = args.get(1).ok_or("usage: litepanel backup import-account <file.json> [--parent <reseller>]")?;
            let v = read(f)?;
            let db = open()?;
            let log = transfer::import_account(&db, &v, opt("--parent").as_deref()).await?;
            println!("{log}");
            Ok(())
        }
        Some("hooks") => {
            let ev = args.get(1).ok_or("usage: litepanel backup hooks <event> <json>")?;
            let data: serde_json::Value = serde_json::from_str(args.get(2).map(String::as_str).unwrap_or("{}")).map_err(|e| e.to_string())?;
            let out = transfer::hooks(ev, data).await?;
            if !out.is_empty() {
                println!("{out}");
            }
            Ok(())
        }
        Some("accounts") => {
            let db = open()?;
            println!("{}", transfer::list_accounts(&db.get(), opt("--reseller").as_deref())?);
            Ok(())
        }
        Some("export-settings") => {
            let db = open()?;
            println!("{}", serde_json::to_string_pretty(&transfer::export_settings(&db.get())?).unwrap_or_default());
            Ok(())
        }
        Some("import-settings") => {
            let f = args.get(1).ok_or("usage: litepanel backup import-settings <file.json>")?;
            let v = read(f)?;
            let db = open()?;
            println!("{} settings restored", transfer::import_settings(&db.get(), &v)?);
            Ok(())
        }
        _ => Err("usage: litepanel backup export-account|import-account|hooks|accounts|export-settings|import-settings ...".into()),
    }
}

/// litepanel task register --user U --title T --unit UNIT: an addon's background job (a
/// systemd unit) shows in that account's tasks and can be stopped from the panel.
pub fn task(args: &[String]) -> Result<(), String> {
    if unsafe { libc::geteuid() } != 0 {
        return Err("run this as root".into());
    }
    let opt = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    match args.first().map(String::as_str) {
        Some("register") => {
            let user = opt("--user").ok_or("--user is required")?;
            let title = opt("--title").ok_or("--title is required")?;
            let unit = opt("--unit").ok_or("--unit is required")?;
            let unit = if unit.ends_with(".service") { unit } else { format!("{unit}.service") };
            let db = open()?;
            println!("{}", crate::panel::tasks::register_unit(&db, &user, &title, &unit)?);
            Ok(())
        }
        _ => Err("usage: litepanel task register --user <account> --title <text> --unit <systemd unit>".into()),
    }
}
