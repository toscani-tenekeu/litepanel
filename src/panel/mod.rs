//! The panel: HTTP API and embedded web interface. Runs as the unprivileged
//! `litepanel` user and asks the root agent for anything that needs root.

pub mod accounts;
pub mod addons;
pub mod acme;
pub mod auth;
pub mod brand;
pub mod db;
pub mod dnscheck;
pub mod domains;
pub mod files;
pub mod hook;
pub mod redirect;
pub mod setup;
pub mod system;
pub mod tasks;
pub mod terminal;
pub mod transfer;
pub mod usage;

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::{header, request::Parts, HeaderMap, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use db::Db;
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

include!(concat!(env!("OUT_DIR"), "/assets.rs"));

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone)]
pub struct App {
    pub db: Db,
    pub tls: bool,
    pub limiter: Arc<Mutex<HashMap<String, (u32, i64)>>>,
}

// ---------- errors ----------

pub struct ApiError(pub StatusCode, pub String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> Self {
        eprintln!("db error: {e}");
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Database error".into())
    }
}

pub fn bad(msg: impl Into<String>) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, msg.into())
}
pub fn forbidden() -> ApiError {
    ApiError(StatusCode::FORBIDDEN, "You do not have access to this".into())
}
pub fn not_found() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "Not found".into())
}
pub fn agent_err(e: String) -> ApiError {
    ApiError(StatusCode::BAD_GATEWAY, e)
}

pub type Res = Result<Json<Value>, ApiError>;

pub fn ok() -> Res {
    Ok(Json(json!({ "ok": true })))
}

// ---------- the signed-in user ----------

#[derive(Clone, Serialize)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub email: String,
    pub role: String,
    pub parent_id: Option<i64>,
    pub package_id: Option<i64>,
    pub status: String,
    pub totp_enabled: bool,
    pub system_user: bool,
    pub created_at: i64,
    /// Set on a personal account: the admin or reseller it belongs to.
    pub personal_of: Option<i64>,
}

pub const USER_COLS: &str =
    "id, username, email, role, parent_id, package_id, status, totp_enabled, system_user, created_at, personal_of";

pub fn user_from_row(r: &rusqlite::Row) -> rusqlite::Result<User> {
    Ok(User {
        id: r.get(0)?,
        username: r.get(1)?,
        email: r.get(2)?,
        role: r.get(3)?,
        parent_id: r.get(4)?,
        package_id: r.get(5)?,
        status: r.get(6)?,
        totp_enabled: r.get::<_, i64>(7)? != 0,
        system_user: r.get::<_, i64>(8)? != 0,
        created_at: r.get(9)?,
        personal_of: r.get(10)?,
    })
}

pub fn load_user(conn: &rusqlite::Connection, id: i64) -> rusqlite::Result<Option<User>> {
    conn.query_row(&format!("SELECT {USER_COLS} FROM users WHERE id = ?1"), [id], user_from_row).optional()
}

pub struct Auth {
    pub user: User,
    /// Set when an admin or reseller is signed in as this account.
    pub impersonator: Option<User>,
    pub session_id: Option<i64>,
    pub ip: String,
    /// Features this account may not use (see accounts::features_off).
    pub off: Vec<String>,
}

impl Auth {
    pub fn is_admin(&self) -> bool {
        self.user.role == "admin"
    }
    pub fn is_reseller(&self) -> bool {
        self.user.role == "reseller"
    }
    pub fn require_admin(&self) -> Result<(), ApiError> {
        if self.is_admin() { Ok(()) } else { Err(forbidden()) }
    }
    pub fn require_manager(&self) -> Result<(), ApiError> {
        if self.is_admin() || self.is_reseller() { Ok(()) } else { Err(forbidden()) }
    }
    /// Admins manage everyone; resellers manage the users they created.
    pub fn can_manage(&self, target: &User) -> bool {
        match self.user.role.as_str() {
            "admin" => true,
            "reseller" => target.parent_id == Some(self.user.id),
            _ => false,
        }
    }
    pub fn audit(&self, db: &Db, action: &str, target: &str) {
        let conn = db.get();
        let _ = conn.execute(
            "INSERT INTO audit (ts, actor_id, actor, as_user, action, target, ip) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![
                crate::util::now(),
                self.impersonator.as_ref().map(|u| u.id).unwrap_or(self.user.id),
                self.impersonator.as_ref().map(|u| u.username.as_str()).unwrap_or(&self.user.username),
                self.impersonator.as_ref().map(|_| self.user.username.as_str()),
                action,
                target,
                self.ip
            ],
        );
    }
}

pub fn client_ip(parts: &Parts) -> String {
    let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
    // Trust X-Forwarded-For only from a local reverse proxy.
    if let Some(ip) = peer {
        if ip.is_loopback() {
            if let Some(f) = forwarded_for(&parts.headers) {
                return f;
            }
        }
        return ip.to_string();
    }
    String::new()
}

/// The address the local reverse proxy saw: the last entry of X-Forwarded-For. Earlier
/// entries come from the caller and cannot be trusted.
fn forwarded_for(headers: &HeaderMap) -> Option<String> {
    let last = headers.get_all("x-forwarded-for").iter().next_back()?.to_str().ok()?.rsplit(',').next()?.trim();
    last.parse::<std::net::IpAddr>().ok().map(|ip| ip.to_string())
}

/// Client IP and user agent, for sign-in records.
pub struct Client {
    pub ip: String,
    pub ua: String,
}

impl<S: Send + Sync> FromRequestParts<S> for Client {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let ua = parts.headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("");
        Ok(Client { ip: client_ip(parts), ua: ua.chars().take(200).collect() })
    }
}

pub fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_string())
}

pub const SESSION_COOKIE: &str = "lp_s";
pub const SESSION_IDLE: i64 = 12 * 3600;

impl FromRequestParts<App> for Auth {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Self::Rejection> {
        let unauth = || ApiError(StatusCode::UNAUTHORIZED, "Please sign in".into());
        let ip = client_ip(parts);
        let now = crate::util::now();
        let conn = app.db.get();

        // API token.
        if let Some(tok) = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
        {
            let hash = crate::util::sha256_hex(tok.trim().as_bytes());
            let (tid, uid, scope): (i64, i64, String) = conn
                .query_row("SELECT id, user_id, scope FROM api_tokens WHERE token_hash = ?1", [&hash], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
                .optional()?
                .ok_or_else(unauth)?;
            if scope == "read" && parts.method != Method::GET {
                return Err(ApiError(StatusCode::FORBIDDEN, "This token is read-only".into()));
            }
            let user = load_user(&conn, uid)?.ok_or_else(unauth)?;
            if user.status != "active" {
                return Err(ApiError(StatusCode::FORBIDDEN, "This account is suspended".into()));
            }
            conn.execute("UPDATE api_tokens SET last_used = ?1 WHERE id = ?2", params![now, tid])?;
            let off = accounts::features_off(&conn, user.id);
            return Ok(Auth { user, impersonator: None, session_id: None, ip, off });
        }

        // Session cookie. Mutating requests must carry X-LP, which a cross-site
        // form cannot send, on top of the SameSite=Strict cookie.
        let tok = cookie(&parts.headers, SESSION_COOKIE).ok_or_else(unauth)?;
        if parts.method != Method::GET && parts.headers.get("x-lp").is_none() {
            return Err(ApiError(StatusCode::FORBIDDEN, "Missing request header".into()));
        }
        let hash = crate::util::sha256_hex(tok.as_bytes());
        let (sid, uid, imp, last): (i64, i64, Option<i64>, i64) = conn
            .query_row(
                "SELECT id, user_id, impersonator_id, last_seen FROM sessions WHERE token_hash = ?1",
                [&hash],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?
            .ok_or_else(unauth)?;
        if now - last > SESSION_IDLE {
            conn.execute("DELETE FROM sessions WHERE id = ?1", [sid])?;
            return Err(unauth());
        }
        if now - last > 60 {
            conn.execute("UPDATE sessions SET last_seen = ?1 WHERE id = ?2", params![now, sid])?;
        }
        let user = load_user(&conn, uid)?.ok_or_else(unauth)?;
        let impersonator = match imp {
            Some(i) => load_user(&conn, i)?,
            None => None,
        };
        // A suspended account can still be inspected by its admin or reseller.
        if user.status != "active" && impersonator.is_none() {
            return Err(ApiError(StatusCode::FORBIDDEN, "This account is suspended".into()));
        }
        let off = accounts::features_off(&conn, user.id);
        Ok(Auth { user, impersonator, session_id: Some(sid), ip, off })
    }
}

/// Where the panel is reached, like https://panel.example.com:8899 (for addons that show webhook addresses).
pub fn panel_url() -> String {
    let conn = rusqlite::Connection::open_with_flags(db::DB_PATH, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok();
    let tls = conn.as_ref().is_some_and(|c| db::setting(c, "tls_enabled").as_deref() == Some("1"));
    let host = conn.as_ref().and_then(|c| db::setting(c, "tls_domain")).filter(|_| tls).unwrap_or_else(crate::cli::server_address);
    format!("{}://{host}:{}", if tls { "https" } else { "http" }, crate::util::panel_port())
}

// ---------- router ----------

pub fn router(app: App) -> Router {
    Router::new()
        .route("/api/health", get(|| async { Json(json!({ "ok": true, "version": VERSION })) }))
        .route("/api/setup/check/{token}", get(setup::check))
        .route("/api/setup/admin/{token}", post(setup::create_admin))
        .route("/api/setup/detect", get(setup::detect))
        .route("/api/auth/login", post(auth::login))
        .route("/api/auth/logout", post(auth::logout))
        .route("/api/auth/return", post(auth::return_to_self))
        .route("/api/auth/session", get(auth::me))
        .route("/api/auth/personal", post(auth::create_personal))
        .route("/api/auth/switch", post(auth::switch_level))
        .route("/api/me", get(auth::me))
        .route("/api/me/password", post(auth::change_password))
        .route("/api/me/email", post(auth::change_email))
        .route("/api/me/totp/setup", post(auth::totp_setup))
        .route("/api/me/totp/enable", post(auth::totp_enable))
        .route("/api/me/totp/disable", post(auth::totp_disable))
        .route("/api/me/sessions", get(auth::sessions))
        .route("/api/me/sessions/{id}", delete(auth::revoke_session))
        .route("/api/me/tokens", get(auth::tokens).post(auth::create_token))
        .route("/api/me/tokens/{id}", delete(auth::delete_token))
        .route("/api/accounts", get(accounts::list).post(accounts::create))
        .route("/api/accounts/{id}", get(accounts::get_one).patch(accounts::update).delete(accounts::remove))
        .route("/api/accounts/{id}/suspend", post(accounts::suspend))
        .route("/api/accounts/{id}/unsuspend", post(accounts::unsuspend))
        .route("/api/accounts/{id}/login-as", post(auth::login_as))
        .route("/api/accounts/{id}/sso", post(auth::sso_create))
        .route("/sso/{code}", get(auth::sso_open))
        .route("/api/packages", get(accounts::packages).post(accounts::create_package))
        .route("/api/brand", get(brand::get_brand).put(brand::set_brand))
        .route("/api/brand/logo", put(brand::put_logo).delete(brand::delete_logo))
        .route("/api/brand/logo/{who}", get(brand::get_logo))
        .route("/api/brand/public", get(brand::public_brand))
        .route("/api/policies", get(accounts::get_policies).put(accounts::set_policies))
        .route("/api/packages/features", get(files::package_features))
        .route("/api/packages/limits", get(files::package_limits))
        .route("/api/packages/{id}", put(accounts::update_package).delete(accounts::delete_package))
        .route("/api/domains", get(domains::list).post(domains::create))
        .route("/api/domains/{id}", delete(domains::remove))
        .route("/api/domains/{id}/check", get(dnscheck::check))
        .route("/api/overview", get(system::overview))
        .route("/api/stats", get(system::stats))
        .route("/api/stats/stream", get(system::stream))
        .route("/api/services", get(system::services))
        .route("/api/services/{unit}/logs", get(system::service_logs))
        .route("/api/services/{unit}/{action}", post(system::service_action))
        .route("/api/firewall", get(system::firewall).put(system::firewall_save))
        .route("/api/firewall/confirm", post(system::firewall_confirm))
        .route("/api/panel/version", get(system::panel_version))
        .route("/api/panel/update", post(system::panel_update))
        .route("/api/panel/rollback", post(system::panel_rollback))
        .route("/api/firewall/revert", post(system::firewall_revert))
        .route("/api/updates", get(system::updates))
        .route("/api/updates/check", post(system::updates_check))
        .route("/api/updates/apply", post(system::updates_apply))
        .route("/api/reboot", post(system::reboot))
        .route("/api/settings", get(system::settings).put(system::settings_save))
        .route("/api/settings/port", post(system::set_port))
        .route("/api/settings/tls", post(system::enable_tls).delete(system::disable_tls))
        .route("/api/addons", get(addons::list))
        .route("/api/addons/catalog", get(addons::catalog))
        .route("/api/addons/registries", get(addons::registries).post(addons::registry_add))
        .route("/api/addons/registries/{id}", delete(addons::registry_remove))
        .route("/api/addons/{id}/install", post(addons::install))
        .route("/api/addons/{id}/uninstall", post(addons::uninstall))
        .route("/api/addons/{id}/enable", post(addons::enable))
        .route("/api/addons/{id}/settings", put(addons::settings))
        .route("/api/addons/{id}/actions/{action}", post(addons::action))
        .route("/api/files", get(files::list))
        .route("/api/files/read", get(files::read))
        .route("/api/files/write", put(files::write))
        .route("/api/files/new", post(files::create))
        .route("/api/files/rename", post(files::rename))
        .route("/api/files/delete", post(files::delete))
        .route("/api/files/chmod", post(files::chmod))
        .route("/api/terminal", get(terminal::ws))
        .route("/api/files/copy", post(files::copy))
        .route("/api/files/move", post(files::move_to))
        .route("/api/files/compress", post(files::compress))
        .route("/api/files/extract", post(files::extract))
        .route("/api/files/archive", get(files::archive_list))
        .route("/api/files/raw", get(files::raw))
        .route("/api/files/search", get(files::search))
        .route("/api/files/upload", post(files::upload))
        .route("/api/files/download", get(files::download))
        .route("/api/pages", get(files::pages))
        .route("/api/pages/{addon}/{res}", get(files::page_list).post(files::page_create))
        .route("/api/pages/{addon}/{res}/{id}", delete(files::page_delete))
        .route("/api/pages/{addon}/{res}/{id}/{action}", post(files::page_action))
        .route("/api/tasks", get(tasks::list))
        .route("/api/tasks/{id}", get(tasks::get_one))
        .route("/api/tasks/{id}/cancel", post(tasks::cancel))
        .route("/api/tasks/running", get(tasks::running))
        .route("/api/audit", get(system::audit))
        .route("/hook/{addon}/{token}", post(hook::receive).layer(axum::extract::DefaultBodyLimit::max(hook::MAX_BODY)))
        .fallback(static_files)
        .with_state(app)
}

async fn static_files(method: Method, uri: Uri) -> Response {
    let path = uri.path();
    if path.starts_with("/api/") || method != Method::GET {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "Not found" }))).into_response();
    }
    let (asset, spa) = match ASSETS.iter().find(|a| a.0 == path) {
        Some(a) => (Some(a), false),
        None => (ASSETS.iter().find(|a| a.0 == "/index.html"), true),
    };
    let Some(&(name, mime, body)) = asset else {
        return (StatusCode::NOT_FOUND, "The web interface was not built into this binary.").into_response();
    };
    let cache = if spa || name == "/index.html" {
        "no-cache"
    } else {
        "public, max-age=31536000, immutable"
    };
    let mut res = body.into_response();
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    h.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    h.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert("x-frame-options", HeaderValue::from_static("DENY"));
    h.insert("referrer-policy", HeaderValue::from_static("same-origin"));
    res
}

// ---------- start ----------

pub async fn run() -> Result<(), String> {
    let db_path = std::env::var("LP_DB").unwrap_or_else(|_| db::DB_PATH.to_string());
    let db = Db::open(&db_path)?;
    let port: u16 = std::env::var("LP_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(crate::util::DEFAULT_PORT);
    let bind = std::env::var("LP_BIND").unwrap_or_else(|_| "0.0.0.0".into());
    let addr: SocketAddr = format!("{bind}:{port}").parse().map_err(|_| "bad LP_BIND/LP_PORT".to_string())?;

    tasks::recover(&db);
    tasks::watch_units(db.clone());
    {
        use std::os::unix::fs::PermissionsExt;
        let t = files::tmp_dir();
        let _ = std::fs::create_dir_all(&t);
        let _ = std::fs::set_permissions(&t, std::fs::Permissions::from_mode(0o700));
        // Leftovers from an interrupted upload or download.
        if let Ok(rd) = std::fs::read_dir(&t) {
            for e in rd.flatten() {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    addons::start_events(db.clone());
    let tls_cfg = acme::tls_config(&db).await;
    let app = App { db: db.clone(), tls: tls_cfg.is_some(), limiter: Arc::new(Mutex::new(HashMap::new())) };
    tokio::spawn(auth::cleanup_loop(db.clone()));
    tokio::spawn(usage::usage_loop(db.clone()));

    let svc = router(app).into_make_service_with_connect_info::<SocketAddr>();
    match tls_cfg {
        Some(cfg) => {
            tokio::spawn(acme::renew_loop(db.clone(), cfg.clone()));
            eprintln!("litePanel {VERSION} listening on https://{addr}");
            let acceptor = axum_server::tls_rustls::RustlsAcceptor::new(cfg).acceptor(redirect::HttpToHttps);
            axum_server::bind(addr).acceptor(acceptor).serve(svc).await.map_err(|e| e.to_string())
        }
        None => {
            eprintln!("litePanel {VERSION} listening on http://{addr}");
            axum_server::bind(addr).serve(svc).await.map_err(|e| e.to_string())
        }
    }
}

#[cfg(test)]
mod forwarded_tests {
    #[test]
    fn only_the_proxy_entry_counts() {
        let mut h = axum::http::HeaderMap::new();
        assert_eq!(super::forwarded_for(&h), None);
        h.insert("x-forwarded-for", "1.2.3.4, 203.0.113.9".parse().unwrap());
        assert_eq!(super::forwarded_for(&h).as_deref(), Some("203.0.113.9"));
        h.insert("x-forwarded-for", "not an address".parse().unwrap());
        assert_eq!(super::forwarded_for(&h), None);
    }
}
