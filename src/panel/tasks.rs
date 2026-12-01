//! Background tasks for long jobs (system updates, addons, certificates). Stored in
//! SQLite so the interface can show them and the history survives restarts. Every
//! running task can be stopped: the job is dropped, the agent sees the panel hang up
//! and kills what it was running.

use super::*;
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
    conn.execute(
        "INSERT INTO tasks (kind, title, status, created_by, created_at) VALUES (?1, ?2, 'running', ?3, ?4)",
        params![kind, title, actor, now()],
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

/// Tasks cannot survive a panel restart; mark leftovers as failed.
pub fn recover(db: &Db) {
    let _ = db.get().execute(
        "UPDATE tasks SET status = 'failed', log = log || 'The panel restarted before this finished.', finished_at = ?1 WHERE status IN ('queued','running')",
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
    auth.require_admin()?;
    let handle = RUNNING.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    let Some(h) = handle else {
        return Err(bad("This task is not running"));
    };
    h.abort();
    app.db.get().execute(
        "UPDATE tasks SET status = 'cancelled', log = log || ?1, finished_at = ?2 WHERE id = ?3",
        params![format!("Stopped by {}.", auth.user.username), now(), id],
    )?;
    auth.audit(&app.db, "task_cancel", &id.to_string());
    Ok(Json(json!({ "ok": true })))
}

/// Running tasks, for the header.
pub async fn running(State(app): State<App>, auth: Auth) -> Res {
    if !auth.is_admin() {
        return Ok(Json(json!([])));
    }
    let conn = app.db.get();
    let mut st = conn.prepare("SELECT id, title, created_at FROM tasks WHERE status IN ('queued','running') ORDER BY id")?;
    let rows = st
        .query_map([], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "created_at": r.get::<_, i64>(2)? })))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(Value::Array(rows)))
}

pub async fn list(State(app): State<App>, auth: Auth) -> Res {
    auth.require_admin()?;
    let conn = app.db.get();
    let mut st = conn.prepare("SELECT id, kind, title, status, substr(log, -2000), created_by, created_at, finished_at FROM tasks ORDER BY id DESC LIMIT 100")?;
    let rows = st.query_map([], task_json)?.collect::<Result<Vec<_>, _>>()?;
    Ok(Json(Value::Array(rows)))
}

pub async fn get_one(State(app): State<App>, auth: Auth, Path(id): Path<i64>) -> Res {
    auth.require_admin()?;
    let conn = app.db.get();
    let v = conn
        .query_row("SELECT id, kind, title, status, log, created_by, created_at, finished_at FROM tasks WHERE id = ?1", [id], task_json)
        .optional()?
        .ok_or_else(not_found)?;
    Ok(Json(v))
}
