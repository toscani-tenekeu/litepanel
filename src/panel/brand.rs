//! Branding and name servers: the admin names the panel for the whole server; a
//! reseller can give its own accounts another name and its own name servers.

use super::*;
use axum::extract::State;
use serde::Deserialize;

fn key(owner: Option<i64>, what: &str) -> String {
    match owner {
        Some(id) => format!("brand:{id}:{what}"),
        None => format!("brand:{what}"),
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

/// The panel name an account sees.
pub fn name_for(conn: &rusqlite::Connection, user: &User) -> String {
    reseller_of(conn, user)
        .and_then(|r| db::setting(conn, &key(Some(r), "name")))
        .filter(|s| !s.is_empty())
        .or_else(|| db::setting(conn, &key(None, "name")).filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "litePanel".into())
}

/// The reseller's name servers for an account's new zones ("" when the server's are used).
pub fn nameservers_for(conn: &rusqlite::Connection, user: &User) -> (String, String) {
    match reseller_of(conn, user) {
        Some(r) => (db::setting(conn, &key(Some(r), "ns1")).unwrap_or_default(), db::setting(conn, &key(Some(r), "ns2")).unwrap_or_default()),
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

pub async fn get_brand(State(app): State<App>, auth: Auth) -> Res {
    let owner = owner_key(&auth)?;
    let conn = app.db.get();
    let g = |w: &str| db::setting(&conn, &key(owner, w)).unwrap_or_default();
    Ok(Json(json!({ "name": g("name"), "ns1": g("ns1"), "ns2": g("ns2"), "reseller": owner.is_some() })))
}

#[derive(Deserialize)]
pub struct BrandBody {
    #[serde(default)]
    name: String,
    #[serde(default)]
    ns1: String,
    #[serde(default)]
    ns2: String,
}

fn valid_host(s: &str) -> bool {
    let s = s.trim_end_matches('.');
    s.len() <= 253
        && s.contains('.')
        && s.split('.').all(|l| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
}

pub async fn set_brand(State(app): State<App>, auth: Auth, Json(b): Json<BrandBody>) -> Res {
    let owner = owner_key(&auth)?;
    let name = b.name.trim();
    if name.chars().count() > 40 || name.chars().any(|c| c.is_control() || c == '<' || c == '>') {
        return Err(bad("Use up to 40 characters for the name, without < or >"));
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
    if owner.is_some() {
        db::set_setting(&conn, &key(owner, "ns1"), &ns1);
        db::set_setting(&conn, &key(owner, "ns2"), &ns2);
    }
    drop(conn);
    auth.audit(&app.db, "brand_update", name);
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::valid_host;

    #[test]
    fn hosts() {
        assert!(valid_host("ns1.example.com"));
        assert!(valid_host("ns1.example.com."));
        assert!(!valid_host("ns1"));
        assert!(!valid_host("-a.example.com"));
        assert!(!valid_host("a..example.com"));
        assert!(!valid_host("a b.example.com"));
    }
}
