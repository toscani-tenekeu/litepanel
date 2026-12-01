//! Web terminal: a WebSocket between the browser and a terminal session in the agent.

use super::*;
use crate::proto::Req;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

#[derive(Deserialize)]
pub struct TermQ {
    /// "self" (the hosting account), "root" (admin), or "vps:<name>".
    target: String,
    #[serde(default = "cols")]
    cols: u16,
    #[serde(default = "rows")]
    rows: u16,
}
fn cols() -> u16 { 100 }
fn rows() -> u16 { 30 }

/// Browsers send Origin with WebSockets: only pages of this panel may open a terminal.
fn same_origin(h: &HeaderMap) -> bool {
    let host = h.get("host").and_then(|v| v.to_str().ok()).unwrap_or("");
    let origin = h.get("origin").and_then(|v| v.to_str().ok()).unwrap_or("");
    let o = origin.split_once("://").map(|x| x.1).unwrap_or("");
    !host.is_empty() && o == host
}

pub async fn ws(State(app): State<App>, auth: Auth, headers: HeaderMap, Query(q): Query<TermQ>, up: WebSocketUpgrade) -> Result<Response, ApiError> {
    if !same_origin(&headers) {
        return Err(ApiError(StatusCode::FORBIDDEN, "Open the terminal from the panel".into()));
    }
    let (kind, user, vps) = if q.target == "root" {
        auth.require_admin()?;
        ("root", String::new(), String::new())
    } else if q.target == "self" {
        ("user", files::owner(&auth)?, String::new())
    } else if let Some(v) = q.target.strip_prefix("vps:") {
        ("vps", files::owner(&auth)?, v.to_string())
    } else {
        return Err(bad("Unknown terminal"));
    };
    if kind != "root" && db::setting(&app.db.get(), "terminal_users").as_deref() == Some("0") {
        return Err(ApiError(StatusCode::FORBIDDEN, "The web terminal is turned off on this server".into()));
    }
    files::need_panel(&auth, "terminal").await?;
    if kind != "root" {
        let off = crate::panel::accounts::features_off(&app.db.get(), auth.user.id);
        let need = if kind == "vps" { "vps" } else { "terminal" };
        if off.iter().any(|f| f == need) {
            return Err(ApiError(StatusCode::FORBIDDEN, "Your package does not include this".into()));
        }
    }
    auth.audit(&app.db, "terminal_open", &q.target);
    let (c, r) = (q.cols, q.rows);
    Ok(up.max_message_size(1 << 20).on_upgrade(move |socket| bridge(socket, kind, user, vps, c, r)))
}

async fn bridge(socket: WebSocket, kind: &'static str, user: String, vps: String, cols: u16, rows: u16) {
    let (mut tx, mut rx) = socket.split();
    let fail = |e: String| Message::Text(format!("\r\n\x1b[31m{e}\x1b[0m\r\n").into());
    let Ok(stream) = UnixStream::connect(crate::util::AGENT_SOCK).await else {
        let _ = tx.send(fail("The system agent is not running".into())).await;
        return;
    };
    let (r, mut w) = stream.into_split();
    let mut line = serde_json::to_vec(&Req::TermOpen { kind: kind.into(), user, vps, cols, rows }).unwrap_or_default();
    line.push(b'\n');
    if w.write_all(&line).await.is_err() {
        return;
    }
    let mut reader = BufReader::new(r);
    let mut reply = String::new();
    if reader.read_line(&mut reply).await.is_err() {
        return;
    }
    let v: Value = serde_json::from_str(&reply).unwrap_or(Value::Null);
    if v["ok"] != json!(true) {
        let _ = tx.send(fail(v["error"].as_str().unwrap_or("The terminal could not start").to_string())).await;
        let _ = tx.close().await;
        return;
    }
    let mut r = reader.into_inner();
    let down = async move {
        let mut buf = vec![0u8; 16384];
        loop {
            match r.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if tx.send(Message::Binary(buf[..n].to_vec().into())).await.is_err() {
                        break;
                    }
                }
            }
        }
        let _ = tx.close().await;
    };
    let up = async move {
        while let Some(Ok(m)) = rx.next().await {
            let frame = match m {
                // Keystrokes come as binary; a resize as JSON text: {"cols":120,"rows":40}.
                Message::Binary(b) => {
                    let mut f = Vec::with_capacity(b.len() + 3);
                    for chunk in b.chunks(60000) {
                        f.push(0u8);
                        f.extend_from_slice(&(chunk.len() as u16).to_be_bytes());
                        f.extend_from_slice(chunk);
                    }
                    f
                }
                Message::Text(t) => {
                    let v: Value = serde_json::from_str(t.as_str()).unwrap_or(Value::Null);
                    let (c, r) = (v["cols"].as_u64().unwrap_or(0) as u16, v["rows"].as_u64().unwrap_or(0) as u16);
                    if c == 0 || r == 0 {
                        continue;
                    }
                    let mut f = vec![1u8, 0, 4];
                    f.extend_from_slice(&c.to_be_bytes());
                    f.extend_from_slice(&r.to_be_bytes());
                    f
                }
                Message::Close(_) => break,
                _ => continue,
            };
            if w.write_all(&frame).await.is_err() {
                break;
            }
        }
    };
    tokio::select! {
        _ = down => {}
        _ = up => {}
    }
}
