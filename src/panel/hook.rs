//! Push-to-deploy webhooks: `POST /hook/<addon>/<token>`.
//!
//! The route is open (GitHub, GitLab and Gitea cannot sign in), so it does almost nothing itself: it
//! checks the shape of the address, rate limits the caller, caps the body, answers 202 and hands the
//! request to the addon's own `webhook` script (through the root agent) in the background. The addon
//! decides whether the token and the signature are right.

use super::*;
use crate::proto::{self, Req};
use axum::body::Bytes;
use axum::extract::{Path, State};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// The largest body accepted (GitHub's push payloads are usually a few KB).
pub const MAX_BODY: usize = 64 * 1024;
/// Requests per address per window.
const MAX_PER_WINDOW: u32 = 30;
const WINDOW: i64 = 60;
/// Hooks running at once; more are told to retry.
const MAX_RUNNING: usize = 8;
static RUNNING: AtomicUsize = AtomicUsize::new(0);

/// Headers the addon script may need, passed on as they are.
const HEADERS: &[&str] = &[
    "x-hub-signature-256",
    "x-gitlab-token",
    "x-gitea-signature",
    "x-github-event",
    "x-gitlab-event",
    "x-gitea-event",
];

/// A token is 32 to 64 hex characters.
pub fn valid_token(t: &str) -> bool {
    (32..=64).contains(&t.len()) && t.bytes().all(|c| c.is_ascii_hexdigit())
}

/// Counts one request for `key`; false once it is past `max` in the current window.
pub fn allow(map: &mut HashMap<String, (u32, i64)>, key: &str, now: i64, max: u32, window: i64) -> bool {
    // Keep the table small: drop what is old enough to be reset anyway.
    if map.len() > 5000 {
        map.retain(|_, e| now - e.1 <= 15 * 60);
    }
    let e = map.entry(key.to_string()).or_insert((0, now));
    if now - e.1 > window {
        *e = (0, now);
    }
    e.0 += 1;
    e.0 <= max
}

fn header_value(v: &str) -> bool {
    v.len() <= 300 && v.bytes().all(|c| (0x20..0x7f).contains(&c))
}

pub async fn receive(State(app): State<App>, c: Client, Path((addon, token)): Path<(String, String)>, headers: HeaderMap, body: Bytes) -> Response {
    if !crate::addons::valid_id(&addon) || !valid_token(&token) {
        return not_found().into_response();
    }
    let ok = {
        let mut m = app.limiter.lock().unwrap_or_else(|e| e.into_inner());
        allow(&mut m, &format!("hook:{}", c.ip), crate::util::now(), MAX_PER_WINDOW, WINDOW)
    };
    if !ok {
        // Not logged: a flood would fill the journal.
        return (StatusCode::TOO_MANY_REQUESTS, Json(json!({ "error": "Too many requests" }))).into_response();
    }
    // The signature is computed over the exact bytes, so the body must stay text.
    let Ok(body) = String::from_utf8(body.to_vec()) else {
        return bad("The body must be text").into_response();
    };
    if RUNNING.fetch_add(1, Ordering::SeqCst) >= MAX_RUNNING {
        RUNNING.fetch_sub(1, Ordering::SeqCst);
        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": "Busy, try again" }))).into_response();
    }
    let hs: Vec<(String, String)> = HEADERS
        .iter()
        .filter_map(|n| headers.get(*n).and_then(|v| v.to_str().ok()).filter(|v| header_value(v)).map(|v| (n.to_string(), v.to_string())))
        .collect();
    let ip = c.ip;
    tokio::spawn(async move {
        let r = proto::call(&Req::AddonWebhook { addon: addon.clone(), token, headers: hs, body }, Duration::from_secs(90)).await;
        RUNNING.fetch_sub(1, Ordering::SeqCst);
        // The token stays out of the log; the addon's own output says what happened.
        match r {
            Ok(v) => eprintln!("webhook {addon} from {ip}: {}", v["output"].as_str().unwrap_or("").trim().replace('\n', " | ")),
            Err(e) => eprintln!("webhook {addon} from {ip}: {e}"),
        }
    });
    (StatusCode::ACCEPTED, Json(json!({ "ok": true }))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens() {
        assert!(valid_token(&"a".repeat(32)));
        assert!(valid_token(&"0123456789abcdefABCDEF".repeat(3)[..64]));
        assert!(!valid_token(&"a".repeat(31)));
        assert!(!valid_token(&"a".repeat(65)));
        assert!(!valid_token(&format!("{}g", "a".repeat(31))));
        assert!(!valid_token(&format!("../{}", "a".repeat(29))));
        assert!(!valid_token(""));
    }

    #[test]
    fn rate_limit() {
        let mut m = HashMap::new();
        for _ in 0..3 {
            assert!(allow(&mut m, "hook:1.2.3.4", 100, 3, 60));
        }
        assert!(!allow(&mut m, "hook:1.2.3.4", 110, 3, 60));
        // Another address has its own count.
        assert!(allow(&mut m, "hook:5.6.7.8", 110, 3, 60));
        // The window passes: allowed again.
        assert!(allow(&mut m, "hook:1.2.3.4", 161, 3, 60));
    }

    #[test]
    fn header_values() {
        assert!(header_value("sha256=abc"));
        assert!(!header_value("a\nb"));
        assert!(!header_value(&"a".repeat(301)));
    }
}
