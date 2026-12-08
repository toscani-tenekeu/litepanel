//! Root agent. It listens on a Unix socket that only the panel user can reach
//! and runs a fixed list of operations. It never runs a shell, and every input
//! is validated here again, even though the panel already checks it.

use crate::addons;
use crate::proto::{Req, Resp};
use crate::util::{self, AGENT_SOCK, ENV_FILE};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;
use tokio::process::Command;

const USERS_GROUP: &str = "litepanel-users";
/// May enter account homes: the web servers, which serve the sites kept there.
const WEB_GROUP: &str = "litepanel-web";
const WEB_USERS: &[&str] = &["www-data", "nginx", "apache"];
const FW_FILE: &str = "/etc/litepanel/firewall.nft";

/// One addon change at a time (install, uninstall, enable, settings).
static ADDON_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn serve() -> Result<(), String> {
    if unsafe { libc::geteuid() } != 0 {
        return Err("the agent must run as root".into());
    }
    let dir = std::path::Path::new(AGENT_SOCK).parent().unwrap();
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(AGENT_SOCK);
    let listener = UnixListener::bind(AGENT_SOCK).map_err(|e| e.to_string())?;

    let panel = lookup_user("litepanel");
    let gid = lookup_group("litepanel").unwrap_or(0);
    let path = std::ffi::CString::new(AGENT_SOCK).unwrap();
    let dpath = std::ffi::CString::new(dir.to_str().unwrap()).unwrap();
    unsafe {
        libc::chown(path.as_ptr(), 0, gid);
        libc::chown(dpath.as_ptr(), 0, gid);
    }
    std::fs::set_permissions(AGENT_SOCK, std::fs::Permissions::from_mode(0o660)).ok();
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o750)).ok();
    let _ = addons::ensure_root();
    eprintln!("litepanel agent listening on {AGENT_SOCK}");
    tokio::spawn(moved_to_addons());
    tokio::spawn(isolate_homes());

    loop {
        let (stream, _) = match listener.accept().await {
            Ok(s) => s,
            Err(e) => {
                eprintln!("accept: {e}");
                continue;
            }
        };
        // Only root and the panel user may talk to the agent.
        let uid = stream.peer_cred().map(|c| c.uid()).unwrap_or(u32::MAX);
        if uid != 0 && Some(uid) != panel {
            continue;
        }
        tokio::spawn(async move {
            let (r, mut w) = stream.into_split();
            let mut line = String::new();
            let mut reader = BufReader::new(r.take(256 * 1024));
            if reader.read_line(&mut line).await.is_err() {
                return;
            }
            // A terminal keeps the connection open for the session.
            if let Ok(Req::TermOpen { kind, user, vps, cols, rows }) = serde_json::from_str::<Req>(&line) {
                let reader = reader.into_inner().into_inner();
                if let Err(e) = crate::term::serve(&kind, &user, &vps, cols, rows, reader, w).await {
                    eprintln!("terminal: {e}");
                }
                return;
            }
            let resp = match serde_json::from_str::<Req>(&line) {
                // A long job someone started stops when they stop it (the panel hangs up):
                // dropping the job kills the commands it runs.
                Ok(req) if cancellable(&req) => {
                    let gone = async {
                        let mut b = [0u8; 64];
                        loop {
                            match reader.read(&mut b).await {
                                Ok(0) | Err(_) => break,
                                Ok(_) => continue,
                            }
                        }
                    };
                    tokio::select! {
                        r = handle(req) => r,
                        _ = gone => {
                            eprintln!("operation stopped by the panel");
                            return;
                        }
                    }
                }
                Ok(req) => handle(req).await,
                Err(_) => Resp::err("Unknown operation"),
            };
            let mut out = serde_json::to_vec(&resp).unwrap_or_default();
            out.push(b'\n');
            let _ = w.write_all(&out).await;
        });
    }
}

/// Features that left the core for addons: a server that already uses addons gets
/// them installed once after the update, so nothing it had disappears. The admin can
/// remove them afterwards; they are not put back.
async fn moved_to_addons() {
    // (step, addons, every server?) A step for every server also covers servers without
    // addons: these features were in every litePanel before.
    const STEPS: &[(&str, &[&str], bool)] = &[
        ("0.16-archives", &["archive-zip", "archive-tar"], false),
        ("0.18-core", &["terminal", "firewall", "system-updates", "services"], true),
    ];
    let marks = "/var/lib/litepanel-addons/.moved";
    // A new server may still be busy (its own updates): try again later instead of waiting for a restart.
    for pause in [20, 60, 180, 600, 1800] {
        tokio::time::sleep(std::time::Duration::from_secs(pause)).await;
        if install_moved(STEPS, marks).await {
            return;
        }
    }
}

/// Returns false when an addon could not be installed.
async fn install_moved(steps: &[(&str, &[&str], bool)], marks: &str) -> bool {
    for (step, ids, every) in steps {
        let mark = format!("{marks}/{step}");
        if std::path::Path::new(&mark).exists() {
            continue;
        }
        let installed = addons::installed_ids();
        // A fresh server chooses its addons itself (unless the feature was always there).
        if *every || !installed.is_empty() {
            for id in *ids {
                if installed.iter().any(|i| i == id) {
                    continue;
                }
                let _g = ADDON_LOCK.lock().await;
                match addons::install_from_registry(id, "official").await {
                    Ok(_) => eprintln!("installed {id}: it took over a feature of the core"),
                    Err(e) => {
                        eprintln!("could not install {id} ({e}); trying again later");
                        return false;
                    }
                }
            }
        }
        let _ = std::fs::create_dir_all(marks);
        let _ = std::fs::write(&mark, b"");
    }
    true
}

/// An account's used disk space (MB) and files, from its quota; null when quotas are off.
async fn user_usage(name: &str) -> Result<Value, String> {
    managed(name).await?;
    // "Disk quotas for user alice (uid 1001):" / header / "/dev/sda1 418000 0 0 0 9120 0 0 0"
    let out = run_code("quota", &["-w", "-p", "-u", name]).await.1;
    for line in out.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        // With -p every grace column is a number: blocks quota limit grace files quota limit grace.
        if f.len() >= 6 && f[0].starts_with('/') {
            let kb: u64 = f[1].trim_end_matches('*').parse().unwrap_or(0);
            let files: u64 = f[5].trim_end_matches('*').parse().unwrap_or(0);
            return Ok(json!({ "disk_mb": kb / 1024, "inodes": files }));
        }
    }
    Ok(Value::Null)
}

const LOG_DIR: &str = "/var/log/nginx/litepanel";
/// Most one scan reads from one log; the rest waits for the next round.
const SCAN_MAX: u64 = 256 * 1024 * 1024;

/// Bytes sent per site and month, from `pos` on. Returns {domain: {inode, offset, months: {"2026-12": bytes}}}.
/// A new inode or a shorter file means the log was rotated: reading starts at 0 again.
fn traffic_scan(pos: Vec<(String, u64, u64)>) -> Value {
    use std::io::{BufRead, Read, Seek, SeekFrom};
    use std::os::unix::fs::MetadataExt;
    let mut out = serde_json::Map::new();
    for (d, inode, offset) in pos {
        if d.is_empty() || d.contains("..") || !d.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
            continue;
        }
        let path = format!("{LOG_DIR}/{d}.access.log");
        let Ok(mut f) = std::fs::File::open(&path) else { continue };
        let Ok(md) = f.metadata() else { continue };
        let start = if md.ino() != inode || md.len() < offset { 0 } else { offset };
        if f.seek(SeekFrom::Start(start)).is_err() {
            continue;
        }
        let mut rd = std::io::BufReader::new(f.take(SCAN_MAX));
        let mut months: std::collections::BTreeMap<String, u64> = Default::default();
        let mut used = 0u64;
        let mut line = Vec::new();
        loop {
            line.clear();
            match rd.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if line.last() != Some(&b'\n') {
                        break; // half-written line: read it next time
                    }
                    used += n as u64;
                    if let Some((m, b)) = parse_log_line(&String::from_utf8_lossy(&line)) {
                        *months.entry(m).or_default() += b;
                    }
                }
            }
        }
        out.insert(d, json!({ "inode": md.ino(), "offset": start + used, "months": months }));
    }
    Value::Object(out)
}

/// ("2026-12", bytes) from a combined-format line:
/// `1.2.3.4 - - [02/Dec/2026:01:18:03 +0000] "GET / HTTP/1.1" 200 612 "-" "ua"`
fn parse_log_line(l: &str) -> Option<(String, u64)> {
    let t = l.split_once('[')?.1;
    let (stamp, rest) = t.split_once(']')?;
    let mut sp = stamp.split(|c| c == '/' || c == ':');
    sp.next()?;
    let mon = sp.next()?;
    let year = sp.next()?;
    let mi = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].iter().position(|m| *m == mon)? + 1;
    // After the quoted request: status, then bytes.
    let after = rest.trim_start().strip_prefix('"')?;
    let end = after.find("\" ")?;
    let mut f = after[end + 2..].split_whitespace();
    f.next()?;
    let bytes: u64 = f.next()?.parse().ok()?;
    Some((format!("{year}-{mi:02}"), bytes))
}

/// Jobs a person starts and may stop. Hooks, account creation, the firewall and
/// litePanel's own update always run to the end.
fn cancellable(req: &Req) -> bool {
    matches!(
        req,
        Req::UpdatesCheck
            | Req::UpdatesApply { .. }
            | Req::AddonInstall { .. }
            | Req::AddonUninstall { .. }
            | Req::AddonEnable { .. }
            | Req::AddonConfigure { .. }
            | Req::AddonAction { .. }
            | Req::AddonCatalog
            | Req::FsOp { .. }
            | Req::FsDownload { .. }
            | Req::AddonResList { .. }
            | Req::AddonResCreate { .. }
            | Req::AddonResDelete { .. }
            | Req::AddonResAction { .. }
    )
}

fn lookup_user(name: &str) -> Option<u32> {
    let c = std::ffi::CString::new(name).ok()?;
    let p = unsafe { libc::getpwnam(c.as_ptr()) };
    if p.is_null() { None } else { Some(unsafe { (*p).pw_uid }) }
}

fn lookup_group(name: &str) -> Option<u32> {
    let c = std::ffi::CString::new(name).ok()?;
    let g = unsafe { libc::getgrnam(c.as_ptr()) };
    if g.is_null() { None } else { Some(unsafe { (*g).gr_gid }) }
}

/// Runs a program with arguments (no shell) and returns stdout.
async fn run(prog: &str, args: &[&str]) -> Result<String, String> {
    let started = std::time::Instant::now();
    let child = Command::new(prog)
        .args(args)
        .env("LC_ALL", "C")
        .env("DEBIAN_FRONTEND", "noninteractive")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("{prog}: {e}"))?;
    let mut group = util::KillGroup::new(child.id());
    let out = child.wait_with_output().await.map_err(|e| format!("{prog}: {e}"))?;
    group.disarm();
    let took = started.elapsed();
    if took.as_secs() >= 5 {
        eprintln!("slow command: {prog} {} took {:.1}s", args.join(" "), took.as_secs_f32());
    }
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let err = err.trim();
        Err(if err.is_empty() { format!("{prog} failed ({})", out.status) } else { last_lines(err, 5) })
    }
}

/// Like `run` but returns (exit code, stdout+stderr) without failing.
async fn run_code(prog: &str, args: &[&str]) -> (i32, String) {
    let child = Command::new(prog)
        .args(args)
        .env("LC_ALL", "C")
        .env("DEBIAN_FRONTEND", "noninteractive")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .spawn();
    let child = match child {
        Ok(c) => c,
        Err(e) => return (-1, e.to_string()),
    };
    let mut group = util::KillGroup::new(child.id());
    let res = child.wait_with_output().await;
    group.disarm();
    match res {
        Ok(o) => {
            let mut s = String::from_utf8_lossy(&o.stdout).into_owned();
            s.push_str(&String::from_utf8_lossy(&o.stderr));
            (o.status.code().unwrap_or(-1), s)
        }
        Err(e) => (-1, e.to_string()),
    }
}

fn last_lines(s: &str, n: usize) -> String {
    let lines: Vec<&str> = s.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

fn exists(prog: &str) -> bool {
    ["/usr/sbin/", "/usr/bin/", "/sbin/", "/bin/"]
        .iter()
        .any(|d| std::path::Path::new(&format!("{d}{prog}")).exists())
}

#[derive(PartialEq, Clone, Copy)]
enum Family {
    Debian,
    Rhel,
}

fn os_release() -> Vec<(String, String)> {
    util::read_env_file("/etc/os-release")
}

fn family() -> Family {
    let os = os_release();
    let get = |k: &str| os.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone()).unwrap_or_default();
    let id = format!("{} {}", get("ID"), get("ID_LIKE"));
    if id.contains("rhel") || id.contains("fedora") || id.contains("centos") || id.contains("rocky") || id.contains("almalinux") {
        Family::Rhel
    } else {
        Family::Debian
    }
}

async fn handle(req: Req) -> Resp {
    let res = match req {
        Req::Ping => Ok(json!("pong")),
        Req::SystemInfo => system_info(),
        Req::UserCreate { name } => user_create(&name).await,
        Req::UserDelete { name } => user_delete(&name).await,
        Req::UserSuspend { name } => user_suspend(&name, true).await,
        Req::UserUnsuspend { name } => user_suspend(&name, false).await,
        Req::UserLimits { name, disk_mb, inodes, cpu_pct, ram_mb } => {
            user_limits(&name, disk_mb, inodes, cpu_pct, ram_mb).await
        }
        Req::ServiceList => service_list().await,
        Req::DetectServices => detect_services().await,
        Req::ServiceAction { unit, action } => service_action(&unit, &action).await,
        Req::ServiceLogs { unit, lines } => service_logs(&unit, lines).await,
        Req::FirewallStatus => firewall_status().await,
        Req::FirewallApply { enabled, tcp, udp, blocked, trial } => firewall_apply(enabled, tcp, udp, blocked, trial).await,
        Req::FirewallConfirm => firewall_confirm().await,
        Req::PanelVersions => crate::selfupdate::versions().await,
        Req::PanelUpdate { version } => crate::selfupdate::update(&version).await,
        Req::PanelRollback { version } => crate::selfupdate::rollback(&version).await,
        Req::TermOpen { .. } => Err("A terminal needs its own connection".into()),
        Req::FirewallRevert => firewall_revert().await,
        Req::UpdatesCheck => updates_check().await,
        Req::UpdatesApply { packages } => updates_apply(packages).await,
        Req::SetHostname { name } => set_hostname(&name).await,
        Req::SetPanelPort { port } => set_panel_port(port).await,
        Req::RestartPanel => {
            later(1, &["restart", "litepanel.service"]);
            Ok(Value::Null)
        }
        Req::Reboot => {
            later(2, &["reboot"]);
            Ok(Value::Null)
        }
        Req::AddonList => addons::list().await,
        Req::AddonCatalog => addons::catalog().await,
        Req::AddonInstall { id, registry } => {
            let _g = ADDON_LOCK.lock().await;
            addons::install_from_registry(&id, &registry).await
        }
        Req::AddonRegistries => Ok(addons::registry_list()),
        Req::AddonRegistryAdd { name, url, key } => {
            let _g = ADDON_LOCK.lock().await;
            addons::registry_add(&name, &url, &key).await
        }
        Req::AddonRegistryRemove { id } => {
            let _g = ADDON_LOCK.lock().await;
            addons::registry_remove(&id)
        }
        Req::AddonUninstall { id } => {
            let _g = ADDON_LOCK.lock().await;
            addons::uninstall(&id).await
        }
        Req::AddonEnable { id, enabled } => {
            let _g = ADDON_LOCK.lock().await;
            addons::set_enabled(&id, enabled).await
        }
        Req::AddonConfigure { id, settings } => {
            let _g = ADDON_LOCK.lock().await;
            addons::configure(&id, settings).await
        }
        Req::AddonAction { id, action } => addons::action(&id, &action).await,
        Req::AddonHooks { event, data } => addons::hooks(&event, data).await,
        Req::AddonWebhook { addon, token, headers, body } => addons::webhook(&addon, &token, &headers, body).await,
        Req::FsOp { user, req } => fs_op(&user, req).await,
        Req::FsUpload { user, tmp, dir, name, overwrite } => fs_upload(&user, &tmp, &dir, &name, overwrite).await,
        Req::FsDownload { user, path } => fs_download(&user, &path).await,
        Req::AddonResources => addons::resources(),
        Req::AddonTools => addons::file_tools(),
        Req::UserUsage { name } => user_usage(&name).await,
        Req::UsageAll { names } => {
            let mut out = serde_json::Map::new();
            for n in names {
                if let Ok(v) = user_usage(&n).await {
                    out.insert(n, v);
                }
            }
            Ok(Value::Object(out))
        }
        Req::TrafficScan { pos } => Ok(tokio::task::spawn_blocking(move || traffic_scan(pos)).await.unwrap_or(Value::Null)),
        Req::AddonResList { addon, res, user, domains, limits } => {
            match if user.is_empty() { Ok(()) } else { managed(&user).await } {
                Ok(()) => addons::res_list(&addon, &res, &user, &domains, &limits).await,
                Err(e) => Err(e),
            }
        }
        Req::AddonResCreate { addon, res, user, inputs, domains, limits } => {
            match if user.is_empty() { Ok(()) } else { managed(&user).await } {
                Ok(()) => addons::res_create(&addon, &res, &user, inputs, &domains, &limits).await,
                Err(e) => Err(e),
            }
        }
        Req::AddonResDelete { addon, res, user, id, domains, limits } => {
            match if user.is_empty() { Ok(()) } else { managed(&user).await } {
                Ok(()) => addons::res_delete(&addon, &res, &user, &id, &domains, &limits).await,
                Err(e) => Err(e),
            }
        }
        Req::AddonResAction { addon, res, user, id, action, inputs, domains, limits } => {
            match if user.is_empty() { Ok(()) } else { managed(&user).await } {
                Ok(()) => addons::res_action(&addon, &res, &user, &id, &action, inputs, &domains, &limits).await,
                Err(e) => Err(e),
            }
        }
    };
    match res {
        Ok(v) => Resp::ok(v),
        Err(e) => Resp::err(e),
    }
}

/// Runs systemctl after a short delay so the reply reaches the panel first.
fn later(secs: u64, args: &'static [&'static str]) {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(secs)).await;
        let _ = run("systemctl", args).await;
    });
}

fn system_info() -> Result<Value, String> {
    let os = os_release();
    let get = |k: &str| os.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone()).unwrap_or_default();
    Ok(json!({
        "os": get("PRETTY_NAME"),
        "id": get("ID"),
        "version": get("VERSION_ID"),
        "family": if family() == Family::Rhel { "rhel" } else { "debian" },
    }))
}

// ---------- Linux accounts ----------

pub(crate) async fn managed(name: &str) -> Result<(), String> {
    if !util::valid_username(name) {
        return Err("Invalid username".into());
    }
    let groups = run("id", &["-nG", name]).await.map_err(|_| "No such system user".to_string())?;
    if groups.split_whitespace().any(|g| g == USERS_GROUP) {
        Ok(())
    } else {
        Err("This system user is not managed by litePanel".into())
    }
}

async fn user_create(name: &str) -> Result<Value, String> {
    if !util::valid_username(name) {
        return Err("Invalid username".into());
    }
    if lookup_user(name).is_some() {
        return Err("A system user with this name already exists".into());
    }
    if lookup_group(USERS_GROUP).is_none() {
        run("groupadd", &["--system", USERS_GROUP]).await?;
    }
    let home = format!("/home/{name}");
    run("useradd", &["-m", "-U", "-G", USERS_GROUP, "-s", "/usr/sbin/nologin", "-d", &home, name]).await?;
    web_group().await?;
    private_home(name)?;
    Ok(json!({ "uid": lookup_user(name), "home": home }))
}

/// Creates the web servers' group and adds the web users that exist. When one is added,
/// running web servers reload so their workers get the group.
async fn web_group() -> Result<(), String> {
    if lookup_group(WEB_GROUP).is_none() {
        run("groupadd", &["--system", WEB_GROUP]).await?;
    }
    let mut added = false;
    for user in WEB_USERS {
        if lookup_user(user).is_none() {
            continue;
        }
        let groups = run("id", &["-nG", user]).await.unwrap_or_default();
        if !groups.split_whitespace().any(|g| g == WEB_GROUP) {
            run("usermod", &["-a", "-G", WEB_GROUP, user]).await?;
            added = true;
        }
    }
    if added {
        for unit in ["nginx.service", "apache2.service", "httpd.service", "lshttpd.service"] {
            let _ = run("systemctl", &["try-reload-or-restart", unit]).await;
        }
    }
    Ok(())
}

/// The home is closed to the other accounts (mode 710): only its owner, and the web
/// servers through their group, can go inside.
fn private_home(name: &str) -> Result<(), String> {
    let home = format!("/home/{name}");
    // /home belongs to root, so the account cannot swap its home for a link in between.
    if !std::fs::symlink_metadata(&home).map(|m| m.is_dir()).unwrap_or(false) {
        return Ok(());
    }
    let (Some(uid), Some(gid)) = (lookup_user(name), lookup_group(WEB_GROUP)) else { return Err("The web group is missing".into()) };
    std::os::unix::fs::chown(&home, Some(uid), Some(gid)).map_err(|e| e.to_string())?;
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o710)).map_err(|e| e.to_string())
}

/// Applies the above to every account: at agent start (accounts made before this version)
/// and after an addon is installed (it may bring a web server and its user).
pub(crate) async fn isolate_homes() {
    let members = std::fs::read_to_string("/etc/group")
        .unwrap_or_default()
        .lines()
        .find_map(|l| l.strip_prefix(&format!("{USERS_GROUP}:")).map(|rest| rest.rsplit(':').next().unwrap_or("").to_string()))
        .unwrap_or_default();
    if members.is_empty() {
        return;
    }
    if let Err(e) = web_group().await {
        eprintln!("could not prepare the web group: {e}");
        return;
    }
    for name in members.split(',').filter(|n| util::valid_username(n)) {
        if let Err(e) = private_home(name) {
            eprintln!("could not close the home of {name}: {e}");
        }
    }
}

async fn user_delete(name: &str) -> Result<Value, String> {
    managed(name).await?;
    let uid = lookup_user(name);
    stop_processes(name).await;
    let res = match run("userdel", &["-r", name]).await {
        // A PHP or cron process can start again in between; stop it and force.
        Err(e) if e.contains("currently used") => {
            stop_processes(name).await;
            run("userdel", &["-r", "-f", name]).await
        }
        r => r,
    };
    res.or_else(|e| {
        // userdel returns 12 when the mail spool is missing; the user is gone anyway.
        if lookup_user(name).is_none() { Ok(String::new()) } else { Err(e) }
    })?;
    if let Some(uid) = uid {
        let _ = std::fs::remove_dir_all(format!("/etc/systemd/system/user-{uid}.slice.d"));
        let _ = run("systemctl", &["daemon-reload"]).await;
    }
    Ok(Value::Null)
}

/// Kills every process of a user, waiting up to 5 seconds for them to end.
async fn stop_processes(name: &str) {
    for _ in 0..25 {
        let _ = run("pkill", &["-KILL", "-u", name]).await;
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        if run("pgrep", &["-u", name]).await.is_err() {
            return;
        }
    }
}

async fn user_suspend(name: &str, suspend: bool) -> Result<Value, String> {
    managed(name).await?;
    if suspend {
        run("usermod", &["-L", "-e", "1", name]).await?;
        stop_processes(name).await;
    } else {
        run("usermod", &["-U", "-e", "", name]).await.or_else(|e| {
            // usermod -U refuses when there is no password at all; that is fine.
            if e.contains("password") { Ok(String::new()) } else { Err(e) }
        })?;
        run("usermod", &["-e", "", name]).await?;
    }
    Ok(Value::Null)
}

async fn user_limits(name: &str, disk_mb: u64, inodes: u64, cpu_pct: u32, ram_mb: u64) -> Result<Value, String> {
    managed(name).await?;
    let uid = lookup_user(name).ok_or("No such system user")?;
    // CPU and RAM through a systemd drop-in on the user's slice (cgroups v2).
    let dir = format!("/etc/systemd/system/user-{uid}.slice.d");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let cpu = if cpu_pct == 0 { String::new() } else { format!("{cpu_pct}%") };
    let ram = if ram_mb == 0 { "infinity".to_string() } else { format!("{ram_mb}M") };
    std::fs::write(
        format!("{dir}/50-litepanel.conf"),
        format!("# Managed by litePanel\n[Slice]\nCPUQuota={cpu}\nMemoryMax={ram}\nTasksMax=512\n"),
    )
    .map_err(|e| e.to_string())?;
    // Time limits: right after install, quota setup (litepanel-quota.service) may still be
    // installing packages or scanning the disk, and these can wait on it. That setup applies
    // every account's limits when it finishes, so nothing is lost.
    let mut warning = None;
    if let Err(e) = run("timeout", &["20", "systemctl", "daemon-reload"]).await {
        warning = Some(format!("CPU and memory limits apply after the next reload: {e}"));
    }

    // Disk quota, only when the filesystem has quotas turned on.
    if exists("setquota") {
        let blocks = (disk_mb * 1024).to_string();
        let ino = inodes.to_string();
        if let Err(e) = run("timeout", &["8", "setquota", "-u", name, &blocks, &blocks, &ino, &ino, "-a"]).await {
            warning = Some(format!("Disk quota not applied yet: {e}"));
        }
    } else if disk_mb > 0 || inodes > 0 {
        warning = Some("Disk quota not applied: quota tools are not installed".into());
    }
    Ok(json!({ "warning": warning }))
}

// ---------- file manager ----------

pub const PANEL_TMP: &str = "/var/lib/litepanel/tmp";

/// Starts `litepanel _fs` as the account's user, with its own uid, gid and groups.
async fn as_user(name: &str, req: &Value, stdout: std::process::Stdio) -> Result<tokio::process::Child, String> {
    managed(name).await?;
    let c = std::ffi::CString::new(name).map_err(|_| "Invalid user")?;
    let pw = unsafe { libc::getpwnam(c.as_ptr()) };
    if pw.is_null() {
        return Err("No such system user".into());
    }
    let (uid, gid) = unsafe { ((*pw).pw_uid, (*pw).pw_gid) };
    if uid == 0 {
        return Err("Refusing to act as root".into());
    }
    // After an update replaced the binary, current_exe() names the old, deleted file
    // ("/usr/local/bin/litepanel (deleted)"); the new one is at the same path.
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = match exe.to_str().and_then(|s| s.strip_suffix(" (deleted)")) {
        Some(p) if std::path::Path::new(p).exists() => std::path::PathBuf::from(p),
        _ => exe,
    };
    let mut child = Command::new("setpriv")
        .args(["--reuid", &uid.to_string(), "--regid", &gid.to_string(), "--init-groups", "--reset-env", "--"])
        .arg(exe)
        .arg("_fs")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .current_dir("/")
        .stdin(std::process::Stdio::piped())
        .stdout(stdout)
        .stderr(std::process::Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("setpriv: {e}"))?;
    let mut body = req.clone();
    body["home"] = json!(format!("/home/{name}"));
    if let Some(mut si) = child.stdin.take() {
        si.write_all(body.to_string().as_bytes()).await.map_err(|e| e.to_string())?;
    }
    Ok(child)
}

async fn fs_op(name: &str, req: Value) -> Result<Value, String> {
    if req["op"] == json!("cat") {
        return Err("Use download".into());
    }
    let child = as_user(name, &req, std::process::Stdio::piped()).await?;
    // Stopped half-way: cp, zip or tar under the helper stop too.
    let mut group = util::KillGroup::new(child.id());
    // Copying, archiving and searching big folders can take a while.
    let long = matches!(req["op"].as_str(), Some("copy" | "compress" | "extract" | "search"));
    let out = tokio::time::timeout(std::time::Duration::from_secs(if long { 900 } else { 120 }), child.wait_with_output())
        .await
        .map_err(|_| "The file operation took too long".to_string())?
        .map_err(|e| e.to_string())?;
    group.disarm();
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|_| {
        let err = String::from_utf8_lossy(&out.stderr);
        if err.trim().is_empty() { "The file helper failed".to_string() } else { last_lines(err.trim(), 3) }
    })?;
    if v["ok"] == json!(true) { Ok(v["data"].clone()) } else { Err(v["error"].as_str().unwrap_or("Error").to_string()) }
}

/// A file in the panel's own temp folder, given by its bare name.
fn panel_tmp(tmp: &str) -> Result<std::path::PathBuf, String> {
    if tmp.is_empty() || !tmp.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'.') || tmp.starts_with('.') {
        return Err("Invalid upload".into());
    }
    let p = std::path::Path::new(PANEL_TMP).join(tmp);
    let md = std::fs::symlink_metadata(&p).map_err(|_| "The upload is gone".to_string())?;
    if !md.file_type().is_file() {
        return Err("Invalid upload".into());
    }
    Ok(p)
}

async fn fs_upload(name: &str, tmp: &str, dir: &str, file: &str, overwrite: bool) -> Result<Value, String> {
    use std::os::unix::fs::OpenOptionsExt;
    managed(name).await?;
    let src = panel_tmp(tmp)?;
    let c = std::ffi::CString::new(name).map_err(|_| "Invalid user")?;
    let pw = unsafe { libc::getpwnam(c.as_ptr()) };
    if pw.is_null() {
        let _ = std::fs::remove_file(&src);
        return Err("No such system user".into());
    }
    let (uid, gid) = unsafe { ((*pw).pw_uid, (*pw).pw_gid) };
    // Copy into the home folder as a new file owned by the user (no links
    // followed), then let the user's own helper move it into place.
    let stage_name = format!(".lp-upload-{}", util::hex(&util::random_bytes::<8>()));
    let stage = std::path::Path::new("/home").join(name).join(&stage_name);
    let res = (|| -> Result<(), String> {
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(libc::O_NOFOLLOW)
            .mode(0o600)
            .open(&stage)
            .map_err(|e| format!("Could not stage the upload: {e}"))?;
        std::os::unix::fs::fchown(&out, Some(uid), Some(gid)).map_err(|e| e.to_string())?;
        let mut inp = std::fs::File::open(&src).map_err(|e| e.to_string())?;
        std::io::copy(&mut inp, &mut out).map_err(|e| format!("Could not save the upload: {e}"))?;
        Ok(())
    })();
    let _ = std::fs::remove_file(&src);
    if let Err(e) = res {
        let _ = std::fs::remove_file(&stage);
        return Err(e);
    }
    let r = fs_op(name, json!({ "op": "place", "src": stage_name, "dir": dir, "name": file, "overwrite": overwrite })).await;
    if r.is_err() {
        let _ = std::fs::remove_file(&stage);
    }
    r
}

async fn fs_download(name: &str, path: &str) -> Result<Value, String> {
    use std::os::unix::fs::OpenOptionsExt;
    let out_name = format!("dl-{}", util::hex(&util::random_bytes::<12>()));
    let out_path = std::path::Path::new(PANEL_TMP).join(&out_name);
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .custom_flags(libc::O_NOFOLLOW)
        .mode(0o600)
        .open(&out_path)
        .map_err(|e| format!("Could not prepare the download: {e}"))?;
    if let Some(panel) = lookup_user("litepanel") {
        let _ = std::os::unix::fs::fchown(&file, Some(panel), None);
    }
    let child = match as_user(name, &json!({ "op": "cat", "path": path }), std::process::Stdio::from(file)).await {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(&out_path);
            return Err(e);
        }
    };
    let mut group = util::KillGroup::new(child.id());
    let out = tokio::time::timeout(std::time::Duration::from_secs(1800), child.wait_with_output()).await;
    if matches!(out, Ok(Ok(_))) {
        group.disarm();
    }
    match out {
        Ok(Ok(o)) if o.status.success() => {
            let size = std::fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
            Ok(json!({ "file": out_name, "size": size }))
        }
        Ok(Ok(o)) => {
            let _ = std::fs::remove_file(&out_path);
            let err = String::from_utf8_lossy(&o.stderr);
            Err(err.trim().trim_start_matches("error: ").to_string())
        }
        _ => {
            let _ = std::fs::remove_file(&out_path);
            Err("The download took too long".into())
        }
    }
}

// ---------- systemd services ----------

async fn service_list() -> Result<Value, String> {
    let units = run("systemctl", &["list-units", "--type=service", "--all", "--no-legend", "--plain", "--no-pager"]).await?;
    let files = run("systemctl", &["list-unit-files", "--type=service", "--no-legend", "--no-pager"]).await.unwrap_or_default();
    let enabled: std::collections::HashMap<&str, &str> = files
        .lines()
        .filter_map(|l| {
            let mut p = l.split_whitespace();
            Some((p.next()?, p.next()?))
        })
        .collect();
    let mut list = Vec::new();
    for l in units.lines() {
        let p: Vec<&str> = l.split_whitespace().collect();
        if p.len() < 4 || p[1] == "not-found" {
            continue;
        }
        list.push(json!({
            "unit": p[0],
            "active": p[2],
            "sub": p[3],
            "description": p[4..].join(" "),
            "enabled": enabled.get(p[0]).copied().unwrap_or(""),
        }));
    }
    Ok(Value::Array(list))
}

/// What the server already runs, grouped for the setup wizard. Only reads.
async fn detect_services() -> Result<Value, String> {
    // (kind, label, units, addon that manages it)
    const DEFS: &[(&str, &str, &[&str], &str)] = &[
        ("web", "nginx", &["nginx.service"], "nginx"),
        ("web", "Apache", &["apache2.service", "httpd.service"], "apache"),
        ("web", "LiteSpeed", &["lshttpd.service", "lsws.service", "openlitespeed.service"], "litespeed"),
        ("web", "Caddy", &["caddy.service"], ""),
        ("database", "MariaDB / MySQL", &["mariadb.service", "mysql.service", "mysqld.service"], "mariadb"),
        ("database", "PostgreSQL", &["postgresql.service"], "postgresql"),
        ("mail", "Postfix", &["postfix.service"], "mail"),
        ("mail", "Exim", &["exim4.service"], ""),
        ("mail", "Dovecot", &["dovecot.service"], "mail"),
        ("dns", "PowerDNS", &["pdns.service"], "dns"),
        ("dns", "BIND", &["named.service", "bind9.service"], ""),
        ("firewall", "ufw", &["ufw.service"], "firewall"),
        ("firewall", "firewalld", &["firewalld.service"], ""),
        ("firewall", "nftables", &["nftables.service"], "firewall"),
    ];
    let files = run("systemctl", &["list-unit-files", "--type=service", "--no-legend", "--no-pager"]).await.unwrap_or_default();
    let present: std::collections::HashSet<&str> = files.lines().filter_map(|l| l.split_whitespace().next()).collect();
    let mut out = Vec::new();
    for (kind, label, units, addon) in DEFS {
        let Some(unit) = units.iter().find(|u| present.contains(**u)) else { continue };
        let active = run("systemctl", &["is-active", unit]).await.map(|s| s.trim() == "active").unwrap_or(false);
        out.push(json!({ "kind": kind, "name": label, "unit": unit, "active": active, "addon": addon }));
    }
    Ok(Value::Array(out))
}

async fn service_action(unit: &str, action: &str) -> Result<Value, String> {
    if !util::valid_unit(unit) {
        return Err("Invalid service name".into());
    }
    if !["start", "stop", "restart", "reload", "enable", "disable", "reset-failed"].contains(&action) {
        return Err("Invalid action".into());
    }
    let own = unit.starts_with("litepanel");
    if own && ["stop", "disable"].contains(&action) {
        return Err("litePanel services cannot be stopped from the panel".into());
    }
    if own && action == "restart" {
        // Restarting ourselves from inside a request: reply first.
        later(1, if unit == "litepanel-agent.service" { &["restart", "litepanel-agent.service"] } else { &["restart", "litepanel.service"] });
        return Ok(Value::Null);
    }
    run("systemctl", &[action, unit]).await?;
    Ok(Value::Null)
}

async fn service_logs(unit: &str, lines: u32) -> Result<Value, String> {
    if !util::valid_unit(unit) {
        return Err("Invalid service name".into());
    }
    let n = lines.clamp(10, 2000).to_string();
    let out = run("journalctl", &["-u", unit, "-n", &n, "--no-pager", "-o", "short-iso"]).await?;
    Ok(json!(out))
}

// ---------- firewall (nftables) ----------

async fn other_firewall() -> Option<&'static str> {
    if exists("ufw") {
        if let Ok(s) = run("ufw", &["status"]).await {
            if s.contains("Status: active") {
                return Some("ufw");
            }
        }
    }
    if run("systemctl", &["is-active", "--quiet", "firewalld"]).await.is_ok() {
        return Some("firewalld");
    }
    None
}

async fn ssh_ports() -> Vec<u16> {
    let mut ports: Vec<u16> = run("sshd", &["-T"])
        .await
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.strip_prefix("port ").and_then(|p| p.trim().parse().ok()))
        .collect();
    if ports.is_empty() {
        ports.push(22);
    }
    ports
}

async fn firewall_status() -> Result<Value, String> {
    let active = run("nft", &["list", "table", "inet", "litepanel"]).await.is_ok();
    let mut always = ssh_ports().await;
    always.push(util::panel_port());
    Ok(json!({
        "nft": exists("nft"),
        "active": active,
        "other": other_firewall().await,
        "always_open": always,
        "listening": listening().await,
    }))
}

/// Services reachable from outside: listening on every address or on this server's own
/// (non-bridge) addresses. Loopback-only and container-bridge sockets are left out.
async fn listening() -> Vec<Value> {
    let mut own: Vec<String> = Vec::new();
    if let Ok(out) = run("ip", &["-o", "addr", "show", "scope", "global"]).await {
        for l in out.lines() {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 4 {
                continue;
            }
            let ifc = f[1];
            let bridge = ["docker", "br-", "veth", "virbr", "incusbr", "lxdbr", "cni", "flannel", "cali"].iter().any(|p| ifc.starts_with(p))
                || std::path::Path::new(&format!("/sys/class/net/{ifc}/bridge")).exists();
            if !bridge {
                own.push(f[3].split('/').next().unwrap_or("").to_string());
            }
        }
    }
    let Ok(out) = run("ss", &["-H", "-lntup"]).await else { return Vec::new() };
    let mut seen = std::collections::BTreeMap::new();
    for l in out.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 5 {
            continue;
        }
        let proto = f[0];
        let local = f[4];
        let Some((host, port)) = local.rsplit_once(':') else { continue };
        let Ok(port) = port.parse::<u16>() else { continue };
        if host.contains('%') {
            continue; // bound to one interface (a bridge or loopback)
        }
        let host = host.trim_start_matches('[').trim_end_matches(']');
        let public = matches!(host, "0.0.0.0" | "::" | "*") || own.iter().any(|o| o == host);
        if !public || (proto == "udp" && port >= 32768) {
            continue;
        }
        let process = l.split("((\"").nth(1).and_then(|x| x.split('"').next()).unwrap_or("").to_string();
        seen.entry((proto.to_string(), port)).or_insert(process);
    }
    seen.into_iter().map(|((proto, port), process)| json!({ "proto": proto, "port": port, "process": process })).collect()
}

/// A ruleset being tried: (id, rules to go back to, new rules, firewall on).
static FW_TRIAL: std::sync::Mutex<Option<(u64, String, String, bool)>> = std::sync::Mutex::new(None);
const FW_TRIAL_SECS: u64 = 60;
const FW_EMPTY: &str = "table inet litepanel\ndelete table inet litepanel\n";

async fn fw_persist(rules: &str, enabled: bool) -> Result<(), String> {
    std::fs::write(FW_FILE, rules).map_err(|e| e.to_string())?;
    let _ = run("systemctl", &[if enabled { "enable" } else { "disable" }, "litepanel-firewall.service"]).await;
    Ok(())
}

/// Keeps the rules being tried: saved for boot.
async fn firewall_confirm() -> Result<Value, String> {
    let t = FW_TRIAL.lock().unwrap().take();
    let Some((_, _, rules, enabled)) = t else { return Err("There are no new firewall rules waiting. They may have been undone already; apply them again.".into()) };
    fw_persist(&rules, enabled).await?;
    Ok(json!({ "ok": true }))
}

/// Goes back to the rules from before the trial, now.
async fn firewall_revert() -> Result<Value, String> {
    let t = FW_TRIAL.lock().unwrap().take();
    if let Some((_, prev, _, _)) = t {
        nft_stdin(&["-f", "-"], &prev).await?;
    }
    Ok(json!({ "ok": true }))
}

/// Sorted ports as nftables elements, with consecutive ones as ranges: "22, 80, 30000-30099".
fn port_ranges(v: &[u16]) -> Vec<String> {
    let mut out: Vec<(u16, u16)> = Vec::new();
    for &p in v {
        match out.last_mut() {
            Some(last) if p == last.1.wrapping_add(1) && p != 0 => last.1 = p,
            Some(last) if p == last.1 => {}
            _ => out.push((p, p)),
        }
    }
    out.into_iter().map(|(a, b)| if a == b { a.to_string() } else { format!("{a}-{b}") }).collect()
}

async fn firewall_apply(enabled: bool, tcp: Vec<u16>, udp: Vec<u16>, blocked: Vec<String>, trial: bool) -> Result<Value, String> {
    if !exists("nft") {
        return Err("nftables is not installed".into());
    }
    if enabled {
        if let Some(o) = other_firewall().await {
            return Err(format!("{o} is active. Turn it off before using the litePanel firewall."));
        }
    }
    let mut v4 = Vec::new();
    let mut v6 = Vec::new();
    for ip in &blocked {
        if !util::valid_ip(ip) {
            return Err(format!("Invalid IP address: {ip}"));
        }
        if ip.starts_with("127.") || ip == "::1" {
            return Err("Localhost cannot be blocked".into());
        }
        if ip.contains(':') { v6.push(ip.as_str()) } else { v4.push(ip.as_str()) }
    }
    let mut tcp_ports = tcp;
    tcp_ports.extend(ssh_ports().await);
    tcp_ports.push(util::panel_port());
    tcp_ports.sort_unstable();
    tcp_ports.dedup();
    let mut udp_ports = udp;
    udp_ports.sort_unstable();
    udp_ports.dedup();

    let join = |v: &[u16]| port_ranges(v).join(", ");
    let set = |name: &str, ty: &str, items: &[&str]| {
        let mut s = format!("  set {name} {{\n    type {ty}\n    flags interval\n");
        if !items.is_empty() {
            s.push_str(&format!("    elements = {{ {} }}\n", items.join(", ")));
        }
        s.push_str("  }\n");
        s
    };
    let mut rules = String::from("table inet litepanel\ndelete table inet litepanel\n");
    if enabled {
        rules.push_str("table inet litepanel {\n");
        rules.push_str(&set("blocked4", "ipv4_addr", &v4));
        rules.push_str(&set("blocked6", "ipv6_addr", &v6));
        rules.push_str("  chain input {\n    type filter hook input priority filter; policy drop;\n");
        rules.push_str("    iif lo accept\n    ip saddr @blocked4 drop\n    ip6 saddr @blocked6 drop\n");
        rules.push_str("    ct state established,related accept\n    ct state invalid drop\n");
        rules.push_str("    meta l4proto { icmp, ipv6-icmp } accept\n");
        // Container and VM bridges need DHCP and DNS from the host.
        for br in ["incusbr*", "lxdbr*", "docker*", "virbr*", "br-*"] {
            rules.push_str(&format!("    iifname \"{br}\" accept\n"));
        }
        rules.push_str(&format!("    tcp dport {{ {} }} accept\n", join(&tcp_ports)));
        if !udp_ports.is_empty() {
            rules.push_str(&format!("    udp dport {{ {} }} accept\n", join(&udp_ports)));
        }
        rules.push_str("  }\n}\n");
    }

    // Check first, then apply atomically.
    nft_stdin(&["-c", "-f", "-"], &rules).await?;
    if !trial {
        nft_stdin(&["-f", "-"], &rules).await?;
        fw_persist(&rules, enabled).await?;
        return Ok(json!({ "tcp": tcp_ports, "udp": udp_ports }));
    }
    // A trial: what is in force now (the saved rules, or none) comes back by itself after
    // a minute unless the panel confirms, so a rule that cuts the admin off undoes itself.
    // What is in force right now, to go back to.
    let live = match run("nft", &["list", "table", "inet", "litepanel"]).await {
        Ok(t) => format!("{FW_EMPTY}{t}"),
        Err(_) => FW_EMPTY.to_string(),
    };
    let id = u64::from_le_bytes(util::random_bytes::<8>());
    {
        let mut t = FW_TRIAL.lock().unwrap();
        // A trial replacing another keeps the rules from before the first one.
        let prev = t.take().map(|x| x.1).unwrap_or(live);
        *t = Some((id, prev, rules.clone(), enabled));
    }
    nft_stdin(&["-f", "-"], &rules).await?;
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(FW_TRIAL_SECS)).await;
        let back = {
            let mut t = FW_TRIAL.lock().unwrap();
            match t.as_ref() {
                Some((i, p, _, _)) if *i == id => { let p = p.clone(); *t = None; Some(p) }
                _ => None,
            }
        };
        if let Some(p) = back {
            eprintln!("firewall: new rules were not confirmed in {FW_TRIAL_SECS}s; going back to the previous ones");
            let _ = nft_stdin(&["-f", "-"], &p).await;
        }
    });
    Ok(json!({ "tcp": tcp_ports, "udp": udp_ports, "trial": FW_TRIAL_SECS }))
}

async fn nft_stdin(args: &[&str], input: &str) -> Result<(), String> {
    let mut child = Command::new("nft")
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input.as_bytes()).await.map_err(|e| e.to_string())?;
    }
    let out = child.wait_with_output().await.map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("nft: {}", last_lines(String::from_utf8_lossy(&out.stderr).trim(), 4)))
    }
}

// ---------- updates ----------

fn reboot_required_debian() -> bool {
    std::path::Path::new("/var/run/reboot-required").exists()
}

async fn reboot_required() -> bool {
    match family() {
        Family::Debian => reboot_required_debian(),
        Family::Rhel => exists("needs-restarting") && run_code("needs-restarting", &["-r"]).await.0 == 1,
    }
}

/// Why an update needs the admin's attention, or None when it is routine.
pub fn update_risk(pkg: &str) -> Option<&'static str> {
    // dnf names carry the architecture: kernel-core.x86_64
    let name = pkg.rsplit_once('.').filter(|(_, a)| ["x86_64", "noarch", "i686", "aarch64"].contains(a)).map(|(n, _)| n).unwrap_or(pkg);
    // Client tools, command-line front ends and docs restart nothing.
    if name.ends_with("-client") || name.contains("-client-") || name.ends_with("-cli") || name.ends_with("-doc") || name.ends_with("-docs") {
        return None;
    }
    let any = |list: &[&str]| list.iter().any(|p| name == *p || name.starts_with(&format!("{p}-")) || (p.ends_with('*') && name.starts_with(p.trim_end_matches('*'))));
    if any(&["linux-image*", "linux-headers*", "linux-modules*", "linux-generic", "linux-virtual", "linux-firmware", "kernel", "grub*", "shim*", "efibootmgr"]) {
        return Some("Kernel or boot loader. Needs a reboot, and a bad one can stop the server from starting.");
    }
    if any(&["openssh*", "ssh", "libpam*", "pam", "sudo", "network-manager", "netplan*", "ifupdown", "cloud-init", "iptables", "nftables", "firewalld", "ufw"]) {
        return Some("Remote access, login or network. If it goes wrong you can lose SSH access.");
    }
    if any(&["systemd*", "libsystemd0", "udev", "libudev1", "libc6", "libc-bin", "glibc*", "dbus*", "libdbus*"]) {
        return Some("Core system package. Many services restart.");
    }
    if any(&["mariadb*", "mysql*", "percona*", "postgresql*", "redis*", "valkey*", "mongodb*"]) {
        return Some("Database server. It restarts and may upgrade its data files.");
    }
    if any(&["nginx*", "apache2*", "httpd*", "php*", "libapache2*", "openlitespeed*", "lsphp*"]) {
        return Some("Web server or PHP. Sites restart and settings can change.");
    }
    if any(&["docker*", "containerd*", "runc", "lxd*", "incus*", "lxc*", "snapd", "podman*"]) {
        return Some("Containers. They may stop or restart.");
    }
    None
}

async fn updates_check() -> Result<Value, String> {
    let mut list = Vec::new();
    let mut repo_changes: Vec<String> = Vec::new();
    match family() {
        Family::Debian => {
            // First without accepting changes, so changed sources can be shown.
            let (code, out) = run_code("apt-get", &["update", "-qq"]).await;
            if code != 0 {
                repo_changes = out
                    .lines()
                    .filter(|l| l.contains("changed its"))
                    .map(|l| l.trim_start_matches("E: ").trim_start_matches("N: ").trim().to_string())
                    .collect();
                if repo_changes.is_empty() {
                    return Err(last_lines(&out, 5));
                }
                // Accept them (as `apt update` does after asking) and continue.
                run("apt-get", &["update", "-qq", "--allow-releaseinfo-change"]).await?;
            }
            let out = run("apt", &["list", "--upgradable"]).await.unwrap_or_default();
            for l in out.lines() {
                // name/suite version arch [upgradable from: old]
                let Some((name, rest)) = l.split_once('/') else { continue };
                let p: Vec<&str> = rest.split_whitespace().collect();
                if p.len() < 2 {
                    continue;
                }
                let from = l.rsplit("from: ").next().filter(|_| l.contains("from: ")).map(|s| s.trim_end_matches(']'));
                list.push(json!({ "name": name, "version": p[1], "from": from, "risk": update_risk(name) }));
            }
        }
        Family::Rhel => {
            let (code, out) = run_code("dnf", &["-q", "check-update"]).await;
            if code != 0 && code != 100 {
                return Err(last_lines(&out, 5));
            }
            for l in out.lines() {
                if l.starts_with("Obsoleting") || l.starts_with("Security:") {
                    break;
                }
                let p: Vec<&str> = l.split_whitespace().collect();
                if p.len() == 3 && p[0].contains('.') {
                    list.push(json!({ "name": p[0], "version": p[1], "from": Value::Null, "risk": update_risk(p[0]) }));
                }
            }
        }
    }
    assess(&mut list).await;
    Ok(json!({ "packages": list, "repo_changes": repo_changes, "reboot_required": reboot_required().await, "checked_at": util::now() }))
}

/// Free space on a mount point, in MB.
fn free_mb(path: &str) -> u64 {
    let c = std::ffi::CString::new(path).unwrap();
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return u64::MAX;
    }
    (st.f_bavail as u64).saturating_mul(st.f_frsize as u64) / (1024 * 1024)
}

/// The "major" part of a package version: "1:10.11.14-0ubuntu1" -> "10.11" for MariaDB/MySQL
/// (their series), the first number for the others.
fn series(name: &str, v: &str) -> String {
    let v = v.split_once(':').map(|x| x.1).unwrap_or(v);
    let nums: Vec<&str> = v.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).collect();
    let two = name.starts_with("mariadb") || name.starts_with("mysql") || name.starts_with("percona");
    if two { nums.iter().take(2).cloned().collect::<Vec<_>>().join(".") } else { nums.first().map(|x| x.to_string()).unwrap_or_default() }
}

/// Grades each update: "low", "risky" (needs the admin's password) or "blocked" (too
/// dangerous to do from the panel; the reason says why and what to do instead).
async fn assess(list: &mut [Value]) {
    let tight = free_mb("/") < 1024 || free_mb("/boot") < 150;
    for p in list.iter_mut() {
        let name = p["name"].as_str().unwrap_or("").to_string();
        let mut level = if p["risk"].is_null() { "low" } else { "risky" };
        let mut why: Option<String> = None;
        if let (Some(from), Some(to)) = (p["from"].as_str(), p["version"].as_str()) {
            let data = ["mariadb", "mysql", "percona", "postgresql", "mongodb", "redis", "valkey"].iter().any(|d| name.starts_with(d));
            if data && series(&name, from) != series(&name, to) && !series(&name, from).is_empty() {
                level = "blocked";
                why = Some(format!("A new major version ({} to {}) can change how its data is stored. Back up, then upgrade over SSH following its upgrade guide.", series(&name, from), series(&name, to)));
            }
        }
        if level == "risky" && matches!(family(), Family::Debian) {
            // What else would change: an update that removes packages is not one to click through.
            let (_, out) = run_code("apt-get", &["-s", "-o", "Debug::NoLocking=1", "install", "--only-upgrade", &name]).await;
            let removed: Vec<&str> = out.lines().filter_map(|l| l.strip_prefix("Remv ")).map(|l| l.split_whitespace().next().unwrap_or("")).collect();
            if !removed.is_empty() {
                level = "blocked";
                why = Some(format!("It would remove {}. Upgrade over SSH where you can see and answer each step.", removed.join(", ")));
            }
        }
        if tight && level != "low" {
            level = "blocked";
            why = Some("Less than 1 GB free on / (or 150 MB on /boot): an update could fail half-way. Free some space first.".into());
        }
        p["level"] = json!(level);
        p["blocked"] = json!(why);
    }
}

fn valid_package(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || b".+-_:~".contains(&c))
}

/// Installs only the given packages (the panel decides which, after the
/// admin confirmed any risky ones).
async fn updates_apply(packages: Vec<String>) -> Result<Value, String> {
    if packages.is_empty() {
        return Err("No updates selected".into());
    }
    if let Some(bad) = packages.iter().find(|p| !valid_package(p)) {
        return Err(format!("Invalid package name: {bad}"));
    }
    let names: Vec<&str> = packages.iter().map(String::as_str).collect();
    let (code, out) = match family() {
        Family::Debian => {
            let mut args = vec!["-y", "-o", "Dpkg::Options::=--force-confdef", "-o", "Dpkg::Options::=--force-confold", "install", "--only-upgrade"];
            args.extend(&names);
            run_code("apt-get", &args).await
        }
        Family::Rhel => {
            let mut args = vec!["-y", "upgrade"];
            args.extend(&names);
            run_code("dnf", &args).await
        }
    };
    if code != 0 {
        return Err(last_lines(&out, 8));
    }
    Ok(json!({ "log": last_lines(&out, 40), "reboot_required": reboot_required().await }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn port_ranges() {
        assert_eq!(super::port_ranges(&[22, 80, 443, 30000, 30001, 30002]), vec!["22", "80", "443", "30000-30002"]);
        assert_eq!(super::port_ranges(&[]), Vec::<String>::new());
    }

    use super::*;

    #[test]
    fn log_lines() {
        let l = r#"1.2.3.4 - - [02/Dec/2026:01:18:03 +0000] "GET /a b HTTP/1.1" 200 612 "-" "ua""#;
        assert_eq!(parse_log_line(l), Some(("2026-12".into(), 612)));
        assert_eq!(parse_log_line(r#"x - - [02/Dec/2026:01:18:03 +0000] "-" 400 0 "-" "-""#), Some(("2026-12".into(), 0)));
        assert_eq!(parse_log_line("garbage"), None);
    }

    #[test]
    fn risky_updates() {
        assert!(update_risk("linux-image-6.8.0-52-generic").is_some());
        assert!(update_risk("kernel-core.x86_64").is_some());
        assert!(update_risk("openssh-server").is_some());
        assert!(update_risk("libc6").is_some());
        assert!(update_risk("php8.3-fpm").is_some());
        assert!(update_risk("mariadb-server").is_some());
        assert!(update_risk("systemd-resolved").is_some());
        assert!(update_risk("docker-ce").is_some());
        assert!(update_risk("docker-ce-cli").is_none());
        assert!(update_risk("postgresql-client").is_none());
        assert!(update_risk("postgresql-client-16").is_none());
        assert!(update_risk("openssh-client").is_none());
        assert!(update_risk("curl").is_none());
        assert!(update_risk("libcurl4t64").is_none());
        assert!(update_risk("tzdata").is_none());
        assert!(update_risk("vim.x86_64").is_none());
        assert!(valid_package("libstdc++6"));
        assert!(!valid_package("-o"));
        assert_eq!(series("mariadb-server", "1:10.11.14-0ubuntu0.24.04.1"), "10.11");
        assert_eq!(series("mariadb-server", "1:11.4.2-1"), "11.4");
        assert_eq!(series("postgresql-16", "16.15-0ubuntu0.24.04.1"), "16");
    }
}

// ---------- panel settings ----------

async fn set_hostname(name: &str) -> Result<Value, String> {
    if !util::valid_hostname(name) {
        return Err("Invalid hostname".into());
    }
    run("hostnamectl", &["set-hostname", name]).await?;
    Ok(Value::Null)
}

async fn set_panel_port(port: u16) -> Result<Value, String> {
    if port < 1024 || ssh_ports().await.contains(&port) {
        return Err("Pick a port between 1024 and 65535 that SSH does not use".into());
    }
    if port != util::panel_port() && std::net::TcpListener::bind(("0.0.0.0", port)).is_err() {
        return Err("This port is already in use".into());
    }
    let mut lines: Vec<String> = std::fs::read_to_string(ENV_FILE)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim_start().starts_with("LP_PORT="))
        .map(String::from)
        .collect();
    lines.push(format!("LP_PORT={port}"));
    std::fs::write(ENV_FILE, lines.join("\n") + "\n").map_err(|e| e.to_string())?;
    // Keep the port reachable through ufw or firewalld when they are in charge.
    match other_firewall().await {
        Some("ufw") => {
            let _ = run("ufw", &["allow", &format!("{port}/tcp")]).await;
        }
        Some("firewalld") => {
            let _ = run("firewall-cmd", &["--permanent", &format!("--add-port={port}/tcp")]).await;
            let _ = run("firewall-cmd", &["--reload"]).await;
        }
        _ => {}
    }
    Ok(Value::Null)
}
