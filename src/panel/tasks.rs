//! Background tasks for long jobs (system updates, addons, certificates). Stored in
//! SQLite so the interface can show them and the history survives restarts. Every
//! running task can be stopped: the job is dropped, the agent sees the panel hang up
//! and kills what it was running.

use super::*;
use crate::proto::{self, Req};
use crate::util::now;
use axum::extract::{Path, State};
use std::collections::HashMap;
use std::future::Future;
use std::sync::LazyLock;

/// Running jobs, to stop them.
static RUNNING: LazyLock<Mutex<HashMap<i64, tokio::task::AbortHandle>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Starts a task and returns its id at once.
pub fn spawn<F>(db: &Db, kind: &str, title: &str, actor: &str, job: F) -> Result<i64, ApiError>
where
    F: Future<Output = Result<String, String>> + Send + 'static,
{
    let conn = db.get();
    let busy: i64 = conn.query_row("SELECT COUNT(*) FROM tasks WHERE kind = ?1 AND status IN ('queued','running')", [kind], |r| r.get(0))?;
    if busy > 0 {
        return Err(bad("This job is already running"));
    }
    let uid: Option<i64> = conn.query_row("SELECT id FROM users WHERE username = ?1", [actor], |r| r.get(0)).optional()?;
    conn.execute(
        "INSERT INTO tasks (kind, title, status, created_by, created_at, user_id) VALUES (?1, ?2, 'running', ?3, ?4, ?5)",
        params![kind, title, actor, now(), uid],
    )?;
    let id = conn.last_insert_rowid();
    drop(conn);
    let db = db.clone();
    // Held until the job is registered, so a very short job can't finish first.
    let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    let handle = tokio::spawn(async move {
        let (status, log) = match job.await {
            Ok(l) => ("done", l),
            Err(e) => ("failed", e),
        };
        RUNNING.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        let _ = db.get().execute(
            "UPDATE tasks SET status = ?1, log = ?2, finished_at = ?3 WHERE id = ?4 AND status = 'running'",
            params![status, log, now(), id],
        );
    });
    running.insert(id, handle.abort_handle());
    Ok(id)
}

/// The panel's own tasks cannot survive a restart: mark them failed. Addon jobs (units)
/// keep running and stay followed.
pub fn recover(db: &Db) {
    let _ = db.get().execute(
        "UPDATE tasks SET status = 'failed', log = log || 'The panel restarted before this finished.', finished_at = ?1 WHERE status IN ('queued','running') AND unit IS NULL",
        [now()],
    );
}

fn task_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({ "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "title": r.get::<_, String>(2)?,
        "status": r.get::<_, String>(3)?, "log": r.get::<_, String>(4)?, "created_by": r.get::<_, String>(5)?,
        "created_at": r.get::<_, i64>(6)?, "finished_at": r.get::<_, Option<i64>>(7)? }))
}

/// Stops a running task.
pub async fn cancel(State(app): State<App>, auth: Auth, Path(id): Path<i64>) -> Res {
    let (owner, unit, status): (Option<i64>, Option<String>, String) = app
        .db
        .get()
        .query_row("SELECT user_id, unit, status FROM tasks WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?
        .ok_or_else(not_found)?;
    if !auth.is_admin() && owner != Some(auth.user.id) {
        return Err(forbidden());
    }
    if status != "running" && status != "queued" {
        return Err(bad("This task is not running"));
    }
    if let Some(u) = unit {
        // An addon's background job: stopping its unit stops everything it started.
        proto::call(&Req::ServiceAction { unit: u, action: "stop".into() }, std::time::Duration::from_secs(60)).await.map_err(agent_err)?;
    } else {
        let handle = RUNNING.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        let Some(h) = handle else {
            return Err(bad("This task is not running"));
        };
        h.abort();
    }
    app.db.get().execute(
        "UPDATE tasks SET status = 'cancelled', log = log || ?1, finished_at = ?2 WHERE id = ?3",
        params![format!("Stopped by {}.", auth.user.username), now(), id],
    )?;
    auth.audit(&app.db, "task_cancel", &id.to_string());
    Ok(Json(json!({ "ok": true })))
}

/// Running tasks, for the header.
pub async fn running(State(app): State<App>, auth: Auth) -> Res {
    let conn = app.db.get();
    let mine: Option<i64> = if auth.is_admin() { None } else { Some(auth.user.id) };
    let mut st = conn.prepare("SELECT id, title, created_at, created_by FROM tasks WHERE status IN ('queued','running') AND (?1 IS NULL OR user_id = ?1) ORDER BY id")?;
    let rows = st
        .query_map([mine], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "created_at": r.get::<_, i64>(2)?, "created_by": r.get::<_, String>(3)? })))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(Value::Array(rows)))
}

pub async fn list(State(app): State<App>, auth: Auth) -> Res {
    let conn = app.db.get();
    let mine: Option<i64> = if auth.is_admin() { None } else { Some(auth.user.id) };
    let mut st = conn.prepare("SELECT id, kind, title, status, substr(log, -2000), created_by, created_at, finished_at FROM tasks WHERE ?1 IS NULL OR user_id = ?1 ORDER BY id DESC LIMIT 100")?;
    let rows = st.query_map([mine], task_json)?.collect::<Result<Vec<_>, _>>()?;
    Ok(Json(Value::Array(rows)))
}

pub async fn get_one(State(app): State<App>, auth: Auth, Path(id): Path<i64>) -> Res {
    let conn = app.db.get();
    let mine: Option<i64> = if auth.is_admin() { None } else { Some(auth.user.id) };
    let v = conn
        .query_row("SELECT id, kind, title, status, log, created_by, created_at, finished_at FROM tasks WHERE id = ?1 AND (?2 IS NULL OR user_id = ?2)", params![id, mine], task_json)
        .optional()?
        .ok_or_else(not_found)?;
    Ok(Json(v))
}

/// An addon's background job (a systemd unit) as a task of an account: `litepanel task register`.
pub fn register_unit(db: &Db, username: &str, title: &str, unit: &str) -> Result<i64, String> {
    if !crate::util::valid_unit(unit) {
        return Err("Invalid unit name".into());
    }
    let conn = db.get();
    let uid: Option<i64> = conn.query_row("SELECT id FROM users WHERE username = ?1", [username], |r| r.get(0)).optional().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO tasks (kind, title, status, created_by, created_at, user_id, unit) VALUES ('job', ?1, 'running', ?2, ?3, ?4, ?5)",
        params![title.chars().take(200).collect::<String>(), username, now(), uid, unit],
    )
    .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

/// Follows addon jobs: when a unit is no longer running, its task ends with the unit's log.
pub fn watch_units(db: Db) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            let jobs: Vec<(i64, String)> = {
                let conn = db.get();
                let Ok(mut st) = conn.prepare("SELECT id, unit FROM tasks WHERE unit IS NOT NULL AND status = 'running'") else { continue };
                st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|it| it.filter_map(Result::ok).collect()).unwrap_or_default()
            };
            for (id, unit) in jobs {
                let state = tokio::process::Command::new("systemctl").args(["is-active", &unit]).output().await;
                let active = state.map(|o| matches!(String::from_utf8_lossy(&o.stdout).trim(), "active" | "activating" | "reloading")).unwrap_or(true);
                if active {
                    continue;
                }
                let failed = tokio::process::Command::new("systemctl").args(["is-failed", &unit]).output().await.map(|o| o.status.success()).unwrap_or(false);
                let log = proto::call(&Req::ServiceLogs { unit: unit.clone(), lines: 60 }, std::time::Duration::from_secs(20))
                    .await
                    .ok()
                    .and_then(|v| v.as_str().map(|s| s.lines().filter(|l| !l.contains("systemd[1]")).map(|l| l.splitn(4, ' ').nth(3).unwrap_or(l)).collect::<Vec<_>>().join("\n")))
                    .unwrap_or_default();
                let _ = db.get().execute(
                    "UPDATE tasks SET status = ?1, log = ?2, finished_at = ?3 WHERE id = ?4 AND status = 'running'",
                    params![if failed { "failed" } else { "done" }, log, now(), id],
                );
            }
        }
    });
}
