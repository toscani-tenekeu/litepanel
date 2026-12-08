//! First-run setup: a one-time token link opens a wizard that creates the
//! first admin. Public endpoints work only while no admin exists and the token
//! is valid; later wizard steps use the signed-in admin's normal endpoints.

use super::*;
use crate::panel::db;
use crate::proto::{self, Req};
use crate::util::{hex, now, random_bytes, sha256_hex};
use axum::extract::{Path, State};
use serde::Deserialize;

const TOKEN_KEY: &str = "setup_token";
pub const TOKEN_TTL: i64 = 24 * 3600;

fn ct_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn admin_exists(conn: &rusqlite::Connection) -> bool {
    conn.query_row("SELECT EXISTS(SELECT 1 FROM users WHERE role = 'admin')", [], |r| r.get::<_, i64>(0)).unwrap_or(1) != 0
}

/// Makes a new token (replacing any older one) and returns it. Only its hash is stored.
pub fn make_token(conn: &rusqlite::Connection) -> String {
    let token = hex(&random_bytes::<24>());
    db::set_setting(conn, TOKEN_KEY, &format!("{}:{}", sha256_hex(token.as_bytes()), now() + TOKEN_TTL));
    token
}

fn token_valid(conn: &rusqlite::Connection, token: &str) -> bool {
    let Some(stored) = db::setting(conn, TOKEN_KEY) else { return false };
    let Some((hash, exp)) = stored.split_once(':') else { return false };
    let fresh = exp.parse::<i64>().map(|e| e > now()).unwrap_or(false);
    // The hash is compared even when expired, so timing says nothing about which part failed.
    ct_eq(hash, &sha256_hex(token.as_bytes())) && fresh
}

fn gone() -> ApiError {
    ApiError(StatusCode::GONE, "Setup is already done. Sign in instead.".into())
}

/// Checks the door: no admin yet, not rate limited, token good. Wrong tokens count as failures.
fn open_door(app: &App, ip: &str, token: &str) -> Result<(), ApiError> {
    let conn = app.db.get();
    if admin_exists(&conn) {
        return Err(gone());
    }
    let (ip_key, all_key) = (format!("setup-ip:{ip}"), "setup:all".to_string());
    // The attempt is taken before the check, so parallel requests cannot all pass.
    if !auth::reserve(app, &[(&ip_key, 10, true), (&all_key, 60, true)]) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "Too many attempts. Try again in 15 minutes.".into()));
    }
    if !token_valid(&conn, token) {
        eprintln!("failed setup attempt from {ip} (bad or expired link)");
        return Err(ApiError(StatusCode::NOT_FOUND, "This setup link is not valid or has expired. Run \"litepanel setup-link\" on the server for a new one.".into()));
    }
    auth::give_back(app, &[&ip_key, &all_key]);
    Ok(())
}

pub async fn check(State(app): State<App>, c: Client, Path(token): Path<String>) -> Res {
    open_door(&app, &c.ip, &token)?;
    Ok(Json(json!({ "ok": true, "hostname": std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default().trim() })))
}

#[derive(Deserialize)]
pub struct AdminBody {
    username: String,
    email: String,
    password: String,
}

pub async fn create_admin(State(app): State<App>, c: Client, Path(token): Path<String>, Json(b): Json<AdminBody>) -> Result<Response, ApiError> {
    open_door(&app, &c.ip, &token)?;
    let username = b.username.trim().to_lowercase();
    if !crate::util::valid_username(&username) && username != "admin" {
        return Err(bad("Usernames are 3 to 16 lowercase letters or digits, starting with a letter"));
    }
    let email = b.email.trim().to_string();
    if !email.contains('@') || email.len() > 200 {
        return Err(bad("Enter a valid email address"));
    }
    auth::check_password_strength(&b.password)?;
    let hash = auth::hash_async(b.password).await?;
    let id = {
        let conn = app.db.get();
        // Checked again under the lock: two requests cannot both create an admin.
        if !token_valid(&conn, &token) {
            return Err(gone());
        }
        let n = conn.execute(
            "INSERT INTO users (username, email, password_hash, role, created_at) SELECT ?1, ?2, ?3, 'admin', ?4 WHERE NOT EXISTS (SELECT 1 FROM users WHERE role = 'admin')",
            params![username, email, hash, now()],
        )?;
        if n == 0 {
            return Err(gone());
        }
        conn.execute("DELETE FROM settings WHERE key = ?1", [TOKEN_KEY])?;
        conn.last_insert_rowid()
    };
    let cookie = auth::new_session(&app, id, None, &c.ip, &c.ua)?;
    let user = load_user(&app.db.get(), id)?.ok_or_else(not_found)?;
    let a = Auth { user: user.clone(), impersonator: None, session_id: None, ip: c.ip, off: Vec::new() };
    a.audit(&app.db, "setup_admin", "");
    Ok(auth::with_cookie(json!({ "user": user }), cookie))
}

/// What the wizard shows after the admin exists: the services found on the
/// server, the hostname and certificate, and a short list of addons.
pub async fn detect(State(app): State<App>, auth: Auth) -> Res {
    auth.require_admin()?;
    let found = proto::quick(Req::DetectServices).await.map_err(agent_err)?;
    let installed = proto::quick(Req::AddonList).await.map(|v| v.as_array().cloned().unwrap_or_default()).unwrap_or_default();
    let installed: Vec<String> = installed.iter().filter_map(|a| a["id"].as_str().map(String::from)).collect();
    let conn = app.db.get();
    Ok(Json(json!({
        "services": found,
        "installed": installed,
        "hostname": std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default().trim(),
        "port": crate::util::panel_port(),
        "tls": { "enabled": db::setting(&conn, "tls_enabled").as_deref() == Some("1"), "domain": db::setting(&conn, "tls_domain") },
        "recommended": ["nginx", "php", "ssl", "mariadb", "backups"],
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_stored_hashed_and_expires() {
        let dir = std::env::temp_dir().join(format!("lp-setup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = db::Db::open(dir.join("panel.db").to_str().unwrap()).unwrap();
        let conn = db.get();
        assert!(!admin_exists(&conn));
        let t = make_token(&conn);
        assert!(token_valid(&conn, &t));
        assert!(!token_valid(&conn, "wrong"));
        assert!(!db::setting(&conn, TOKEN_KEY).unwrap().contains(&t), "the token itself must not be stored");
        // A newer link replaces the older one.
        let t2 = make_token(&conn);
        assert!(!token_valid(&conn, &t) && token_valid(&conn, &t2));
        // Expired.
        let hash = sha256_hex(t2.as_bytes());
        db::set_setting(&conn, TOKEN_KEY, &format!("{hash}:{}", now() - 1));
        assert!(!token_valid(&conn, &t2));
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn constant_time_compare() {
        assert!(ct_eq("abc", "abc"));
        assert!(!ct_eq("abc", "abd"));
        assert!(!ct_eq("abc", "ab"));
    }
}
