//! Addon pages (admin only) and the event queue that runs addon hooks.

use super::*;
use crate::proto::{self, Req};
use axum::extract::{Path, State};
use serde::Deserialize;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::mpsc;

// ---------- events ----------

static QUEUE: OnceLock<mpsc::UnboundedSender<(String, Value)>> = OnceLock::new();

/// Starts the worker that hands core events to addon hooks, one at a time
/// and in order. Hook failures show up on the Tasks page.
pub fn start_events(db: Db) {
    let (tx, mut rx) = mpsc::unbounded_channel::<(String, Value)>();
    let _ = QUEUE.set(tx);
    tokio::spawn(async move {
        while let Some((event, data)) = rx.recv().await {
            let res = proto::call(&Req::AddonHooks { event: event.clone(), data }, Duration::from_secs(1800)).await;
            let failures: Vec<(String, String)> = match res {
                Ok(v) => v
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|r| r["ok"] != json!(true))
                    .map(|r| (r["name"].as_str().unwrap_or("Addon").to_string(), r["output"].as_str().unwrap_or("").to_string()))
                    .collect(),
                Err(e) => vec![("Addons".to_string(), e)],
            };
            for (name, log) in failures {
                let t = crate::util::now();
                let _ = db.get().execute(
                    "INSERT INTO tasks (kind, title, status, log, created_by, created_at, finished_at) VALUES ('hook', ?1, 'failed', ?2, 'system', ?3, ?3)",
                    params![format!("{name}: {event}"), log, t],
                );
            }
        }
    });
}

/// Queues an event for addons. Never blocks the request.
pub fn emit(event: &str, data: Value) {
    if let Some(q) = QUEUE.get() {
        let _ = q.send((event.to_string(), data));
    }
}

pub fn home(username: &str) -> String {
    format!("/home/{username}")
}

// ---------- routes ----------

pub async fn list(auth: Auth) -> Res {
    auth.require_admin()?;
    Ok(Json(proto::quick(Req::AddonList).await.map_err(agent_err)?))
}

pub async fn catalog(auth: Auth) -> Res {
    auth.require_admin()?;
    Ok(Json(proto::call(&Req::AddonCatalog, Duration::from_secs(90)).await.map_err(agent_err)?))
}

#[derive(Deserialize, Default)]
pub struct InstallBody {
    #[serde(default)]
    registry: Option<String>,
}

/// The body is optional: no body (or no "registry") means the official source.
pub async fn install(State(app): State<App>, auth: Auth, Path(id): Path<String>, body: axum::body::Bytes) -> Res {
    auth.require_admin()?;
    if !crate::addons::valid_id(&id) {
        return Err(bad("Invalid addon id"));
    }
    let b: InstallBody = if body.iter().all(|c| c.is_ascii_whitespace()) { InstallBody::default() } else { serde_json::from_slice(&body).map_err(|_| bad("Invalid request"))? };
    let registry = b.registry.filter(|r| !r.is_empty()).unwrap_or_else(|| "official".into());
    let job_id = id.clone();
    let job_reg = registry.clone();
    let task = tasks::spawn(&app.db, "addon", &format!("Install addon {id}"), &auth.user.username, async move {
        let v = proto::call(&Req::AddonInstall { id: job_id, registry: job_reg }, Duration::from_secs(1200)).await?;
        let head = format!("Installed {} {}{}.", v["id"].as_str().unwrap_or(""), v["version"].as_str().unwrap_or(""), if v["upgrade"] == json!(true) { " (update)" } else { "" });
        Ok(format!("{head}\n\n{}", v["log"].as_str().unwrap_or("")).trim().to_string())
    })?;
    auth.audit(&app.db, "addon_install", &if registry == "official" { id.clone() } else { format!("{id} from {registry}") });
    Ok(Json(json!({ "task": task })))
}

pub async fn uninstall(State(app): State<App>, auth: Auth, Path(id): Path<String>) -> Res {
    auth.require_admin()?;
    let job_id = id.clone();
    let task = tasks::spawn(&app.db, "addon", &format!("Remove addon {id}"), &auth.user.username, async move {
        let v = proto::call(&Req::AddonUninstall { id: job_id }, Duration::from_secs(900)).await?;
        Ok(format!("Removed.\n\n{}", v["log"].as_str().unwrap_or("")).trim().to_string())
    })?;
    auth.audit(&app.db, "addon_uninstall", &id);
    Ok(Json(json!({ "task": task })))
}

#[derive(Deserialize)]
pub struct EnableBody {
    enabled: bool,
}

pub async fn enable(State(app): State<App>, auth: Auth, Path(id): Path<String>, Json(b): Json<EnableBody>) -> Res {
    auth.require_admin()?;
    let v = proto::call(&Req::AddonEnable { id: id.clone(), enabled: b.enabled }, Duration::from_secs(330)).await.map_err(agent_err)?;
    auth.audit(&app.db, if b.enabled { "addon_enable" } else { "addon_disable" }, &id);
    Ok(Json(v))
}

#[derive(Deserialize)]
pub struct SettingsBody {
    settings: serde_json::Map<String, Value>,
}

pub async fn settings(State(app): State<App>, auth: Auth, Path(id): Path<String>, Json(b): Json<SettingsBody>) -> Res {
    auth.require_admin()?;
    let v = proto::call(&Req::AddonConfigure { id: id.clone(), settings: b.settings }, Duration::from_secs(330))
        .await
        .map_err(|e| bad(e))?;
    auth.audit(&app.db, "addon_settings", &id);
    Ok(Json(v))
}

pub async fn action(State(app): State<App>, auth: Auth, Path((id, action)): Path<(String, String)>) -> Res {
    auth.require_admin()?;
    let v = proto::call(&Req::AddonAction { id: id.clone(), action: action.clone() }, Duration::from_secs(330)).await.map_err(agent_err)?;
    auth.audit(&app.db, "addon_action", &format!("{id} {action}"));
    Ok(Json(v))
}

// ---------- catalogs ----------

pub async fn registries(auth: Auth) -> Res {
    auth.require_admin()?;
    Ok(Json(proto::quick(Req::AddonRegistries).await.map_err(agent_err)?))
}

#[derive(Deserialize)]
pub struct RegistryBody {
    name: String,
    url: String,
    key: String,
}

pub async fn registry_add(State(app): State<App>, auth: Auth, Json(b): Json<RegistryBody>) -> Res {
    auth.require_admin()?;
    let url = b.url.clone();
    let v = proto::call(&Req::AddonRegistryAdd { name: b.name, url: b.url, key: b.key }, Duration::from_secs(90)).await.map_err(bad)?;
    auth.audit(&app.db, "addon_registry_add", &url);
    Ok(Json(v))
}

pub async fn registry_remove(State(app): State<App>, auth: Auth, Path(id): Path<String>) -> Res {
    auth.require_admin()?;
    let v = proto::call(&Req::AddonRegistryRemove { id: id.clone() }, Duration::from_secs(30)).await.map_err(bad)?;
    auth.audit(&app.db, "addon_registry_remove", &id);
    Ok(Json(v))
}
