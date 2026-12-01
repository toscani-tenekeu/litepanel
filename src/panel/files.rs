//! File manager and addon pages for hosting accounts. The work happens in
//! the agent, as the account's own Linux user.

use super::*;
use crate::proto::{self, Req};
use axum::body::{Body, Bytes};
use axum::extract::{Path, Query, State};
use futures_util::StreamExt;
use serde::Deserialize;
use std::collections::BTreeMap;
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
    let tool = if b.name.ends_with(".7z") { Some("7z") } else { archive_tool(&b.name) };
    need_tool(&auth, tool).await?;
    let r = op_long(&u, json!({ "op": "compress", "dir": b.dir, "names": b.names, "name": b.name })).await?;
    auth.audit(&app.db, "file_compress", &format!("{}/{}", b.dir, b.name));
    Ok(r)
}

#[derive(Deserialize)]
pub struct ExtractBody {
    path: String,
    /// Only these entries (from the archive browser); empty = everything.
    #[serde(default)]
    entries: Vec<String>,
}

pub async fn extract(State(app): State<App>, auth: Auth, Json(b): Json<ExtractBody>) -> Res {
    let u = file_owner(&auth)?;
    need_tool(&auth, archive_tool(&b.path)).await?;
    let r = op_long(&u, json!({ "op": "extract", "path": b.path, "entries": b.entries })).await?;
    auth.audit(&app.db, "file_extract", &b.path);
    Ok(r)
}

/// What is inside an archive.
pub async fn archive_list(auth: Auth, Query(q): Query<PathQ>) -> Res {
    let u = file_owner(&auth)?;
    need_tool(&auth, archive_tool(&q.path)).await?;
    op(&u, json!({ "op": "archive_list", "path": q.path })).await
}

// ---------- file tools from addons ----------

/// File manager tools this account has: from enabled addons its features allow.
pub async fn tools_for(auth: &Auth) -> Vec<String> {
    let Ok(v) = proto::quick(Req::AddonTools).await else { return Vec::new() };
    let mut out: Vec<String> = v
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .filter(|t| !auth.off.iter().any(|f| Some(f.as_str()) == t["addon"].as_str()))
        .filter_map(|t| t["tool"].as_str().map(str::to_string))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// A panel feature whose addon must be installed ("firewall", "terminal"...).
pub async fn need_panel(auth: &Auth, feature: &str) -> Result<(), ApiError> {
    let want = format!("panel:{feature}");
    if tools_for(auth).await.iter().any(|t| *t == want) {
        Ok(())
    } else {
        Err(ApiError(StatusCode::FORBIDDEN, format!("This needs the {} addon (Addons → Catalog)", match feature {
            "updates" => "System updates",
            "services" => "Services",
            "firewall" => "Firewall",
            _ => "Web terminal",
        })))
    }
}

/// The tool an archive needs, by its name.
fn archive_tool(name: &str) -> Option<&'static str> {
    let n = name.to_lowercase();
    let ends = |e: &[&str]| e.iter().any(|x| n.ends_with(x));
    if ends(&[".zip"]) {
        Some("zip")
    } else if ends(&[".tar", ".tar.gz", ".tgz", ".tar.bz2", ".tbz2", ".tar.xz", ".txz", ".gz"]) {
        Some("tar")
    } else if ends(&[".7z"]) {
        Some("7z")
    } else if ends(&[".rar"]) {
        Some("rar")
    } else if ends(&[".iso", ".img"]) {
        Some("disk")
    } else {
        None
    }
}

async fn need_tool(auth: &Auth, tool: Option<&str>) -> Result<(), ApiError> {
    let Some(t) = tool else { return Err(bad("This is not an archive")) };
    if tools_for(auth).await.iter().any(|x| x == t) {
        Ok(())
    } else {
        Err(ApiError(StatusCode::FORBIDDEN, format!("This needs an addon your account does not have ({t})")))
    }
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

/// Media types the preview may show, by extension; anything else is plain bytes.
fn media_type(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "svg" => "image/svg+xml",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        "m4a" | "aac" => "audio/mp4",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

/// A file shown in the browser (image, video, audio, PDF), for the media preview.
/// A copy made as the account is kept a few minutes, so a video can seek (Range)
/// without copying it again. Served sandboxed: an uploaded HTML or SVG file can
/// never run inside the panel.
pub async fn raw(auth: Auth, headers: HeaderMap, Query(q): Query<PathQ>) -> Result<Response, ApiError> {
    let u = file_owner(&auth)?;
    if !tools_for(&auth).await.iter().any(|t| t == "media") {
        return Err(ApiError(StatusCode::FORBIDDEN, "Previews need the Media preview addon".into()));
    }
    let dir = format!("{}/raw", tmp_dir());
    let _ = tokio::fs::create_dir_all(&dir).await;
    // Old copies go away after 5 minutes.
    if let Ok(mut rd) = tokio::fs::read_dir(&dir).await {
        while let Ok(Some(e)) = rd.next_entry().await {
            if let Ok(m) = e.metadata().await {
                if m.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 300) {
                    let _ = tokio::fs::remove_file(e.path()).await;
                }
            }
        }
    }
    let key = crate::util::sha256_hex(format!("{u}\0{}", q.path).as_bytes());
    let cached = format!("{dir}/{key}");
    if tokio::fs::metadata(&cached).await.is_err() {
        let v = proto::call(&Req::FsDownload { user: u, path: q.path.clone() }, Duration::from_secs(600)).await.map_err(bad)?;
        let name = v["file"].as_str().unwrap_or("");
        if name.is_empty() || name.contains('/') {
            return Err(bad("Preview failed"));
        }
        tokio::fs::rename(format!("{}/{name}", tmp_dir()), &cached).await.map_err(|_| bad("Preview failed"))?;
    }
    let mut file = tokio::fs::File::open(&cached).await.map_err(|_| bad("Preview failed"))?;
    let total = file.metadata().await.map(|m| m.len()).unwrap_or(0);
    // "bytes=start-end" (one range); anything else gets the whole file.
    let range = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("bytes="))
        .and_then(|r| {
            let (a, b) = r.split_once('-')?;
            let start: u64 = if a.is_empty() { total.saturating_sub(b.parse().ok()?) } else { a.parse().ok()? };
            let end: u64 = if a.is_empty() || b.is_empty() { total.saturating_sub(1) } else { b.parse::<u64>().ok()?.min(total.saturating_sub(1)) };
            (start <= end && start < total).then_some((start, end))
        });
    let (start, end) = range.unwrap_or((0, total.saturating_sub(1)));
    let len = if total == 0 { 0 } else { end - start + 1 };
    if start > 0 {
        use tokio::io::AsyncSeekExt;
        file.seek(std::io::SeekFrom::Start(start)).await.map_err(|_| bad("Preview failed"))?;
    }
    let stream = futures_util::stream::unfold((file, len), |(mut f, left)| async move {
        if left == 0 {
            return None;
        }
        let mut buf = vec![0u8; (64 * 1024).min(left as usize)];
        match f.read(&mut buf).await {
            Ok(0) => None,
            Ok(n) => {
                buf.truncate(n);
                Some((Ok::<Bytes, std::io::Error>(Bytes::from(buf)), (f, left - n as u64)))
            }
            Err(e) => Some((Err(e), (f, 0))),
        }
    });
    let mut res = Response::new(Body::from_stream(stream));
    if range.is_some() {
        *res.status_mut() = StatusCode::PARTIAL_CONTENT;
    }
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(media_type(&q.path)));
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(len));
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    if range.is_some() {
        if let Ok(v) = HeaderValue::from_str(&format!("bytes {start}-{end}/{total}")) {
            h.insert(header::CONTENT_RANGE, v);
        }
    }
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("sandbox; default-src 'none'; img-src 'self' data:; media-src 'self'; style-src 'unsafe-inline'"));
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=60"));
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
/// Who runs an addon page script: the account, its domains and its package's addon limits.
fn page_actor(app: &App, auth: &Auth, addon: &str) -> Result<(String, Vec<String>, BTreeMap<String, i64>), ApiError> {
    if auth.is_admin() {
        return Ok((String::new(), Vec::new(), BTreeMap::new()));
    }
    let u = owner(auth)?;
    if crate::panel::accounts::features_off(&app.db.get(), auth.user.id).iter().any(|f| f == addon) {
        return Err(bad("Your package does not include this"));
    }
    let limits = match auth.user.package_id {
        Some(p) => crate::panel::accounts::load_package(&app.db.get(), p)?.map(|p| p.addon_limits).unwrap_or_default(),
        None => BTreeMap::new(),
    };
    Ok((u, user_domains(app, auth.user.id)?, limits))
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

/// Limits that enabled addons let packages set ([[limits]] in addon.toml).
pub async fn package_limits(auth: Auth) -> Res {
    auth.require_manager()?;
    let list = proto::quick(Req::AddonList).await.map_err(agent_err)?;
    let mut out = Vec::new();
    for a in list.as_array().cloned().unwrap_or_default() {
        if a["enabled"] != json!(true) {
            continue;
        }
        for l in a["limits"].as_array().cloned().unwrap_or_default() {
            out.push(json!({ "id": l["id"], "label": l["label"], "help": l["help"], "addon": a["id"], "translations": a["translations"] }));
        }
    }
    Ok(Json(Value::Array(out)))
}

/// What a package can turn off: the web terminal and every addon that gives accounts pages.
pub async fn package_features(auth: Auth) -> Res {
    auth.require_manager()?;
    let v = proto::quick(Req::AddonResources).await.map_err(agent_err)?;
    let mut out = vec![json!({ "id": "files", "name": "File manager" })];
    for p in v.as_array().cloned().unwrap_or_default() {
        if p["scope"].as_str().unwrap_or("user") != "user" {
            continue;
        }
        let id = p["addon"].as_str().unwrap_or("").to_string();
        if !id.is_empty() && !out.iter().any(|o| o["id"] == json!(id)) {
            out.push(json!({ "id": id, "name": p["addon_name"], "category": p["category"], "translations": p["translations"] }));
        }
    }
    // File manager tools (archives, previews, editor) are features too.
    let names = proto::quick(Req::AddonList).await.unwrap_or(Value::Null);
    for t in proto::quick(Req::AddonTools).await.unwrap_or(Value::Null).as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let id = t["addon"].as_str().unwrap_or("").to_string();
        if id.is_empty() || out.iter().any(|o| o["id"] == json!(id)) {
            continue;
        }
        let a = names.as_array().and_then(|l| l.iter().find(|a| a["id"] == json!(id))).cloned().unwrap_or(Value::Null);
        out.push(json!({ "id": id, "name": a["name"].as_str().unwrap_or(&id), "category": "Files", "translations": a["translations"] }));
    }
    Ok(Json(Value::Array(out)))
}

pub async fn page_list(State(app): State<App>, auth: Auth, Path((addon, res)): Path<(String, String)>) -> Res {
    let (u, domains, limits) = page_actor(&app, &auth, &addon)?;
    Ok(Json(proto::call(&Req::AddonResList { addon, res, user: u, domains, limits }, Duration::from_secs(130)).await.map_err(bad)?))
}

#[derive(Deserialize)]
pub struct InputsBody {
    #[serde(default)]
    inputs: serde_json::Map<String, Value>,
}

pub async fn page_create(State(app): State<App>, auth: Auth, Path((addon, res)): Path<(String, String)>, Json(b): Json<InputsBody>) -> Res {
    let (u, domains, limits) = page_actor(&app, &auth, &addon)?;
    let v = proto::call(&Req::AddonResCreate { addon: addon.clone(), res: res.clone(), user: u, inputs: b.inputs, domains, limits }, Duration::from_secs(130)).await.map_err(bad)?;
    auth.audit(&app.db, "addon_item_create", &format!("{addon}/{res}"));
    Ok(Json(v))
}

pub async fn page_delete(State(app): State<App>, auth: Auth, Path((addon, res, id)): Path<(String, String, String)>) -> Res {
    let (u, domains, limits) = page_actor(&app, &auth, &addon)?;
    let v = proto::call(&Req::AddonResDelete { addon: addon.clone(), res: res.clone(), user: u, id: id.clone(), domains, limits }, Duration::from_secs(130)).await.map_err(bad)?;
    auth.audit(&app.db, "addon_item_delete", &format!("{addon}/{res} {id}"));
    Ok(Json(v))
}

pub async fn page_action(State(app): State<App>, auth: Auth, Path((addon, res, id, action)): Path<(String, String, String, String)>, Json(b): Json<InputsBody>) -> Res {
    let (u, domains, limits) = page_actor(&app, &auth, &addon)?;
    let v = proto::call(&Req::AddonResAction { addon: addon.clone(), res: res.clone(), user: u, id: id.clone(), action: action.clone(), inputs: b.inputs, domains, limits }, Duration::from_secs(130))
        .await
        .map_err(bad)?;
    auth.audit(&app.db, "addon_item_action", &format!("{addon}/{res} {id} {action}"));
    Ok(Json(v))
}
