//! Sign-in, sessions, 2FA, API tokens and "log in as".

use super::*;
use crate::util::{hex, now, random_bytes, sha256_hex};
use argon2::password_hash::{phc::PasswordHash, PasswordHasher, PasswordVerifier};
use argon2::Argon2;
use axum::extract::{Path, State};
use axum::http::header::SET_COOKIE;
use serde::Deserialize;

// ---------- passwords ----------

pub fn hash_password(pw: &str) -> Result<String, String> {
    Argon2::default().hash_password(pw.as_bytes()).map(|h| h.to_string()).map_err(|e| e.to_string())
}

pub fn verify_password(pw: &str, hash: &str) -> bool {
    match PasswordHash::new(hash) {
        Ok(h) => Argon2::default().verify_password(pw.as_bytes(), &h).is_ok(),
        Err(_) => false,
    }
}

pub async fn hash_async(pw: String) -> Result<String, ApiError> {
    tokio::task::spawn_blocking(move || hash_password(&pw))
        .await
        .map_err(|_| bad("Hashing failed"))?
        .map_err(bad)
}

async fn verify_async(pw: String, hash: String) -> bool {
    tokio::task::spawn_blocking(move || verify_password(&pw, &hash)).await.unwrap_or(false)
}

pub fn check_password_strength(pw: &str) -> Result<(), ApiError> {
    if pw.len() < 10 {
        return Err(bad("Passwords need at least 10 characters"));
    }
    if pw.len() > 200 {
        return Err(bad("Password is too long"));
    }
    Ok(())
}

// A real hash of a random password, so unknown usernames take as long as known ones.
static DUMMY: std::sync::OnceLock<String> = std::sync::OnceLock::new();

// ---------- TOTP (RFC 6238) ----------

const B32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

fn base32(data: &[u8]) -> String {
    let mut out = String::new();
    let (mut buf, mut bits) = (0u32, 0);
    for &b in data {
        buf = (buf << 8) | b as u32;
        bits += 8;
        while bits >= 5 {
            out.push(B32[((buf >> (bits - 5)) & 31) as usize] as char);
            bits -= 5;
        }
    }
    if bits > 0 {
        out.push(B32[((buf << (5 - bits)) & 31) as usize] as char);
    }
    out
}

fn unbase32(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut buf, mut bits) = (0u32, 0);
    for c in s.bytes().filter(|c| *c != b'=') {
        let v = B32.iter().position(|x| *x == c.to_ascii_uppercase())? as u32;
        buf = (buf << 5) | v;
        bits += 5;
        if bits >= 8 {
            out.push((buf >> (bits - 8)) as u8);
            bits -= 8;
        }
    }
    Some(out)
}

fn hotp(key: &[u8], counter: u64) -> u32 {
    use hmac::{KeyInit, Mac};
    let mut mac = hmac::Hmac::<sha1::Sha1>::new_from_slice(key).expect("hmac key");
    mac.update(&counter.to_be_bytes());
    let h = mac.finalize().into_bytes();
    let o = (h[19] & 0xf) as usize;
    let bin = ((h[o] as u32 & 0x7f) << 24) | ((h[o + 1] as u32) << 16) | ((h[o + 2] as u32) << 8) | h[o + 3] as u32;
    bin % 1_000_000
}

pub fn totp_ok(secret: &str, code: &str) -> bool {
    let code = code.trim().replace(' ', "");
    let Ok(code) = code.parse::<u32>() else { return false };
    let Some(key) = unbase32(secret) else { return false };
    let step = (now() / 30) as u64;
    [step - 1, step, step + 1].iter().any(|s| hotp(&key, *s) == code)
}

fn qr_svg(text: &str) -> String {
    use qrcodegen::{QrCode, QrCodeEcc};
    let Ok(qr) = QrCode::encode_text(text, QrCodeEcc::Medium) else { return String::new() };
    let size = qr.size();
    let border = 2;
    let dim = size + border * 2;
    let mut path = String::new();
    for y in 0..size {
        for x in 0..size {
            if qr.get_module(x, y) {
                path.push_str(&format!("M{},{}h1v1h-1z", x + border, y + border));
            }
        }
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {dim} {dim}\" shape-rendering=\"crispEdges\"><rect width=\"100%\" height=\"100%\" fill=\"#fff\"/><path d=\"{path}\" fill=\"#000\"/></svg>"
    )
}

// ---------- sessions ----------

fn session_cookie(app: &App, token: &str, max_age: i64) -> HeaderValue {
    let secure = if app.tls { "; Secure" } else { "" };
    HeaderValue::from_str(&format!(
        "{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={max_age}{secure}"
    ))
    .unwrap()
}

pub fn new_session(app: &App, user_id: i64, impersonator: Option<i64>, ip: &str, ua: &str) -> Result<HeaderValue, ApiError> {
    open_session(app, user_id, impersonator, false, ip, ua)
}

fn open_session(app: &App, user_id: i64, impersonator: Option<i64>, sso: bool, ip: &str, ua: &str) -> Result<HeaderValue, ApiError> {
    let token = hex(&random_bytes::<32>());
    let t = now();
    app.db.get().execute(
        "INSERT INTO sessions (token_hash, user_id, impersonator_id, ip, user_agent, created_at, last_seen, sso) VALUES (?1,?2,?3,?4,?5,?6,?6,?7)",
        params![sha256_hex(token.as_bytes()), user_id, impersonator, ip, ua.chars().take(200).collect::<String>(), t, sso],
    )?;
    Ok(session_cookie(app, &token, 30 * 24 * 3600))
}

pub fn with_cookie(body: Value, cookie: HeaderValue) -> Response {
    let mut res = Json(body).into_response();
    res.headers_mut().insert(SET_COOKIE, cookie);
    res
}

pub const WINDOW: i64 = 15 * 60;
/// Most keys the limiter keeps, so a flood of new addresses or names cannot grow it without end.
pub const MAX_KEYS: usize = 20_000;

/// Keeps the limiter table under MAX_KEYS: what is older than the window goes first (it would be
/// reset anyway), then the oldest half.
pub fn trim(m: &mut HashMap<String, (u32, i64)>, now: i64) {
    if m.len() < MAX_KEYS {
        return;
    }
    m.retain(|_, e| now - e.1 <= WINDOW);
    if m.len() >= MAX_KEYS {
        let mut ts: Vec<i64> = m.values().map(|e| e.1).collect();
        let mid = ts.len() / 2;
        let (_, cut, _) = ts.select_nth_unstable(mid);
        let cut = *cut;
        m.retain(|_, e| e.1 > cut);
    }
}

/// Takes one attempt on every key at once, under the limiter lock, before the slow check
/// (the password hash) runs: parallel requests each use up an attempt. Returns false, and
/// takes nothing, when one of the keys that counts (`check` true) is used up. Give the
/// attempt back with `give_back` when it turns out not to be a failure.
pub fn reserve(app: &App, keys: &[(&str, u32, bool)]) -> bool {
    let mut m = app.limiter.lock().unwrap_or_else(|e| e.into_inner());
    let t = now();
    trim(&mut m, t);
    for (k, max, check) in keys {
        if !check {
            continue;
        }
        if let Some(e) = m.get(*k) {
            if t - e.1 <= WINDOW && e.0 >= *max {
                return false;
            }
        }
    }
    for (k, _, _) in keys {
        let e = m.entry(k.to_string()).or_insert((0, t));
        if t - e.1 > WINDOW {
            *e = (0, t);
        }
        e.0 += 1;
    }
    true
}

pub fn give_back(app: &App, keys: &[&str]) {
    let mut m = app.limiter.lock().unwrap_or_else(|e| e.into_inner());
    for k in keys {
        if let Some(e) = m.get_mut(*k) {
            e.0 = e.0.saturating_sub(1);
        }
    }
}

/// Failed sign-ins allowed per 15 minutes: for one address on one account, for one
/// address over all accounts, and for one account over all addresses. The last one is
/// well above the first two, so a single address cannot lock anyone out.
const PAIR_MAX: u32 = 10;
const IP_MAX: u32 = 30;
const USER_MAX: u32 = 100;

struct LoginKeys {
    pair: String,
    ip: String,
    user: String,
}

impl LoginKeys {
    fn new(ip: &str, username: &str) -> Self {
        // A short key whatever was typed, so the table cannot be filled with long names.
        let name: String = username.chars().take(64).collect();
        LoginKeys { pair: format!("login:{ip}|{name}"), ip: format!("ip:{ip}"), user: format!("user:{name}") }
    }

    /// Takes one attempt, or returns false when locked. `known`: the account already signed
    /// in from this address, so the limit shared with strangers does not apply to it.
    fn reserve(&self, app: &App, known: bool) -> bool {
        reserve(app, &[(&self.pair, PAIR_MAX, true), (&self.ip, IP_MAX, true), (&self.user, USER_MAX, !known)])
    }

    /// The attempt was not a failure (right password): it no longer counts.
    fn give_back(&self, app: &App) {
        give_back(app, &[&self.ip, &self.user]);
        app.limiter.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.pair);
    }
}

#[derive(Deserialize)]
pub struct LoginBody {
    username: String,
    password: String,
    #[serde(default)]
    code: Option<String>,
}

pub async fn login(State(app): State<App>, c: Client, Json(b): Json<LoginBody>) -> Result<Response, ApiError> {
    let (ip, ua) = (c.ip, c.ua);
    let username = b.username.trim().to_lowercase();
    let keys = LoginKeys::new(&ip, &username);
    let too_many = || ApiError(StatusCode::TOO_MANY_REQUESTS, "Too many failed attempts. Try again in 15 minutes.".into());
    let known = app
        .db
        .get()
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sessions s JOIN users u ON u.id = s.user_id WHERE u.username = ?1 AND s.ip = ?2 AND s.impersonator_id IS NULL)",
            params![username, ip],
            |r| r.get::<_, bool>(0),
        )?;
    // The attempt is taken now, before the password check, so parallel requests cannot all pass.
    if !keys.reserve(&app, known) {
        return Err(too_many());
    }

    let row: Option<(i64, String, String, Option<String>, bool)> = app.db.get().query_row(
        "SELECT id, password_hash, status, totp_secret, totp_enabled FROM users WHERE username = ?1",
        [&username],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, i64>(4)? != 0)),
    ).optional()?;

    let dummy = DUMMY.get_or_init(|| hash_password(&crate::util::random_password(16)).unwrap_or_default()).clone();
    let hash = row.as_ref().map(|r| r.1.clone()).unwrap_or(dummy);
    let good = verify_async(b.password.clone(), hash).await && row.is_some();
    // One plain line per failure in the journal, for tools like Fail2ban.
    let shown = if crate::util::valid_username(&username) || username == "admin" { username.clone() } else { "?".to_string() };
    let log_fail = |what: &str| eprintln!("failed sign-in for {shown} from {ip} ({what})");
    if !good {
        // The attempt taken above stays counted.
        log_fail("password");
        return Err(ApiError(StatusCode::UNAUTHORIZED, "Wrong username or password".into()));
    }
    let (id, _, status, secret, totp) = row.unwrap();
    if status != "active" {
        keys.give_back(&app);
        return Err(ApiError(StatusCode::FORBIDDEN, "This account is suspended".into()));
    }
    if totp {
        match b.code.as_deref().filter(|c| !c.trim().is_empty()) {
            None => {
                keys.give_back(&app);
                return Ok(Json(json!({ "need_code": true })).into_response());
            }
            Some(code) => {
                if !totp_ok(secret.as_deref().unwrap_or(""), code) {
                    log_fail("2fa code");
                    return Err(ApiError(StatusCode::UNAUTHORIZED, "Wrong 2FA code".into()));
                }
            }
        }
    }
    keys.give_back(&app);
    let cookie = new_session(&app, id, None, &ip, &ua)?;
    let user = load_user(&app.db.get(), id)?.ok_or_else(not_found)?;
    let auth = Auth { user: user.clone(), impersonator: None, session_id: None, ip, off: Vec::new() };
    auth.audit(&app.db, "login", "");
    Ok(with_cookie(json!({ "user": user }), cookie))
}

pub async fn logout(State(app): State<App>, auth: Auth) -> Result<Response, ApiError> {
    if let Some(sid) = auth.session_id {
        app.db.get().execute("DELETE FROM sessions WHERE id = ?1", [sid])?;
    }
    Ok(with_cookie(json!({ "ok": true }), session_cookie(&app, "", 0)))
}

pub async fn me(State(app): State<App>, auth: Auth) -> Res {
    // File manager tools and panel features (terminal, firewall...) this account has.
    let file_tools = super::files::tools_for(&auth).await;
    let conn = app.db.get();
    let package = match auth.user.package_id {
        Some(p) => accounts::package_json(&conn, p)?,
        None => Value::Null,
    };
    let os = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    let switched = is_switched(&auth);
    // The manager's personal account; while switched, the one of whoever switched.
    let owner = if switched { auth.impersonator.as_ref().unwrap_or(&auth.user) } else { &auth.user };
    let personal = personal_of(&conn, owner.id)?.map(|u| json!({ "id": u.id, "username": u.username }));
    Ok(Json(json!({
        "personal": personal,
        "switched": switched,
        "user": auth.user,
        "package": package,
        "impersonator": auth.impersonator.as_ref().map(|u| json!({ "id": u.id, "username": u.username, "role": u.role })),
        "hostname": os.trim(),
        "version": VERSION,
        "features_off": accounts::features_off(&conn, auth.user.id),
        "file_tools": file_tools,
        "brand": super::brand::for_user(&conn, &auth.user),
        "policies": accounts::POLICIES.iter().map(|(k, _)| (k.to_string(), json!(accounts::policy(&conn, k)))).collect::<serde_json::Map<_, _>>(),
    })))
}

pub async fn login_as(State(app): State<App>, auth: Auth, c: Client, Path(id): Path<i64>) -> Result<Response, ApiError> {
    let target = may_login_as(&app.db.get(), &auth, id)?;
    act_as(&app, &auth, &c, &target, "login_as")
}

/// Who `auth` may log in as with "Log in as": an account it manages, not itself,
/// and for a reseller only when the admin's policy allows it.
fn may_login_as(conn: &rusqlite::Connection, auth: &Auth, id: i64) -> Result<User, ApiError> {
    if auth.impersonator.is_some() {
        return Err(bad("Return to your own account first"));
    }
    if auth.is_reseller() && !accounts::policy(conn, "reseller_login_as") {
        return Err(ApiError(StatusCode::FORBIDDEN, "The server admin does not let resellers log in as their accounts".into()));
    }
    let target = load_user(conn, id)?.ok_or_else(not_found)?;
    if !auth.can_manage(&target) || target.id == auth.user.id {
        return Err(forbidden());
    }
    Ok(target)
}

/// True when the session was opened by a one-time sign-in link (or comes from one).
fn session_by_link(conn: &rusqlite::Connection, session: Option<i64>) -> Result<bool, ApiError> {
    Ok(match session {
        Some(s) => conn.query_row("SELECT sso FROM sessions WHERE id = ?1", [s], |r| r.get::<_, bool>(0)).optional()?.unwrap_or(false),
        None => false,
    })
}

/// Replaces the current session with one on `target`, remembering who acts. A session that
/// came from a one-time link keeps that mark.
fn act_as(app: &App, auth: &Auth, c: &Client, target: &User, action: &str) -> Result<Response, ApiError> {
    let by_link = session_by_link(&app.db.get(), auth.session_id)?;
    if let Some(sid) = auth.session_id {
        app.db.get().execute("DELETE FROM sessions WHERE id = ?1", [sid])?;
    }
    let cookie = open_session(app, target.id, Some(auth.user.id), by_link, &auth.ip, &c.ua)?;
    auth.audit(&app.db, action, &target.username);
    Ok(with_cookie(json!({ "ok": true }), cookie))
}

// ---------- personal account (level switch) ----------

/// The personal hosting account of an admin or reseller, if it has one.
pub fn personal_of(conn: &rusqlite::Connection, manager: i64) -> rusqlite::Result<Option<User>> {
    conn.query_row(&format!("SELECT {USER_COLS} FROM users WHERE personal_of = ?1"), [manager], user_from_row).optional()
}

/// True when a manager is working in its own personal account (not a real "Log in as").
pub fn is_switched(auth: &Auth) -> bool {
    auth.impersonator.as_ref().is_some_and(|i| auth.user.personal_of == Some(i.id))
}

/// The personal account `auth` may switch to: its own, whatever the "Log in as" policy says.
fn may_switch(conn: &rusqlite::Connection, auth: &Auth) -> Result<User, ApiError> {
    auth.require_manager()?;
    if auth.impersonator.is_some() {
        return Err(bad("Return to your own account first"));
    }
    let target = personal_of(conn, auth.user.id)?.ok_or_else(|| bad("Create your personal account first"))?;
    if !auth.can_manage(&target) || target.id == auth.user.id {
        return Err(forbidden());
    }
    Ok(target)
}

pub async fn switch_level(State(app): State<App>, auth: Auth, c: Client) -> Result<Response, ApiError> {
    let target = may_switch(&app.db.get(), &auth)?;
    act_as(&app, &auth, &c, &target, "switch_level")
}

#[derive(Deserialize)]
pub struct PersonalBody {
    username: String,
    package_id: Option<i64>,
}

/// Creates the signed-in admin's or reseller's personal hosting account. Its password
/// is random and never shown; it can be reset from the account page.
pub async fn create_personal(State(app): State<App>, auth: Auth, Json(b): Json<PersonalBody>) -> Res {
    auth.require_manager()?;
    if auth.impersonator.is_some() {
        return Err(bad("Return to your own account first"));
    }
    if personal_of(&app.db.get(), auth.user.id)?.is_some() {
        return Err(bad("You already have a personal account"));
    }
    let new = accounts::NewAccount {
        username: b.username,
        email: auth.user.email.clone(),
        password: crate::util::random_password(24),
        role: "user".into(),
        package_id: b.package_id,
        off: Vec::new(),
        personal_of: Some(auth.user.id),
    };
    let (id, warning) = accounts::create_account(&app, &auth, new).await?;
    let username: String = app.db.get().query_row("SELECT username FROM users WHERE id = ?1", [id], |r| r.get(0))?;
    Ok(Json(json!({ "id": id, "username": username, "warning": warning })))
}

/// One-time sign-in link for a billing system: the caller (admin, or the
/// account's reseller, usually with a write token) gets a path valid for 60 s.
pub async fn sso_create(State(app): State<App>, auth: Auth, Path(id): Path<i64>) -> Res {
    // A link signs in as the account, so it needs the same right as "Log in as".
    let target = may_login_as(&app.db.get(), &auth, id)?;
    if target.status != "active" {
        return Err(bad("This account is suspended"));
    }
    let code = hex(&random_bytes::<32>());
    app.db.get().execute(
        "INSERT INTO sso_codes (code_hash, user_id, created_by, expires_at) VALUES (?1,?2,?3,?4)",
        params![sha256_hex(code.as_bytes()), target.id, auth.user.id, now() + 60],
    )?;
    auth.audit(&app.db, "sso_link", &target.username);
    Ok(Json(json!({ "path": format!("/sso/{code}"), "expires_in": 60 })))
}

/// Opens a one-time sign-in link: signs the account in and goes to the dashboard.
pub async fn sso_open(State(app): State<App>, c: Client, Path(code): Path<String>) -> Response {
    let expired = || axum::response::Redirect::to("/login?sso=expired").into_response();
    if code.len() != 64 || !code.bytes().all(|b| b.is_ascii_hexdigit()) {
        return expired();
    }
    let row: Option<(i64, i64)> = {
        let conn = app.db.get();
        conn.query_row(
            "DELETE FROM sso_codes WHERE code_hash = ?1 AND expires_at >= ?2 RETURNING user_id, created_by",
            params![sha256_hex(code.as_bytes()), now()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .ok()
        .flatten()
    };
    let Some((uid, by)) = row else { return expired() };
    let user = match load_user(&app.db.get(), uid) {
        Ok(Some(u)) if u.status == "active" => u,
        _ => return expired(),
    };
    let Ok(cookie) = open_session(&app, user.id, None, true, &c.ip, &c.ua) else { return expired() };
    let _ = app.db.get().execute(
        "INSERT INTO audit (ts, actor_id, actor, as_user, action, target, ip) VALUES (?1,?2,?3,NULL,'sso_login',?4,?5)",
        params![now(), user.id, user.username, format!("link from user {by}"), c.ip],
    );
    let mut res = axum::response::Redirect::to("/").into_response();
    res.headers_mut().insert(SET_COOKIE, cookie);
    res
}

pub async fn return_to_self(State(app): State<App>, auth: Auth, c: Client) -> Result<Response, ApiError> {
    let Some(orig) = auth.impersonator.clone() else { return Err(bad("You are using your own account")) };
    let ua = c.ua;
    // Back from "Log in as" to a session opened by a one-time link: still a link session.
    let by_link = session_by_link(&app.db.get(), auth.session_id)?;
    if let Some(sid) = auth.session_id {
        app.db.get().execute("DELETE FROM sessions WHERE id = ?1", [sid])?;
    }
    let cookie = open_session(&app, orig.id, None, by_link, &auth.ip, &ua)?;
    Ok(with_cookie(json!({ "ok": true }), cookie))
}

/// Lasting access to an account (API tokens, 2FA, the email address) is for its holder:
/// not for someone using "Log in as", nor a session opened by a one-time link.
fn require_holder(conn: &rusqlite::Connection, auth: &Auth) -> Result<(), ApiError> {
    let by_link = session_by_link(conn, auth.session_id)?;
    if by_link || (auth.impersonator.is_some() && !is_switched(auth)) {
        return Err(ApiError(StatusCode::FORBIDDEN, "Only the account holder can do this, after signing in with the password".into()));
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct PasswordBody {
    current: String,
    new: String,
}

pub async fn change_password(State(app): State<App>, auth: Auth, Json(b): Json<PasswordBody>) -> Res {
    if auth.impersonator.is_some() {
        return Err(bad("Change this password from the account page instead"));
    }
    check_password_strength(&b.new)?;
    let hash: String = app.db.get().query_row("SELECT password_hash FROM users WHERE id = ?1", [auth.user.id], |r| r.get(0))?;
    if !verify_async(b.current, hash).await {
        return Err(bad("The current password is wrong"));
    }
    let h = hash_async(b.new).await?;
    let conn = app.db.get();
    conn.execute("UPDATE users SET password_hash = ?1 WHERE id = ?2", params![h, auth.user.id])?;
    // Sign out everywhere else.
    conn.execute("DELETE FROM sessions WHERE user_id = ?1 AND id != ?2", params![auth.user.id, auth.session_id.unwrap_or(0)])?;
    // A hosting account's tokens go too. Admins and resellers keep theirs: billing systems use them.
    if auth.user.role == "user" {
        conn.execute("DELETE FROM api_tokens WHERE user_id = ?1", [auth.user.id])?;
    }
    drop(conn);
    auth.audit(&app.db, "password_change", &auth.user.username);
    ok()
}

#[derive(Deserialize)]
pub struct EmailBody {
    email: String,
}

pub async fn change_email(State(app): State<App>, auth: Auth, Json(b): Json<EmailBody>) -> Res {
    let email = b.email.trim();
    if !email.is_empty() && (!email.contains('@') || email.len() > 200) {
        return Err(bad("Invalid email address"));
    }
    require_holder(&app.db.get(), &auth)?;
    app.db.get().execute("UPDATE users SET email = ?1 WHERE id = ?2", params![email, auth.user.id])?;
    ok()
}

pub async fn totp_setup(State(app): State<App>, auth: Auth) -> Res {
    require_holder(&app.db.get(), &auth)?;
    if auth.user.totp_enabled {
        return Err(bad("2FA is already on"));
    }
    let secret = base32(&random_bytes::<20>());
    app.db.get().execute("UPDATE users SET totp_secret = ?1 WHERE id = ?2", params![secret, auth.user.id])?;
    let uri = format!("otpauth://totp/litePanel:{}?secret={secret}&issuer=litePanel", auth.user.username);
    Ok(Json(json!({ "secret": secret, "uri": uri, "svg": qr_svg(&uri) })))
}

#[derive(Deserialize)]
pub struct CodeBody {
    #[serde(default)]
    code: String,
    #[serde(default)]
    password: String,
}

pub async fn totp_enable(State(app): State<App>, auth: Auth, Json(b): Json<CodeBody>) -> Res {
    require_holder(&app.db.get(), &auth)?;
    let secret: Option<String> = app.db.get().query_row("SELECT totp_secret FROM users WHERE id = ?1", [auth.user.id], |r| r.get(0))?;
    if !totp_ok(secret.as_deref().unwrap_or(""), &b.code) {
        return Err(bad("Wrong code. Check the time on your phone and try again."));
    }
    app.db.get().execute("UPDATE users SET totp_enabled = 1 WHERE id = ?1", [auth.user.id])?;
    auth.audit(&app.db, "2fa_on", &auth.user.username);
    ok()
}

pub async fn totp_disable(State(app): State<App>, auth: Auth, Json(b): Json<CodeBody>) -> Res {
    require_holder(&app.db.get(), &auth)?;
    let hash: String = app.db.get().query_row("SELECT password_hash FROM users WHERE id = ?1", [auth.user.id], |r| r.get(0))?;
    if !verify_async(b.password, hash).await {
        return Err(bad("The password is wrong"));
    }
    app.db.get().execute("UPDATE users SET totp_enabled = 0, totp_secret = NULL WHERE id = ?1", [auth.user.id])?;
    auth.audit(&app.db, "2fa_off", &auth.user.username);
    ok()
}

pub async fn sessions(State(app): State<App>, auth: Auth) -> Res {
    let conn = app.db.get();
    let mut st = conn.prepare(
        "SELECT id, ip, user_agent, created_at, last_seen FROM sessions WHERE user_id = ?1 AND impersonator_id IS NULL ORDER BY last_seen DESC",
    )?;
    let rows = st
        .query_map([auth.user.id], |r| {
            let id: i64 = r.get(0)?;
            Ok(json!({ "id": id, "ip": r.get::<_, String>(1)?, "user_agent": r.get::<_, String>(2)?,
                "created_at": r.get::<_, i64>(3)?, "last_seen": r.get::<_, i64>(4)?, "current": Some(id) == auth.session_id }))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(Value::Array(rows)))
}

pub async fn revoke_session(State(app): State<App>, auth: Auth, Path(id): Path<i64>) -> Res {
    app.db.get().execute("DELETE FROM sessions WHERE id = ?1 AND user_id = ?2", params![id, auth.user.id])?;
    ok()
}

pub async fn tokens(State(app): State<App>, auth: Auth) -> Res {
    let conn = app.db.get();
    let mut st = conn.prepare("SELECT id, name, scope, created_at, last_used FROM api_tokens WHERE user_id = ?1 ORDER BY id DESC")?;
    let rows = st
        .query_map([auth.user.id], |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "scope": r.get::<_, String>(2)?,
                "created_at": r.get::<_, i64>(3)?, "last_used": r.get::<_, Option<i64>>(4)? }))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(Value::Array(rows)))
}

#[derive(Deserialize)]
pub struct TokenBody {
    name: String,
    scope: String,
}

pub async fn create_token(State(app): State<App>, auth: Auth, Json(b): Json<TokenBody>) -> Res {
    require_holder(&app.db.get(), &auth)?;
    let name = b.name.trim();
    if name.is_empty() || name.len() > 60 {
        return Err(bad("Give the token a name"));
    }
    if b.scope != "read" && b.scope != "write" {
        return Err(bad("Scope must be read or write"));
    }
    let token = format!("lpt_{}", hex(&random_bytes::<32>()));
    app.db.get().execute(
        "INSERT INTO api_tokens (user_id, name, token_hash, scope, created_at) VALUES (?1,?2,?3,?4,?5)",
        params![auth.user.id, name, sha256_hex(token.as_bytes()), b.scope, now()],
    )?;
    auth.audit(&app.db, "token_create", name);
    Ok(Json(json!({ "token": token })))
}

pub async fn delete_token(State(app): State<App>, auth: Auth, Path(id): Path<i64>) -> Res {
    app.db.get().execute("DELETE FROM api_tokens WHERE id = ?1 AND user_id = ?2", params![id, auth.user.id])?;
    ok()
}

pub async fn cleanup_loop(db: Db) {
    loop {
        {
            let conn = db.get();
            let t = now();
            let _ = conn.execute("DELETE FROM sessions WHERE last_seen < ?1", [t - SESSION_IDLE]);
            let _ = conn.execute("DELETE FROM sso_codes WHERE expires_at < ?1", [t]);
            let _ = conn.execute("DELETE FROM audit WHERE ts < ?1", [t - 180 * 86400]);
            let _ = conn.execute("DELETE FROM tasks WHERE finished_at < ?1", [t - 30 * 86400]);
        }
        tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totp_rfc6238_vector() {
        // RFC 6238 test key "12345678901234567890", T = 59 s -> counter 1 -> 287082 (6 digits).
        assert_eq!(hotp(b"12345678901234567890", 1), 287082);
        let s = base32(b"12345678901234567890");
        assert_eq!(s, "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        assert_eq!(unbase32(&s).unwrap(), b"12345678901234567890");
    }

    #[test]
    fn switch_rules() {
        let dir = std::env::temp_dir().join(format!("lp-switch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = crate::panel::db::Db::open(dir.join("p.db").to_str().unwrap()).unwrap();
        let conn = db.get();
        // 1 admin, 2 reseller, 3 its customer, 4 its personal account, 5 another reseller,
        // 6 the admin's personal account.
        for (id, name, role, parent, personal) in [
            (1, "adm", "admin", None, None),
            (2, "res", "reseller", Some(1), None),
            (3, "cust", "user", Some(2), None),
            (4, "resme", "user", Some(2), Some(2)),
            (5, "res2", "reseller", Some(1), None),
            (6, "admme", "user", None, Some(1)),
        ] {
            conn.execute(
                "INSERT INTO users (id, username, password_hash, role, parent_id, personal_of, created_at) VALUES (?1,?2,'x',?3,?4,?5,0)",
                rusqlite::params![id, name, role, parent, personal],
            )
            .unwrap();
        }
        // One personal account per manager.
        assert!(conn.execute("INSERT INTO users (username, password_hash, role, parent_id, personal_of, created_at) VALUES ('dup','x','user',2,2,0)", []).is_err());
        let user = |id| crate::panel::load_user(&conn, id).unwrap().unwrap();
        let auth = |id, imp: Option<i64>| Auth { user: user(id), impersonator: imp.map(|i| user(i)), session_id: None, ip: String::new(), off: Vec::new() };
        db::set_setting(&conn, "policy:reseller_login_as", "0");
        // Policy off: the reseller still switches to its own personal account...
        assert_eq!(may_switch(&conn, &auth(2, None)).ok().map(|u| u.id), Some(4));
        // ...but cannot "Log in as" its customers, nor its personal account that way.
        assert!(may_login_as(&conn, &auth(2, None), 3).is_err());
        assert!(may_login_as(&conn, &auth(2, None), 4).is_err());
        // No personal account, or not a manager, or already acting as someone: no switch.
        assert!(may_switch(&conn, &auth(5, None)).is_err());
        assert!(may_switch(&conn, &auth(3, None)).is_err());
        assert!(may_switch(&conn, &auth(2, Some(1))).is_err());
        assert_eq!(may_switch(&conn, &auth(1, None)).ok().map(|u| u.id), Some(6));
        // Switched only when the account is the impersonator's own personal account.
        assert!(is_switched(&auth(4, Some(2))));
        assert!(!is_switched(&auth(3, Some(2))));
        assert!(!is_switched(&auth(4, Some(1))));
        assert!(!is_switched(&auth(4, None)));
        // Deleting a personal account frees the slot; deleting the manager unlinks it.
        conn.execute("DELETE FROM users WHERE id = 4", []).unwrap();
        assert!(personal_of(&conn, 2).unwrap().is_none());
        conn.execute("UPDATE users SET parent_id = NULL WHERE parent_id = 1", []).unwrap();
        conn.execute("DELETE FROM users WHERE id = 1", []).unwrap();
        assert_eq!(user(6).personal_of, None);
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_address_cannot_lock_an_account() {
        let dir = std::env::temp_dir().join(format!("lp-limit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = crate::panel::db::Db::open(dir.join("p.db").to_str().unwrap()).unwrap();
        let app = App { db, tls: false, limiter: Default::default() };
        let attacker = LoginKeys::new("198.51.100.7", "admin");
        for _ in 0..PAIR_MAX {
            assert!(attacker.reserve(&app, false));
        }
        assert!(!attacker.reserve(&app, false));
        // A right password gives its attempt back.
        let other = LoginKeys::new("203.0.113.5", "admin");
        assert!(other.reserve(&app, false));
        other.give_back(&app);
        // Many addresses together still reach the account limit, except for a known address.
        for i in 0..USER_MAX {
            LoginKeys::new(&format!("10.0.{}.{}", i / 200, i % 200), "admin").reserve(&app, false);
        }
        assert!(!LoginKeys::new("203.0.113.5", "admin").reserve(&app, false));
        assert!(LoginKeys::new("203.0.113.5", "admin").reserve(&app, true));
        assert!(LoginKeys::new("1.1.1.1", &"a".repeat(500_000)).user.len() < 80);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parallel_attempts_are_counted_before_the_check() {
        let dir = std::env::temp_dir().join(format!("lp-limit-par-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = crate::panel::db::Db::open(dir.join("p.db").to_str().unwrap()).unwrap();
        let app = App { db, tls: false, limiter: Default::default() };
        let passed = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let threads: Vec<_> = (0..64)
            .map(|_| {
                let (app, passed) = (app.clone(), passed.clone());
                std::thread::spawn(move || {
                    if LoginKeys::new("198.51.100.9", "admin").reserve(&app, false) {
                        passed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(passed.load(std::sync::atomic::Ordering::SeqCst), PAIR_MAX);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn limiter_table_is_capped() {
        let mut m = HashMap::new();
        for i in 0..(MAX_KEYS * 3) {
            trim(&mut m, 1000 + i as i64);
            m.insert(format!("ip:{i}"), (1, 1000 + i as i64));
        }
        assert!(m.len() <= MAX_KEYS);
        // The newest entries are kept.
        assert!(m.contains_key(&format!("ip:{}", MAX_KEYS * 3 - 1)));
    }

    #[test]
    fn password_roundtrip() {
        let h = hash_password("correct horse battery").unwrap();
        assert!(verify_password("correct horse battery", &h));
        assert!(!verify_password("wrong", &h));
    }
}
