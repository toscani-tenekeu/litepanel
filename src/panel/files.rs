//! File manager and addon pages for hosting accounts. The work happens in
//! the agent, as the account's own Linux user.

use super::*;
use crate::proto::{self, Req};
use axum::body::{Body, Bytes};
use axum::extract::{Path, Query, State};
use futures_util::StreamExt;
use serde::Deserialize;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const MAX_UPLOAD: u64 = 2 * 1024 * 1024 * 1024;

/// The Linux account behind the signed-in hosting account.
pub(crate) fn owner(auth: &Auth) -> Result<String, ApiError> {
    if auth.user.role != "user" || !auth.user.system_user {
        return Err(ApiError(StatusCode::FORBIDDEN, "Files are managed from a hosting account. Use \"Log in as\" to open one.".into()));
    }
    if auth.user.status != "active" {
        return Err(ApiError(StatusCode::FORBIDDEN, "This account is suspended".into()));
    }
    Ok(auth.user.username.clone())
}

/// The account, for the file manager: also needs the "files" feature.
fn file_owner(auth: &Auth) -> Result<String, ApiError> {
    let u = owner(auth)?;
    if auth.off.iter().any(|f| f == "files") {
        return Err(ApiError(StatusCode::FORBIDDEN, "Your package does not include the file manager".into()));
    }
    Ok(u)
}

pub fn tmp_dir() -> String {
    let db = std::env::var("LP_DB").unwrap_or_else(|_| db::DB_PATH.to_string());
    let base = std::path::Path::new(&db).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| ".".into());
    format!("{base}/tmp")
}

async fn op(user: &str, req: Value) -> Res {
    Ok(Json(proto::call(&Req::FsOp { user: user.to_string(), req }, Duration::from_secs(130)).await.map_err(bad)?))
}

async fn op_long(user: &str, req: Value) -> Res {
    Ok(Json(proto::call(&Req::FsOp { user: user.to_string(), req }, Duration::from_secs(930)).await.map_err(bad)?))
}

#[derive(Deserialize)]
pub struct CopyBody {
    paths: Vec<String>,
    dest: String,
}

/// Copies or moves files and folders into another folder of the account.
pub async fn copy(State(app): State<App>, auth: Auth, Json(b): Json<CopyBody>) -> Res {
    transfer(app, auth, b, "copy").await
}
pub async fn move_to(State(app): State<App>, auth: Auth, Json(b): Json<CopyBody>) -> Res {
    transfer(app, auth, b, "move").await
}
async fn transfer(app: App, auth: Auth, b: CopyBody, kind: &str) -> Res {
    let u = file_owner(&auth)?;
    if b.paths.is_empty() || b.paths.len() > 500 {
        return Err(bad("Select between 1 and 500 items"));
    }
    let r = op_long(&u, json!({ "op": kind, "paths": b.paths, "dest": b.dest })).await?;
    auth.audit(&app.db, if kind == "copy" { "file_copy" } else { "file_move" }, &format!("{} -> {}", b.paths.join(", "), b.dest));
    Ok(r)
}

#[derive(Deserialize)]
pub struct CompressBody {
    dir: String,
    names: Vec<String>,
    name: String,
}

pub async fn compress(State(app): State<App>, auth: Auth, Json(b): Json<CompressBody>) -> Res {
    let u = file_owner(&auth)?;
    if b.names.is_empty() || b.names.len() > 500 {
        return Err(bad("Select between 1 and 500 items"));
    }
    let r = op_long(&u, json!({ "op": "compress", "dir": b.dir, "names": b.names, "name": b.name })).await?;
    auth.audit(&app.db, "file_compress", &format!("{}/{}", b.dir, b.name));
    Ok(r)
}

pub async fn extract(State(app): State<App>, auth: Auth, Json(b): Json<PathBody>) -> Res {
    let u = file_owner(&auth)?;
    let r = op_long(&u, json!({ "op": "extract", "path": b.path })).await?;
    auth.audit(&app.db, "file_extract", &b.path);
    Ok(r)
}

#[derive(Deserialize)]
pub struct PathBody {
    path: String,
}

#[derive(Deserialize)]
pub struct SearchQ {
    #[serde(default)]
    path: String,
    q: String,
}

pub async fn search(auth: Auth, Query(q): Query<SearchQ>) -> Res {
    let u = file_owner(&auth)?;
    op_long(&u, json!({ "op": "search", "path": q.path, "q": q.q })).await
}

#[derive(Deserialize)]
pub struct PathQ {
    #[serde(default)]
    path: String,
}

pub async fn list(auth: Auth, Query(q): Query<PathQ>) -> Res {
    let u = file_owner(&auth)?;
    op(&u, json!({ "op": "list", "path": q.path })).await
}

pub async fn read(auth: Auth, Query(q): Query<PathQ>) -> Res {
    let u = file_owner(&auth)?;
    op(&u, json!({ "op": "read", "path": q.path })).await
}

#[derive(Deserialize)]
pub struct WriteBody {
    path: String,
    content: String,
}

pub async fn write(State(app): State<App>, auth: Auth, Json(b): Json<WriteBody>) -> Res {
    let u = file_owner(&auth)?;
    let r = op(&u, json!({ "op": "write", "path": b.path, "content": b.content })).await?;
    auth.audit(&app.db, "file_edit", &b.path);
    Ok(r)
}

#[derive(Deserialize)]
pub struct NewBody {
    path: String,
    #[serde(default)]
    folder: bool,
}

pub async fn create(State(app): State<App>, auth: Auth, Json(b): Json<NewBody>) -> Res {
    let u = file_owner(&auth)?;
    let r = op(&u, json!({ "op": if b.folder { "mkdir" } else { "touch" }, "path": b.path })).await?;
    auth.audit(&app.db, if b.folder { "folder_create" } else { "file_create" }, &b.path);
    Ok(r)
}

#[derive(Deserialize)]
pub struct RenameBody {
    from: String,
    to: String,
}

pub async fn rename(State(app): State<App>, auth: Auth, Json(b): Json<RenameBody>) -> Res {
    let u = file_owner(&auth)?;
    let r = op(&u, json!({ "op": "rename", "from": b.from, "to": b.to })).await?;
    auth.audit(&app.db, "file_rename", &format!("{} -> {}", b.from, b.to));
    Ok(r)
}

#[derive(Deserialize)]
pub struct DeleteBody {
    paths: Vec<String>,
}

pub async fn delete(State(app): State<App>, auth: Auth, Json(b): Json<DeleteBody>) -> Res {
    let u = file_owner(&auth)?;
    if b.paths.is_empty() || b.paths.len() > 500 {
        return Err(bad("Select between 1 and 500 items"));
    }
    let r = op(&u, json!({ "op": "delete", "paths": b.paths })).await?;
    auth.audit(&app.db, "file_delete", &b.paths.join(", "));
    Ok(r)
}

#[derive(Deserialize)]
pub struct ChmodBody {
    path: String,
    mode: String,
}

pub async fn chmod(auth: Auth, Json(b): Json<ChmodBody>) -> Res {
    let u = file_owner(&auth)?;
    op(&u, json!({ "op": "chmod", "path": b.path, "mode": b.mode })).await
}

#[derive(Deserialize)]
pub struct UploadQ {
    #[serde(default)]
    dir: String,
    name: String,
    #[serde(default)]
    overwrite: bool,
}

/// Streams the request body to the panel's temp folder, then the agent moves
/// it into the account's folder as the account's user.
pub async fn upload(State(app): State<App>, auth: Auth, Query(q): Query<UploadQ>, body: Body) -> Res {
    let u = file_owner(&auth)?;
    let tmp = format!("up-{}", crate::util::hex(&crate::util::random_bytes::<12>()));
    let path = format!("{}/{tmp}", tmp_dir());
    let mut file = tokio::fs::File::create(&path).await.map_err(|e| bad(format!("Could not start the upload: {e}")))?;
    let mut stream = body.into_data_stream();
    let mut total: u64 = 0;
    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(c) => c,
            Err(_) => {
                let _ = tokio::fs::remove_file(&path).await;
                return Err(bad("The upload was interrupted"));
            }
        };
        total += chunk.len() as u64;
        if total > MAX_UPLOAD {
            let _ = tokio::fs::remove_file(&path).await;
            return Err(bad("Files can be 2 GB at most"));
        }
        if let Err(e) = file.write_all(&chunk).await {
            let _ = tokio::fs::remove_file(&path).await;
            return Err(bad(format!("Could not save the upload: {e}")));
        }
    }
    file.flush().await.ok();
    drop(file);
    let res = proto::call(&Req::FsUpload { user: u, tmp, dir: q.dir.clone(), name: q.name.clone(), overwrite: q.overwrite }, Duration::from_secs(900)).await;
    let _ = tokio::fs::remove_file(&path).await;
    res.map_err(bad)?;
    auth.audit(&app.db, "file_upload", &format!("{}/{}", q.dir.trim_end_matches('/'), q.name));
    ok()
}

pub async fn download(auth: Auth, Query(q): Query<PathQ>) -> Result<Response, ApiError> {
    let u = file_owner(&auth)?;
    let v = proto::call(&Req::FsDownload { user: u, path: q.path.clone() }, Duration::from_secs(1900)).await.map_err(bad)?;
    let name = v["file"].as_str().unwrap_or("");
    if name.is_empty() || name.contains('/') {
        return Err(bad("Download failed"));
    }
    let path = format!("{}/{name}", tmp_dir());
    let file = tokio::fs::File::open(&path).await.map_err(|_| bad("Download failed"))?;
    // The open file stays readable after the name is removed.
    let _ = tokio::fs::remove_file(&path).await;
    let stream = futures_util::stream::unfold(file, |mut f| async move {
        let mut buf = vec![0u8; 64 * 1024];
        match f.read(&mut buf).await {
            Ok(0) => None,
            Ok(n) => {
                buf.truncate(n);
                Some((Ok::<Bytes, std::io::Error>(Bytes::from(buf)), f))
            }
            Err(e) => Some((Err(e), f)),
        }
    });
    let base = q.path.rsplit('/').next().unwrap_or("download");
    let safe: String = base.chars().map(|c| if c.is_ascii_alphanumeric() || ".-_ ".contains(c) { c } else { '_' }).collect();
    let mut res = Response::new(Body::from_stream(stream));
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{}\"", if safe.is_empty() { "download".into() } else { safe })) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    if let Some(size) = v["size"].as_u64() {
        h.insert(header::CONTENT_LENGTH, HeaderValue::from(size));
    }
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    Ok(res)
}

// ---------- addon pages ----------

fn user_domains(app: &App, user_id: i64) -> Result<Vec<String>, ApiError> {
    let conn = app.db.get();
    let mut st = conn.prepare("SELECT name FROM domains WHERE user_id = ?1 ORDER BY name")?;
    let rows = st.query_map([user_id], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
    Ok(rows)
}

/// Who acts on an addon page: the hosting account's user, or "" for the admin.
/// Resellers have no addon pages. The agent checks the page's scope matches.
fn page_actor(app: &App, auth: &Auth, addon: &str) -> Result<(String, Vec<String>), ApiError> {
    if auth.is_admin() {
        return Ok((String::new(), Vec::new()));
    }
    let u = owner(auth)?;
    if crate::panel::accounts::features_off(&app.db.get(), auth.user.id).iter().any(|f| f == addon) {
        return Err(bad("Your package does not include this"));
    }
    Ok((u, user_domains(app, auth.user.id)?))
}

/// Pages enabled addons offer: account pages to hosting accounts, admin pages to admins.
pub async fn pages(State(app): State<App>, auth: Auth) -> Res {
    let want = if auth.is_admin() {
        "admin"
    } else if owner(&auth).is_ok() {
        "user"
    } else {
        return Ok(Json(json!([])));
    };
    let v = proto::quick(Req::AddonResources).await.map_err(agent_err)?;
    // Forms with a domain field get this account's domains as choices.
    let domains = if want == "user" { user_domains(&app, auth.user.id)? } else { Vec::new() };
    let off = if want == "user" { crate::panel::accounts::features_off(&app.db.get(), auth.user.id) } else { Vec::new() };
    let list: Vec<Value> = v
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p["scope"].as_str().unwrap_or("user") == want)
        .filter(|p| !off.iter().any(|f| Some(f.as_str()) == p["addon"].as_str()))
        .map(|mut p| {
            p["domains"] = json!(domains);
            p
        })
        .collect();
    Ok(Json(Value::Array(list)))
}

/// What a package can turn off: the web terminal and every addon that gives accounts pages.
pub async fn package_features(auth: Auth) -> Res {
    auth.require_manager()?;
    let v = proto::quick(Req::AddonResources).await.map_err(agent_err)?;
    let mut out = vec![json!({ "id": "files", "name": "File manager" }), json!({ "id": "terminal", "name": "Web terminal" })];
    for p in v.as_array().cloned().unwrap_or_default() {
        if p["scope"].as_str().unwrap_or("user") != "user" {
            continue;
        }
        let id = p["addon"].as_str().unwrap_or("").to_string();
        if !id.is_empty() && !out.iter().any(|o| o["id"] == json!(id)) {
            out.push(json!({ "id": id, "name": p["addon_name"], "category": p["category"], "translations": p["translations"] }));
        }
    }
    Ok(Json(Value::Array(out)))
}

pub async fn page_list(State(app): State<App>, auth: Auth, Path((addon, res)): Path<(String, String)>) -> Res {
    let (u, domains) = page_actor(&app, &auth, &addon)?;
    Ok(Json(proto::call(&Req::AddonResList { addon, res, user: u, domains }, Duration::from_secs(130)).await.map_err(bad)?))
}

#[derive(Deserialize)]
pub struct InputsBody {
    #[serde(default)]
    inputs: serde_json::Map<String, Value>,
}

pub async fn page_create(State(app): State<App>, auth: Auth, Path((addon, res)): Path<(String, String)>, Json(b): Json<InputsBody>) -> Res {
    let (u, domains) = page_actor(&app, &auth, &addon)?;
    let v = proto::call(&Req::AddonResCreate { addon: addon.clone(), res: res.clone(), user: u, inputs: b.inputs, domains }, Duration::from_secs(130)).await.map_err(bad)?;
    auth.audit(&app.db, "addon_item_create", &format!("{addon}/{res}"));
    Ok(Json(v))
}

pub async fn page_delete(State(app): State<App>, auth: Auth, Path((addon, res, id)): Path<(String, String, String)>) -> Res {
    let (u, domains) = page_actor(&app, &auth, &addon)?;
    let v = proto::call(&Req::AddonResDelete { addon: addon.clone(), res: res.clone(), user: u, id: id.clone(), domains }, Duration::from_secs(130)).await.map_err(bad)?;
    auth.audit(&app.db, "addon_item_delete", &format!("{addon}/{res} {id}"));
    Ok(Json(v))
}

pub async fn page_action(State(app): State<App>, auth: Auth, Path((addon, res, id, action)): Path<(String, String, String, String)>, Json(b): Json<InputsBody>) -> Res {
    let (u, domains) = page_actor(&app, &auth, &addon)?;
    let v = proto::call(&Req::AddonResAction { addon: addon.clone(), res: res.clone(), user: u, id: id.clone(), action: action.clone(), inputs: b.inputs, domains }, Duration::from_secs(130))
        .await
        .map_err(bad)?;
    auth.audit(&app.db, "addon_item_action", &format!("{addon}/{res} {id} {action}"));
    Ok(Json(v))
}
