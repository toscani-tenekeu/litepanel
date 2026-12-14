//! File manager.
//!
//! `litepanel _fs` is a tiny helper the agent starts as the account's own
//! Linux user (uid, gid and groups set with setpriv), so every file
//! operation is checked by the kernel with that user's rights. It reads one
//! JSON request on stdin and writes one JSON reply on stdout (or the raw
//! file for "cat").

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};

pub const MAX_EDIT: u64 = 2 * 1024 * 1024;
pub const MAX_DOWNLOAD: u64 = 2 * 1024 * 1024 * 1024;

/// Joins a path relative to the home folder, refusing ".." and absolute parts.
pub fn inside(home: &Path, rel: &str) -> Result<PathBuf, String> {
    let rel = rel.trim().trim_start_matches('/');
    let mut out = home.to_path_buf();
    for c in Path::new(rel).components() {
        match c {
            Component::Normal(p) => {
                let s = p.to_string_lossy();
                if s.contains('\0') || s.len() > 255 {
                    return Err("Invalid name".into());
                }
                out.push(p)
            }
            Component::CurDir => {}
            _ => return Err("Invalid path".into()),
        }
    }
    Ok(out)
}

fn valid_name(n: &str) -> bool {
    !n.is_empty() && n != "." && n != ".." && n.len() <= 255 && !n.contains('/') && !n.contains('\0')
}

fn entry(p: &Path, name: String) -> Value {
    let lmd = std::fs::symlink_metadata(p).ok();
    let link = lmd.as_ref().map(|m| m.file_type().is_symlink()).unwrap_or(false);
    let md = std::fs::metadata(p).ok().or(lmd);
    match md {
        Some(m) => json!({
            "name": name, "dir": m.is_dir(), "link": link, "size": if m.is_dir() { 0 } else { m.len() },
            "mtime": m.mtime(), "mode": format!("{:o}", m.permissions().mode() & 0o7777),
        }),
        None => json!({ "name": name, "dir": false, "link": link, "size": 0, "mtime": 0, "mode": "", "broken": true }),
    }
}

/// Archives "extract" knows, by file ending, and the tool for each.
const ARCHIVES: &[(&str, &str)] = &[
    (".tar.gz", "tar"), (".tgz", "tar"), (".tar.bz2", "tar"), (".tbz2", "tar"), (".tar.xz", "tar"), (".txz", "tar"),
    (".tar", "tar"), (".zip", "unzip"), (".gz", "gunzip"),
    (".7z", "7z"), (".rar", "7z"), (".iso", "7z"), (".img", "7z"),
];

/// The 7-Zip program: "7z" (p7zip) or "7zz" (7-Zip from 7-zip.org).
fn sevenz() -> &'static str {
    if Path::new("/usr/bin/7z").exists() { "7z" } else { "7zz" }
}

/// Entry names to extract: plain relative paths only.
fn entries(req: &Value) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for v in req["entries"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let n = v.as_str().unwrap_or("");
        if n.is_empty() || n.starts_with('/') || n.starts_with('-') || n.split('/').any(|p| p == "..") || n.contains('\0') || n.len() > 4096 {
            return Err("Invalid entry name".into());
        }
        out.push(n.to_string());
    }
    if out.len() > 10_000 {
        return Err("Too many entries".into());
    }
    Ok(out)
}

/// What is inside an archive: up to 5000 entries with their size.
fn list_archive(archive: &Path, kind: &str) -> Result<Value, String> {
    let (prog, args): (&str, Vec<&str>) = match kind {
        "unzip" => ("unzip", vec!["-Z", "-l"]),
        "tar" => ("tar", vec!["-tvf"]),
        "7z" => (sevenz(), vec!["l", "-slt", "-ba"]),
        _ => return Err("This archive cannot be listed".into()),
    };
    let o = std::process::Command::new(prog)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LC_ALL", "C")
        .args(&args)
        .arg(archive)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|x| if x.kind() == std::io::ErrorKind::NotFound { format!("{prog} is not installed on this server") } else { x.to_string() })?;
    if !o.status.success() {
        return Err(tool_error(&String::from_utf8_lossy(&o.stderr)));
    }
    let text = String::from_utf8_lossy(&o.stdout);
    let mut items = Vec::new();
    match kind {
        "unzip" => {
            // -rw-r--r--  3.0 unx     1234 tx defN 24-Jan-01 12:00 path/name
            for l in text.lines() {
                let f: Vec<&str> = l.split_whitespace().collect();
                if f.len() >= 10 && (f[0].starts_with('-') || f[0].starts_with('d')) {
                    let name = f[9..].join(" ");
                    items.push(json!({ "name": name.trim_end_matches('/'), "dir": name.ends_with('/'), "size": f[3].parse::<u64>().unwrap_or(0) }));
                }
            }
        }
        "tar" => {
            // drwxr-xr-x user/group 0 2024-01-01 12:00 path/
            for l in text.lines() {
                let f: Vec<&str> = l.split_whitespace().collect();
                if f.len() >= 6 {
                    let name = f[5..].join(" ");
                    let name = name.split(" -> ").next().unwrap_or("").to_string();
                    items.push(json!({ "name": name.trim_end_matches('/'), "dir": f[0].starts_with('d'), "size": f[2].parse::<u64>().unwrap_or(0) }));
                }
            }
        }
        _ => {
            // Blocks of "Path = ...", "Size = ...", "Folder = +"/"Attributes = D..."
            let (mut name, mut size, mut dir) = (String::new(), 0u64, false);
            for l in text.lines().chain(std::iter::once("")) {
                if l.is_empty() {
                    if !name.is_empty() {
                        items.push(json!({ "name": name, "dir": dir, "size": size }));
                    }
                    name.clear();
                    size = 0;
                    dir = false;
                } else if let Some(v) = l.strip_prefix("Path = ") {
                    name = v.to_string();
                } else if let Some(v) = l.strip_prefix("Size = ") {
                    size = v.parse().unwrap_or(0);
                } else if l == "Folder = +" || l.starts_with("Attributes = D") {
                    dir = true;
                }
            }
        }
    }
    let more = items.len() > 5000;
    items.truncate(5000);
    Ok(json!({ "items": items, "more": more }))
}

/// "name copy", "name copy 2"... (before the extension for files) that doesn't exist yet in dir.
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 && !dir.join(name).is_dir() => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    for n in 1..1000 {
        let cand = if n == 1 { format!("{stem} copy{ext}") } else { format!("{stem} copy {n}{ext}") };
        if !dir.join(&cand).exists() {
            return dir.join(cand);
        }
    }
    dir.join(format!("{stem} copy {}{ext}", std::process::id()))
}

/// The error of a system tool (cp, zip, tar...) in plain words.
fn tool_error(stderr: &str) -> String {
    if stderr.contains("Disk quota exceeded") {
        return "This account has used all its disk space. Delete some files, or ask for a bigger package.".into();
    }
    if stderr.contains("No space left on device") {
        return "The server's disk is full. Tell your host.".into();
    }
    let lines: Vec<&str> = stderr.lines().filter(|l| !l.trim().is_empty()).collect();
    let tail = lines[lines.len().saturating_sub(3)..].join("\n");
    if tail.is_empty() { "The operation failed".into() } else { tail }
}

/// Runs a system tool in dir, as this (unprivileged) helper, with a plain environment.
fn tool(dir: &Path, prog: &str, opts: &[&str], paths: &[&Path]) -> Result<(), String> {
    let o = std::process::Command::new(prog)
        .current_dir(dir)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LC_ALL", "C")
        .args(opts)
        .args(paths)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|x| if x.kind() == std::io::ErrorKind::NotFound { format!("{prog} is not installed on this server") } else { x.to_string() })?;
    if o.status.success() { Ok(()) } else { Err(tool_error(&String::from_utf8_lossy(&o.stderr))) }
}

/// A file error in words an account owner understands.
fn io_message(x: std::io::Error) -> String {
    match x.raw_os_error() {
        // EDQUOT: the account's disk limit (package) is used up.
        Some(122) => return "This account has used all its disk space. Delete some files, or ask for a bigger package.".to_string(),
        // ENOSPC: the server's own disk is full.
        Some(28) => return "The server's disk is full. Tell your host.".to_string(),
        _ => {}
    }
    match x.kind() {
        std::io::ErrorKind::NotFound => "Not found".to_string(),
        std::io::ErrorKind::PermissionDenied => "Permission denied".to_string(),
        std::io::ErrorKind::AlreadyExists => "Something with this name already exists".to_string(),
        _ => x.to_string(),
    }
}

fn run(req: &Value) -> Result<Value, String> {
    let home = PathBuf::from(req["home"].as_str().ok_or("no home")?);
    let path = |k: &str| inside(&home, req[k].as_str().unwrap_or(""));
    let e = io_message;
    match req["op"].as_str().unwrap_or("") {
        "list" => {
            let dir = path("path")?;
            let mut items: Vec<Value> = std::fs::read_dir(&dir)
                .map_err(e)?
                .flatten()
                .map(|en| entry(&en.path(), en.file_name().to_string_lossy().into_owned()))
                .collect();
            items.sort_by(|a, b| {
                (b["dir"].as_bool(), a["name"].as_str().map(str::to_lowercase)).cmp(&(a["dir"].as_bool(), b["name"].as_str().map(str::to_lowercase)))
            });
            Ok(json!({ "items": items }))
        }
        "read" => {
            let p = path("path")?;
            let md = std::fs::metadata(&p).map_err(e)?;
            if md.len() > MAX_EDIT {
                return Err("This file is too large to edit here (2 MB at most). Download it instead.".into());
            }
            let bytes = std::fs::read(&p).map_err(e)?;
            let text = String::from_utf8(bytes).map_err(|_| "This is not a text file. Download it instead.".to_string())?;
            Ok(json!({ "content": text }))
        }
        "write" => {
            let p = path("path")?;
            let content = req["content"].as_str().ok_or("no content")?;
            if content.len() as u64 > MAX_EDIT {
                return Err("The file is too large (2 MB at most)".into());
            }
            // Write next to the file, then swap it in, keeping its mode.
            let mode = std::fs::metadata(&p).map(|m| m.permissions().mode()).unwrap_or(0o644);
            let tmp = p.with_file_name(format!(".{}.lp-save", p.file_name().and_then(|n| n.to_str()).unwrap_or("file")));
            std::fs::write(&tmp, content).map_err(e)?;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode & 0o7777)).ok();
            std::fs::rename(&tmp, &p).map_err(e)?;
            Ok(json!({ "ok": true }))
        }
        "mkdir" => {
            std::fs::create_dir(path("path")?).map_err(e)?;
            Ok(json!({ "ok": true }))
        }
        "touch" => {
            std::fs::OpenOptions::new().write(true).create_new(true).open(path("path")?).map_err(e)?;
            Ok(json!({ "ok": true }))
        }
        "rename" => {
            let from = path("from")?;
            let to = path("to")?;
            if to.exists() {
                return Err("Something with this name already exists".into());
            }
            std::fs::rename(&from, &to).map_err(e)?;
            Ok(json!({ "ok": true }))
        }
        "delete" => {
            let list = req["paths"].as_array().ok_or("no paths")?;
            for v in list {
                let p = inside(&home, v.as_str().unwrap_or(""))?;
                if p == home {
                    return Err("The home folder cannot be deleted".into());
                }
                let md = std::fs::symlink_metadata(&p).map_err(e)?;
                if md.is_dir() { std::fs::remove_dir_all(&p).map_err(e)? } else { std::fs::remove_file(&p).map_err(e)? }
            }
            Ok(json!({ "ok": true }))
        }
        "chmod" => {
            let p = path("path")?;
            let mode = u32::from_str_radix(req["mode"].as_str().unwrap_or(""), 8).map_err(|_| "Invalid mode".to_string())?;
            if mode > 0o777 {
                return Err("Invalid mode".into());
            }
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).map_err(e)?;
            Ok(json!({ "ok": true }))
        }
        "place" => {
            // Moves a staged upload (made by the agent in the home folder) into place.
            let src = path("src")?;
            let dir = path("dir")?;
            let name = req["name"].as_str().unwrap_or("");
            if !valid_name(name) {
                let _ = std::fs::remove_file(&src);
                return Err("Invalid file name".into());
            }
            let dest = dir.join(name);
            if dest.exists() && req["overwrite"] != json!(true) {
                let _ = std::fs::remove_file(&src);
                return Err(format!("{name} already exists"));
            }
            // Uploads get the usual file mode, so the web server can read them.
            std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o644)).ok();
            if let Err(x) = std::fs::rename(&src, &dest) {
                let _ = std::fs::remove_file(&src);
                return Err(e(x));
            }
            Ok(json!({ "ok": true }))
        }
        "copy" | "move" => {
            let dest = path("dest")?;
            if !dest.is_dir() {
                return Err("Pick a folder to put them in".into());
            }
            let list = req["paths"].as_array().ok_or("no paths")?;
            let moving = req["op"] == json!("move");
            for v in list {
                let src = inside(&home, v.as_str().unwrap_or(""))?;
                if src == home {
                    return Err("The home folder cannot be moved or copied".into());
                }
                let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or("Invalid path")?;
                if dest.starts_with(&src) {
                    return Err(format!("{name} can't go inside itself"));
                }
                std::fs::symlink_metadata(&src).map_err(e)?;
                let target = dest.join(&name);
                if moving {
                    if target == src {
                        continue;
                    }
                    if target.exists() {
                        return Err(format!("{name} already exists there"));
                    }
                    std::fs::rename(&src, &target).map_err(e)?;
                } else {
                    let target = if target.exists() { free_name(&dest, &name) } else { target };
                    tool(&home, "cp", &["-R", "--preserve=mode,timestamps", "--"], &[&src, &target])?;
                }
            }
            Ok(json!({ "ok": true }))
        }
        "compress" => {
            // Names inside one folder, into a .zip or .tar.gz in that folder.
            let dir = path("dir")?;
            let name = req["name"].as_str().unwrap_or("");
            if !valid_name(name) {
                return Err("Invalid archive name".into());
            }
            let archive = dir.join(name);
            if archive.exists() {
                return Err(format!("{name} already exists"));
            }
            let mut items: Vec<PathBuf> = Vec::new();
            for v in req["names"].as_array().ok_or("no names")? {
                let n = v.as_str().unwrap_or("");
                if !valid_name(n) {
                    return Err("Invalid name".into());
                }
                // "./" keeps a name like "-rf" from being read as an option.
                items.push(PathBuf::from(format!("./{n}")));
            }
            if items.is_empty() {
                return Err("Select what to compress".into());
            }
            let refs: Vec<&Path> = items.iter().map(|p| p.as_path()).collect();
            let a = archive.as_path();
            if name.ends_with(".zip") {
                tool(&dir, "zip", &["-r", "-q", "-y"], &[&[a], refs.as_slice()].concat()).inspect_err(|_x| { let _ = std::fs::remove_file(a); })?;
            } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
                tool(&dir, "tar", &["-czf"], &[&[a], refs.as_slice()].concat()).inspect_err(|_x| { let _ = std::fs::remove_file(a); })?;
            } else if name.ends_with(".tar.xz") {
                tool(&dir, "tar", &["-cJf"], &[&[a], refs.as_slice()].concat()).inspect_err(|_x| { let _ = std::fs::remove_file(a); })?;
            } else if name.ends_with(".7z") {
                tool(&dir, sevenz(), &["a", "-y", "-bd", "--"], &[&[a], refs.as_slice()].concat()).inspect_err(|_x| { let _ = std::fs::remove_file(a); })?;
            } else {
                return Err("Name the archive .zip, .tar.gz, .tar.xz or .7z".into());
            }
            Ok(json!({ "ok": true }))
        }
        "archive_list" => {
            let archive = path("path")?;
            let lower = archive.to_string_lossy().to_lowercase();
            let kind = ARCHIVES.iter().find(|(ext, _)| lower.ends_with(ext)).ok_or("This is not an archive")?;
            list_archive(&archive, kind.1)
        }
        "extract" => {
            // Into a new folder next to the archive, named after it, so nothing is overwritten.
            let archive = path("path")?;
            let dir = archive.parent().ok_or("Invalid path")?.to_path_buf();
            let file = archive.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or("Invalid path")?;
            let lower = file.to_lowercase();
            let kind = ARCHIVES.iter().find(|(ext, _)| lower.ends_with(ext)).ok_or("This is not an archive litePanel can extract")?;
            let stem = &file[..file.len() - kind.0.len()];
            let stem = if stem.is_empty() { "extracted" } else { stem };
            let dest = if dir.join(stem).exists() { free_name(&dir, stem) } else { dir.join(stem) };
            if kind.1 == "gunzip" {
                // A single gzipped file: dest is that file.
                let out = std::fs::File::create(&dest).map_err(e)?;
                let st = std::process::Command::new("gzip").env_clear().env("PATH", "/usr/bin:/bin").args(["-dc", "--"]).arg(&archive).stdout(out).stderr(std::process::Stdio::piped()).output().map_err(|x| x.to_string())?;
                if !st.status.success() {
                    let _ = std::fs::remove_file(&dest);
                    return Err(tool_error(&String::from_utf8_lossy(&st.stderr)));
                }
                return Ok(json!({ "ok": true, "into": dest.file_name().map(|n| n.to_string_lossy().into_owned()) }));
            }
            // Only some entries, when chosen in the archive browser.
            let picked = entries(req)?;
            let picked_paths: Vec<PathBuf> = picked.iter().map(PathBuf::from).collect();
            let picked_refs: Vec<&Path> = picked_paths.iter().map(|p| p.as_path()).collect();
            std::fs::create_dir(&dest).map_err(e)?;
            let r = if kind.1 == "unzip" {
                tool(&dir, "unzip", &["-q", "-o"], &[&[archive.as_path()], picked_refs.as_slice(), &[Path::new("-d"), dest.as_path()]].concat())
            } else if kind.1 == "7z" {
                let out = format!("-o{}", dest.display());
                tool(&dir, sevenz(), &["x", "-y", "-bd", &out, "--"], &[&[archive.as_path()], picked_refs.as_slice()].concat())
            } else {
                let mut args: Vec<&Path> = vec![archive.as_path(), Path::new("-C"), dest.as_path()];
                if !picked_refs.is_empty() {
                    args.push(Path::new("--"));
                    args.extend(picked_refs.iter());
                }
                tool(&dir, "tar", &["--no-same-owner", "--no-same-permissions", "-xf"], &args)
            };
            if let Err(x) = r {
                let _ = std::fs::remove_dir_all(&dest);
                return Err(x);
            }
            Ok(json!({ "ok": true, "into": dest.file_name().map(|n| n.to_string_lossy().into_owned()) }))
        }
        "search" => {
            // Names containing the text, under a folder (not following links). Capped.
            let base = path("path")?;
            let q = req["q"].as_str().unwrap_or("").trim().to_lowercase();
            if q.is_empty() {
                return Err("Type what to look for".into());
            }
            let mut found = Vec::new();
            let mut stack = vec![base.clone()];
            let mut seen = 0usize;
            while let Some(d) = stack.pop() {
                let Ok(rd) = std::fs::read_dir(&d) else { continue };
                for en in rd.flatten() {
                    seen += 1;
                    let p = en.path();
                    let name = en.file_name().to_string_lossy().into_owned();
                    let is_dir = en.file_type().map(|t| t.is_dir()).unwrap_or(false);
                    if name.to_lowercase().contains(&q) && found.len() < 300 {
                        let mut v = entry(&p, name);
                        let rel = p.strip_prefix(&home).map(|r| r.to_string_lossy().into_owned()).unwrap_or_default();
                        v["path"] = json!(rel);
                        found.push(v);
                    }
                    if is_dir {
                        stack.push(p);
                    }
                }
                if seen > 200_000 || found.len() >= 300 {
                    break;
                }
            }
            Ok(json!({ "items": found, "more": found.len() >= 300 || seen > 200_000 }))
        }
        _ => Err("Unknown file operation".into()),
    }
}

/// Entry point for `litepanel _fs`. Refuses to run as root.
pub fn helper() -> Result<(), String> {
    if unsafe { libc::geteuid() } == 0 {
        return Err("the file helper never runs as root".into());
    }
    let mut input = String::new();
    std::io::stdin().take(8 << 20).read_to_string(&mut input).map_err(|e| e.to_string())?;
    let req: Value = serde_json::from_str(&input).map_err(|_| "bad request".to_string())?;
    if req["op"] == json!("cat") {
        let home = PathBuf::from(req["home"].as_str().unwrap_or(""));
        let p = inside(&home, req["path"].as_str().unwrap_or(""))?;
        let md = std::fs::metadata(&p).map_err(|_| "Not found".to_string())?;
        if md.is_dir() {
            return Err("Folders cannot be downloaded yet".into());
        }
        if md.len() > MAX_DOWNLOAD {
            return Err("This file is too large to download here (2 GB at most)".into());
        }
        let mut f = std::fs::File::open(&p).map_err(|_| "Permission denied".to_string())?;
        std::io::copy(&mut f, &mut std::io::stdout().lock()).map_err(|e| e.to_string())?;
        return Ok(());
    }
    let out = match run(&req) {
        Ok(v) => json!({ "ok": true, "data": v }),
        Err(e) => json!({ "ok": false, "error": e }),
    };
    let mut so = std::io::stdout().lock();
    let _ = so.write_all(out.to_string().as_bytes());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_stay_inside() {
        let h = Path::new("/home/alice");
        assert_eq!(inside(h, "sites/a.com/public").unwrap(), PathBuf::from("/home/alice/sites/a.com/public"));
        assert_eq!(inside(h, "/sites").unwrap(), PathBuf::from("/home/alice/sites"));
        assert_eq!(inside(h, "").unwrap(), PathBuf::from("/home/alice"));
        assert!(inside(h, "../bob").is_err());
        assert!(inside(h, "sites/../../etc").is_err());
        assert!(valid_name("index.php"));
        assert!(!valid_name("a/b"));
        assert!(!valid_name(".."));
    }
}
