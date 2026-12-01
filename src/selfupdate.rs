//! Updating litePanel itself, from the admin page: check the latest release, update to it,
//! or go back to one of the two versions kept before. Runs in the agent (root).

use serde_json::{json, Value};

const REPO: &str = "toscani-tenekeu/litepanel";
const VERSIONS: &str = "/usr/local/lib/litepanel/versions";
const BIN: &str = "/usr/local/bin/litepanel";
const KEEP: usize = 2;

fn valid_version(v: &str) -> bool {
    let v = v.strip_prefix('v').unwrap_or(v);
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.len() <= 5 && p.bytes().all(|c| c.is_ascii_digit()))
}

fn parse(v: &str) -> (u32, u32, u32) {
    let v = v.strip_prefix('v').unwrap_or(v);
    let mut it = v.split('.').map(|x| x.parse::<u32>().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0))
}

async fn curl(args: &[&str]) -> Result<Vec<u8>, String> {
    let o = tokio::process::Command::new("curl")
        .args(["-fsSL", "--proto", "=https", "--max-time", "300"])
        .args(args)
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err(format!("Download failed: {}", String::from_utf8_lossy(&o.stderr).trim()));
    }
    Ok(o.stdout)
}

/// Versions kept for a rollback, newest first.
fn kept() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(VERSIONS)
        .map(|rd| rd.flatten().filter_map(|e| e.file_name().to_str().map(String::from)).filter(|n| valid_version(n)).collect())
        .unwrap_or_default();
    v.sort_by_key(|x| std::cmp::Reverse(parse(x)));
    v
}

/// Keeps the current binary as a rollback target, and only the newest KEEP of them.
fn keep_current() -> Result<(), String> {
    std::fs::create_dir_all(VERSIONS).map_err(|e| e.to_string())?;
    let cur = crate::panel::VERSION;
    std::fs::copy(BIN, format!("{VERSIONS}/{cur}")).map_err(|e| e.to_string())?;
    for old in kept().into_iter().skip(KEEP) {
        let _ = std::fs::remove_file(format!("{VERSIONS}/{old}"));
    }
    Ok(())
}

pub async fn versions() -> Result<Value, String> {
    let latest = match curl(&[&format!("https://api.github.com/repos/{REPO}/releases/latest")]).await {
        Ok(b) => serde_json::from_slice::<Value>(&b).ok().and_then(|v| v["tag_name"].as_str().map(|s| s.trim_start_matches('v').to_string())),
        Err(_) => None,
    };
    let cur = crate::panel::VERSION;
    let newer = latest.as_deref().map(|l| parse(l) > parse(cur)).unwrap_or(false);
    let major = latest.as_deref().map(|l| parse(l).0 != parse(cur).0).unwrap_or(false);
    Ok(json!({ "current": cur, "latest": latest, "newer": newer, "major": major, "rollback": kept().into_iter().filter(|v| v != cur).collect::<Vec<_>>() }))
}

/// Runs the switch outside the agent (it restarts the agent and the panel).
async fn detach(script: &str) -> Result<(), String> {
    let unit = format!("litepanel-switch-{}", crate::util::now());
    let o = tokio::process::Command::new("systemd-run")
        .args(["--unit", &unit, "--collect", "--quiet", "/bin/bash", "-c", script])
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err(String::from_utf8_lossy(&o.stderr).trim().to_string());
    }
    Ok(())
}

pub async fn update(version: &str) -> Result<Value, String> {
    let v = version.trim_start_matches('v');
    if !valid_version(v) {
        return Err("Invalid version".into());
    }
    if parse(v) <= parse(crate::panel::VERSION) {
        return Err(format!("litePanel {} is already this version or newer. Use a rollback to go back.", crate::panel::VERSION));
    }
    let base = format!("https://github.com/{REPO}/releases/download/v{v}");
    let bin = curl(&[&format!("{base}/litepanel-x86_64-linux")]).await?;
    let sum = String::from_utf8_lossy(&curl(&[&format!("{base}/litepanel-x86_64-linux.sha256")]).await?).split_whitespace().next().unwrap_or("").to_string();
    use sha2::Digest;
    if sum.len() != 64 || crate::util::hex(&sha2::Sha256::digest(&bin)) != sum.to_lowercase() {
        return Err("The download did not match its checksum. Nothing was changed.".into());
    }
    let installer = curl(&[&format!("{base}/install.sh")]).await?;
    std::fs::create_dir_all(VERSIONS).map_err(|e| e.to_string())?;
    let new = format!("{VERSIONS}/.new");
    let inst = format!("{VERSIONS}/.install.sh");
    std::fs::write(&new, &bin).map_err(|e| e.to_string())?;
    std::fs::write(&inst, &installer).map_err(|e| e.to_string())?;
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755));
    }
    // The new binary must run and say it is that version.
    let o = tokio::process::Command::new(&new).arg("version").output().await.map_err(|e| e.to_string())?;
    if !String::from_utf8_lossy(&o.stdout).contains(v) {
        return Err("The downloaded binary did not start. Nothing was changed.".into());
    }
    keep_current()?;
    detach(&format!("sleep 1; LP_BINARY={new} bash {inst} >/var/log/litepanel-update.log 2>&1; rm -f {new} {inst}")).await?;
    Ok(json!({ "from": crate::panel::VERSION, "to": v }))
}

pub async fn rollback(version: &str) -> Result<Value, String> {
    let v = version.trim_start_matches('v');
    if !valid_version(v) || !kept().iter().any(|k| k == v) {
        return Err("This version is not kept for a rollback".into());
    }
    if v == crate::panel::VERSION {
        return Err("This is the version running now".into());
    }
    let src = format!("{VERSIONS}/{v}");
    let o = tokio::process::Command::new(&src).arg("version").output().await.map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err("That version's binary does not start".into());
    }
    keep_current()?;
    detach(&format!("sleep 1; install -m 755 {src} {BIN} && systemctl restart litepanel-agent litepanel")).await?;
    Ok(json!({ "from": crate::panel::VERSION, "to": v }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions() {
        assert!(valid_version("0.13.0") && valid_version("v1.2.3"));
        assert!(!valid_version("1.2") && !valid_version("1.2.3;rm") && !valid_version("../x"));
        assert!(parse("0.13.0") > parse("0.12.9") && parse("1.0.0") > parse("0.99.99"));
    }
}
