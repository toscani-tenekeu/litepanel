//! Branding: name, logo, colour and help link, and resellers' name servers.
//!
//! The admin sets the server's branding and decides two things: whether it applies to
//! resellers and their accounts, and whether resellers may set their own. A reseller's
//! own choices win when the admin allows them. Hosting accounts get what is above them
//! and cannot change it.

use super::*;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use serde::Deserialize;

const DIR: &str = "/var/lib/litepanel/brand";
const MAX_LOGO: usize = 256 * 1024;

fn key(owner: Option<i64>, what: &str) -> String {
    match owner {
        Some(id) => format!("brand:{id}:{what}"),
        None => format!("brand:{what}"),
    }
}

fn get_s(conn: &rusqlite::Connection, owner: Option<i64>, what: &str) -> String {
    db::setting(conn, &key(owner, what)).unwrap_or_default()
}

fn flag(conn: &rusqlite::Connection, what: &str, default: bool) -> bool {
    match db::setting(conn, &key(None, what)).as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => default,
    }
}

/// The reseller above an account (itself when it is one), if any.
fn reseller_of(conn: &rusqlite::Connection, user: &User) -> Option<i64> {
    if user.role == "reseller" {
        return Some(user.id);
    }
    let parent = user.parent_id?;
    let role: String = conn.query_row("SELECT role FROM users WHERE id = ?1", [parent], |r| r.get(0)).ok()?;
    (role == "reseller").then_some(parent)
}

/// The pictures a brand may have: its logo for light and dark themes, and the browser
/// tab icon for each. "logo" keeps its old name and file, so existing logos stay.
const KINDS: [&str; 4] = ["logo", "logo_dark", "favicon", "favicon_dark"];

fn kind_of(k: Option<&str>) -> Result<&'static str, ApiError> {
    let k = k.unwrap_or("logo");
    KINDS.iter().copied().find(|x| *x == k).ok_or_else(|| bad("Unknown picture"))
}

fn logo_url(conn: &rusqlite::Connection, owner: Option<i64>, kind: &str) -> String {
    let v = get_s(conn, owner, kind);
    if v.is_empty() {
        return String::new();
    }
    let who = owner.map(|o| o.to_string()).unwrap_or_else(|| "admin".into());
    format!("/api/brand/logo/{who}?kind={kind}&v={v}")
}

fn own(conn: &rusqlite::Connection, owner: Option<i64>) -> Value {
    json!({
        "name": get_s(conn, owner, "name"),
        "color": get_s(conn, owner, "color"),
        "help_url": get_s(conn, owner, "help_url"),
        "logo": logo_url(conn, owner, "logo"),
        "logo_dark": logo_url(conn, owner, "logo_dark"),
        "favicon": logo_url(conn, owner, "favicon"),
        "favicon_dark": logo_url(conn, owner, "favicon_dark"),
    })
}

/// What an account sees: field by field, the reseller's (when allowed), then the
/// admin's (for everyone, or only the admin's own direct accounts), then the default.
pub fn for_user(conn: &rusqlite::Connection, user: &User) -> Value {
    let admin = own(conn, None);
    if user.role == "admin" {
        return admin;
    }
    let apply_all = flag(conn, "apply_all", true);
    let allow_resellers = flag(conn, "allow_resellers", true);
    let reseller = reseller_of(conn, user);
    let mine = match reseller {
        Some(r) if allow_resellers => own(conn, Some(r)),
        _ => json!({}),
    };
    // Direct accounts of the admin always get the admin's branding.
    let admin_applies = apply_all || reseller.is_none();
    let mut out = json!({});
    for f in ["name", "color", "help_url", "logo", "logo_dark", "favicon", "favicon_dark"] {
        let pick = mine[f].as_str().filter(|s| !s.is_empty()).map(str::to_string).or_else(|| {
            if admin_applies {
                admin[f].as_str().filter(|s| !s.is_empty()).map(str::to_string)
            } else {
                None
            }
        });
        out[f] = json!(pick.unwrap_or_default());
    }
    out
}

/// The reseller's name servers for an account's new zones ("" when the server's are used).
pub fn nameservers_for(conn: &rusqlite::Connection, user: &User) -> (String, String) {
    match reseller_of(conn, user) {
        Some(r) => (get_s(conn, Some(r), "ns1"), get_s(conn, Some(r), "ns2")),
        None => (String::new(), String::new()),
    }
}

fn owner_key(auth: &Auth) -> Result<Option<i64>, ApiError> {
    if auth.is_admin() {
        Ok(None)
    } else if auth.is_reseller() {
        Ok(Some(auth.user.id))
    } else {
        Err(forbidden())
    }
}

/// The sign-in page: the server's branding (no account yet).
pub async fn public_brand(State(app): State<App>) -> Res {
    let conn = app.db.get();
    Ok(Json(own(&conn, None)))
}

pub async fn get_brand(State(app): State<App>, auth: Auth) -> Res {
    let owner = owner_key(&auth)?;
    let conn = app.db.get();
    let mut v = own(&conn, owner);
    v["ns1"] = json!(get_s(&conn, owner, "ns1"));
    v["ns2"] = json!(get_s(&conn, owner, "ns2"));
    v["reseller"] = json!(owner.is_some());
    v["apply_all"] = json!(flag(&conn, "apply_all", true));
    v["allow_resellers"] = json!(flag(&conn, "allow_resellers", true));
    // A reseller sees whether its own branding is used at all.
    v["allowed"] = json!(owner.is_none() || flag(&conn, "allow_resellers", true));
    Ok(Json(v))
}

#[derive(Deserialize)]
pub struct BrandBody {
    #[serde(default)]
    name: String,
    #[serde(default)]
    color: String,
    #[serde(default)]
    help_url: String,
    #[serde(default)]
    ns1: String,
    #[serde(default)]
    ns2: String,
    #[serde(default)]
    apply_all: Option<bool>,
    #[serde(default)]
    allow_resellers: Option<bool>,
}

fn valid_host(s: &str) -> bool {
    let s = s.trim_end_matches('.');
    s.len() <= 253
        && s.contains('.')
        && s.split('.').all(|l| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
}

fn valid_color(s: &str) -> bool {
    s.is_empty() || (s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit()))
}

fn valid_url(s: &str) -> bool {
    s.is_empty()
        || ((s.starts_with("https://") || s.starts_with("http://") || s.starts_with("mailto:"))
            && s.len() <= 300
            && !s.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '<' || c == '>'))
}

pub async fn set_brand(State(app): State<App>, auth: Auth, Json(b): Json<BrandBody>) -> Res {
    let owner = owner_key(&auth)?;
    let name = b.name.trim();
    if name.chars().count() > 40 || name.chars().any(|c| c.is_control() || c == '<' || c == '>') {
        return Err(bad("Use up to 40 characters for the name, without < or >"));
    }
    let color = b.color.trim().to_ascii_lowercase();
    if !valid_color(&color) {
        return Err(bad("Use a colour like #0f62fe"));
    }
    let help = b.help_url.trim();
    if !valid_url(help) {
        return Err(bad("The help link must start with https://, http:// or mailto:"));
    }
    let ns1 = b.ns1.trim().trim_end_matches('.').to_ascii_lowercase();
    let ns2 = b.ns2.trim().trim_end_matches('.').to_ascii_lowercase();
    if owner.is_some() {
        for n in [&ns1, &ns2] {
            if !n.is_empty() && !valid_host(n) {
                return Err(bad(format!("{n} is not a full name, like ns1.example.com")));
            }
        }
        if ns1.is_empty() && !ns2.is_empty() {
            return Err(bad("Set the first name server before the second"));
        }
    }
    let conn = app.db.get();
    db::set_setting(&conn, &key(owner, "name"), name);
    db::set_setting(&conn, &key(owner, "color"), &color);
    db::set_setting(&conn, &key(owner, "help_url"), help);
    if owner.is_some() {
        db::set_setting(&conn, &key(owner, "ns1"), &ns1);
        db::set_setting(&conn, &key(owner, "ns2"), &ns2);
    } else {
        if let Some(v) = b.apply_all {
            db::set_setting(&conn, &key(None, "apply_all"), if v { "1" } else { "0" });
        }
        if let Some(v) = b.allow_resellers {
            db::set_setting(&conn, &key(None, "allow_resellers"), if v { "1" } else { "0" });
        }
    }
    drop(conn);
    auth.audit(&app.db, "brand_update", name);
    Ok(Json(json!({ "ok": true })))
}

/// PNG, JPEG or WebP, told apart by their first bytes. SVG is refused: it can carry scripts.
fn image_kind(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if b.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else if is_svg(b) {
        Some("image/svg+xml")
    } else if b.len() > 6 && b.starts_with(&[0, 0, 1, 0]) {
        // Favicons are often .ico files.
        Some("image/x-icon")
    } else {
        None
    }
}

/// An SVG without anything that could run: no scripts, event handlers, javascript: links
/// or embedded HTML. It is also served with a CSP that forbids scripts.
fn is_svg(b: &[u8]) -> bool {
    let Ok(t) = std::str::from_utf8(b) else { return false };
    let l = t.trim_start_matches('\u{feff}').trim_start().to_ascii_lowercase();
    if !(l.starts_with("<svg") || l.starts_with("<?xml") || l.starts_with("<!--")) || !l.contains("<svg") {
        return false;
    }
    let bad = ["<script", "javascript:", "<foreignobject", "<iframe", "<embed", "<object", "data:text/html"];
    if bad.iter().any(|x| l.contains(x)) {
        return false;
    }
    // on...= attributes (onload, onclick...)
    let bytes = l.as_bytes();
    for i in 1..bytes.len().saturating_sub(3) {
        if bytes[i] == b'o' && bytes[i + 1] == b'n' && bytes[i - 1].is_ascii_whitespace() {
            let rest = &l[i + 2..];
            let name: String = rest.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
            if !name.is_empty() && rest[name.len()..].trim_start().starts_with('=') {
                return false;
            }
        }
    }
    true
}

fn logo_path(owner: Option<i64>, kind: &str) -> String {
    let who = owner.map(|o| o.to_string()).unwrap_or_else(|| "admin".into());
    if kind == "logo" { format!("{DIR}/{who}.img") } else { format!("{DIR}/{who}.{kind}.img") }
}

#[derive(serde::Deserialize, Default)]
pub struct KindQ {
    kind: Option<String>,
}

pub async fn put_logo(State(app): State<App>, auth: Auth, Query(q): Query<KindQ>, body: Bytes) -> Res {
    let owner = owner_key(&auth)?;
    let kind = kind_of(q.kind.as_deref())?;
    if body.len() > MAX_LOGO {
        return Err(bad("The logo must be 256 KB or less"));
    }
    let mime = image_kind(&body).ok_or_else(|| bad("Use a PNG, JPEG, WebP, ICO or SVG image (SVG without scripts)"))?;
    std::fs::create_dir_all(DIR).map_err(|e| bad(e.to_string()))?;
    let path = logo_path(owner, kind);
    std::fs::write(format!("{path}.new"), &body).map_err(|e| bad(e.to_string()))?;
    std::fs::rename(format!("{path}.new"), &path).map_err(|e| bad(e.to_string()))?;
    let conn = app.db.get();
    // The value changes on every upload, so browsers fetch the new picture.
    db::set_setting(&conn, &key(owner, kind), &format!("{}{}", &mime[6..7], crate::util::now()));
    drop(conn);
    auth.audit(&app.db, "brand_logo", kind);
    Ok(Json(json!({ "ok": true })))
}

pub async fn delete_logo(State(app): State<App>, auth: Auth, Query(q): Query<KindQ>) -> Res {
    let owner = owner_key(&auth)?;
    let kind = kind_of(q.kind.as_deref())?;
    let _ = std::fs::remove_file(logo_path(owner, kind));
    db::set_setting(&app.db.get(), &key(owner, kind), "");
    auth.audit(&app.db, "brand_logo_remove", kind);
    Ok(Json(json!({ "ok": true })))
}

/// Logos are public (the sign-in page shows the server's), and never scripts.
pub async fn get_logo(Path(who): Path<String>, Query(q): Query<KindQ>) -> Response {
    let Ok(kind) = kind_of(q.kind.as_deref()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let owner = if who == "admin" {
        None
    } else {
        match who.parse::<i64>() {
            Ok(id) => Some(id),
            Err(_) => return StatusCode::NOT_FOUND.into_response(),
        }
    };
    let Ok(bytes) = std::fs::read(logo_path(owner, kind)) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(mime) = image_kind(&bytes) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, "public, max-age=86400"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::CONTENT_SECURITY_POLICY, "default-src 'none'; style-src 'unsafe-inline'; sandbox"),
        ],
        bytes,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts() {
        assert!(valid_host("ns1.example.com"));
        assert!(valid_host("ns1.example.com."));
        assert!(!valid_host("ns1"));
        assert!(!valid_host("-a.example.com"));
        assert!(!valid_host("a..example.com"));
        assert!(!valid_host("a b.example.com"));
    }

    #[test]
    fn who_sees_what() {
        let dir = std::env::temp_dir().join(format!("lp-brand-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = crate::panel::db::Db::open(dir.join("p.db").to_str().unwrap()).unwrap();
        let conn = db.get();
        for (id, name, role, parent) in [(1, "adm", "admin", None), (2, "res", "reseller", Some(1)), (3, "ru", "user", Some(2)), (4, "au", "user", Some(1))] {
            conn.execute(
                "INSERT INTO users (id, username, password_hash, role, parent_id, created_at) VALUES (?1,?2,'x',?3,?4,0)",
                rusqlite::params![id, name, role, parent],
            )
            .unwrap();
        }
        let user = |id| crate::panel::load_user(&conn, id).unwrap().unwrap();
        let name = |id| for_user(&conn, &user(id))["name"].as_str().unwrap().to_string();
        db::set_setting(&conn, "brand:name", "AdminCo");
        // Defaults: admin branding everywhere; reseller has none of its own yet.
        assert_eq!((name(1), name(2), name(3), name(4)), ("AdminCo".into(), "AdminCo".into(), "AdminCo".into(), "AdminCo".into()));
        db::set_setting(&conn, "brand:2:name", "ResCo");
        assert_eq!((name(2), name(3), name(4)), ("ResCo".into(), "ResCo".into(), "AdminCo".into()));
        // Resellers not allowed: their accounts get the admin's.
        db::set_setting(&conn, "brand:allow_resellers", "0");
        assert_eq!((name(2), name(3)), ("AdminCo".into(), "AdminCo".into()));
        // Admin branding not applied to resellers either: plain litePanel there, but the
        // admin's own accounts keep it.
        db::set_setting(&conn, "brand:apply_all", "0");
        assert_eq!((name(2), name(3), name(4)), ("".into(), "".into(), "AdminCo".into()));
        // Allowed again: the reseller's own.
        db::set_setting(&conn, "brand:allow_resellers", "1");
        assert_eq!(name(3), "ResCo");
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn colors_urls_images() {
        assert!(valid_color("#0f62fe") && valid_color("") && !valid_color("blue") && !valid_color("#12345g"));
        assert!(valid_url("https://help.example.com/x") && valid_url("mailto:a@b.c") && !valid_url("javascript:alert(1)"));
        assert_eq!(image_kind(b"\x89PNG\r\n\x1a\nxxxx"), Some("image/png"));
        assert_eq!(image_kind(b"<svg onload=alert(1)>"), None);
    }
}

#[cfg(test)]
mod svg_tests {
    #[test]
    fn svg_checks() {
        assert!(super::is_svg(b"<svg xmlns='http://www.w3.org/2000/svg'><path d='M0 0'/></svg>"));
        assert!(super::is_svg(b"<?xml version='1.0'?><svg><rect width='1' height='1'/></svg>"));
        assert!(!super::is_svg(b"<svg><script>alert(1)</script></svg>"));
        assert!(!super::is_svg(b"<svg onload=\"alert(1)\"></svg>"));
        assert!(!super::is_svg(b"<svg><a href='javascript:x'>a</a></svg>"));
        assert!(!super::is_svg(b"<html><svg></svg></html>"));
        // "font" or "position" contain "on" but are not handlers.
        assert!(super::is_svg(b"<svg><text font-family='x' transform='translate(1)'>on</text></svg>"));
    }
}
