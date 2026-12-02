//! Web terminal, in the agent. A shell runs on a pseudo-terminal: as a hosting account
//! (with its limits), inside one of its VPS containers, or as root for the admin.
//!
//! After the TermOpen line the agent answers `{"ok":true}` and the connection carries the
//! session: from the panel, frames of [kind u8][length u16 BE][data] (0 = keystrokes,
//! 1 = window size as cols u16, rows u16); to the panel, the terminal's raw output.

use std::io::{Read, Write};
use std::os::fd::{FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};

/// A session ends after this long, whatever happens.
const MAX_SESSION: Duration = Duration::from_secs(8 * 3600);
const PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

struct Shell {
    prog: String,
    args: Vec<String>,
    env: Vec<(String, String)>,
    cwd: String,
}

fn passwd(name: &str) -> Option<(u32, u32, String)> {
    let c = std::ffi::CString::new(name).ok()?;
    let p = unsafe { libc::getpwnam(c.as_ptr()) };
    if p.is_null() {
        return None;
    }
    let home = unsafe { std::ffi::CStr::from_ptr((*p).pw_dir) }.to_string_lossy().into_owned();
    Some(unsafe { ((*p).pw_uid, (*p).pw_gid, home) })
}

/// The PATH an addon wrote for this account in /etc/litepanel/path/<user> (one line), or None.
/// Trusted only when the file is a regular root-owned file that neither the account nor anyone else can write.
fn account_path(user: &str) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let dir = std::path::Path::new("/etc/litepanel/path");
    let file = dir.join(user);
    for p in [dir, file.as_path()] {
        let m = std::fs::symlink_metadata(p).ok()?;
        if m.uid() != 0 || m.mode() & 0o022 != 0 {
            return None;
        }
        if p == file.as_path() && !m.is_file() {
            return None;
        }
    }
    let text = std::fs::read_to_string(&file).ok()?;
    let line = text.lines().next()?.trim();
    let ok = !line.is_empty() && line.len() < 2000 && line.split(':').all(|d| d.starts_with('/') && !d.contains("..") && d.bytes().all(|c| c.is_ascii_alphanumeric() || b"/._-+".contains(&c)));
    ok.then(|| line.to_string())
}

async fn shell(kind: &str, user: &str, vps: &str) -> Result<Shell, String> {
    let term = ("TERM".to_string(), "xterm-256color".to_string());
    let lang = ("LANG".to_string(), "C.UTF-8".to_string());
    match kind {
        "root" => Ok(Shell {
            prog: "/bin/bash".into(),
            args: vec!["-l".into()],
            env: vec![term, lang, ("HOME".into(), "/root".into()), ("USER".into(), "root".into()), ("PATH".into(), PATH.into())],
            cwd: "/root".into(),
        }),
        "user" => {
            crate::agent::managed(user).await?;
            let (uid, gid, home) = passwd(user).ok_or("No such system user")?;
            if uid == 0 {
                return Err("Refusing to act as root".into());
            }
            let mut path = "/usr/local/bin:/usr/bin:/bin".to_string();
            let mut env = vec![term, lang, ("HOME".into(), home.clone()), ("USER".into(), user.into()), ("LOGNAME".into(), user.into()), ("SHELL".into(), "/bin/bash".into())];
            if let Some(extra) = account_path(user) {
                // Some distros' /etc/profile resets PATH: put the account's folders back before the first prompt.
                let first = extra.split(':').next().unwrap_or("").to_string();
                env.push(("LP_PATH_PREFIX".into(), extra.clone()));
                env.push(("PROMPT_COMMAND".into(), format!("case \":$PATH:\" in *\":{first}:\"*) ;; *) PATH=\"$LP_PATH_PREFIX:$PATH\" ;; esac; unset PROMPT_COMMAND")));
                path = format!("{extra}:{path}");
            }
            env.push(("PATH".into(), path));
            Ok(Shell {
                prog: "setpriv".into(),
                args: vec!["--reuid".into(), uid.to_string(), "--regid".into(), gid.to_string(), "--init-groups".into(), "--".into(), "/bin/bash".into(), "-l".into()],
                env,
                cwd: home,
            })
        }
        "vps" => {
            crate::agent::managed(user).await?;
            if vps.is_empty() || vps.len() > 63 || !vps.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-') {
                return Err("Invalid server name".into());
            }
            let o = tokio::process::Command::new("incus").args(["config", "get", vps, "user.litepanel.owner"]).output().await.map_err(|e| e.to_string())?;
            if String::from_utf8_lossy(&o.stdout).trim() != user {
                return Err("This server is not yours".into());
            }
            Ok(Shell {
                prog: "incus".into(),
                args: vec![
                    "exec".into(), vps.into(), "--force-interactive".into(), "--env".into(), "TERM=xterm-256color".into(), "--".into(),
                    "/bin/sh".into(), "-c".into(), "cd /root 2>/dev/null; if command -v bash >/dev/null; then exec bash -l; else exec sh -l; fi".into(),
                ],
                env: vec![term, lang, ("HOME".into(), "/root".into()), ("PATH".into(), PATH.into())],
                cwd: "/".into(),
            })
        }
        _ => Err("Unknown terminal".into()),
    }
}

fn set_size(fd: i32, cols: u16, rows: u16) {
    let ws = libc::winsize { ws_row: rows.clamp(2, 500), ws_col: cols.clamp(10, 1000), ws_xpixel: 0, ws_ypixel: 0 };
    unsafe { libc::ioctl(fd, libc::TIOCSWINSZ, &ws) };
}

pub async fn serve(kind: &str, user: &str, vps: &str, cols: u16, rows: u16, mut rd: OwnedReadHalf, mut wr: OwnedWriteHalf) -> Result<(), String> {
    let sh = match shell(kind, user, vps).await {
        Ok(s) => s,
        Err(e) => {
            let _ = wr.write_all(format!("{}\n", serde_json::json!({ "ok": false, "error": e })).as_bytes()).await;
            return Err(e);
        }
    };
    let (mut master, mut slave) = (-1, -1);
    if unsafe { libc::openpty(&mut master, &mut slave, std::ptr::null_mut(), std::ptr::null(), std::ptr::null()) } != 0 {
        return Err("Could not open a terminal".into());
    }
    unsafe { libc::fcntl(master, libc::F_SETFD, libc::FD_CLOEXEC) };
    set_size(master, cols, rows);
    let slave_fd = unsafe { OwnedFd::from_raw_fd(slave) };
    let mut cmd = std::process::Command::new(&sh.prog);
    cmd.args(&sh.args).env_clear().envs(sh.env.iter().map(|(k, v)| (k, v))).current_dir(&sh.cwd);
    cmd.stdin(Stdio::from(slave_fd.try_clone().map_err(|e| e.to_string())?));
    cmd.stdout(Stdio::from(slave_fd.try_clone().map_err(|e| e.to_string())?));
    cmd.stderr(Stdio::from(slave_fd));
    unsafe {
        cmd.pre_exec(|| {
            // Its own session, with the terminal as the controlling one.
            if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = cmd.spawn().map_err(|e| format!("{}: {e}", sh.prog))?;
    drop(cmd);
    let pid = child.id() as i32;
    wr.write_all(b"{\"ok\":true}\n").await.map_err(|e| e.to_string())?;

    let mfile = unsafe { std::fs::File::from_raw_fd(master) };
    let mut mread = mfile.try_clone().map_err(|e| e.to_string())?;
    let mut mwrite = mfile;
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(64);
    std::thread::spawn(move || {
        let mut buf = [0u8; 16384];
        loop {
            match mread.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if tx.blocking_send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    let mut out = tokio::spawn(async move {
        while let Some(b) = rx.recv().await {
            if wr.write_all(&b).await.is_err() {
                break;
            }
        }
    });

    let input = async {
        loop {
            let mut head = [0u8; 3];
            if rd.read_exact(&mut head).await.is_err() {
                break;
            }
            let len = u16::from_be_bytes([head[1], head[2]]) as usize;
            let mut data = vec![0u8; len];
            if rd.read_exact(&mut data).await.is_err() {
                break;
            }
            match head[0] {
                0 => {
                    if mwrite.write_all(&data).is_err() {
                        break;
                    }
                }
                1 if len == 4 => set_size(master, u16::from_be_bytes([data[0], data[1]]), u16::from_be_bytes([data[2], data[3]])),
                _ => {}
            }
        }
    };
    tokio::select! {
        _ = input => {}
        _ = &mut out => {}
        _ = tokio::time::sleep(MAX_SESSION) => {}
    }
    // The browser left or the shell ended: end everything it started.
    unsafe { libc::kill(-pid, libc::SIGHUP) };
    tokio::time::sleep(Duration::from_millis(300)).await;
    unsafe { libc::kill(-pid, libc::SIGKILL) };
    let _ = child.kill();
    let _ = tokio::task::spawn_blocking(move || child.wait()).await;
    out.abort();
    Ok(())
}
