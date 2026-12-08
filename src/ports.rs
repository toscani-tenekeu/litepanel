//! Ports an addon needs: refused when another program holds them, opened in the
//! server's firewall (ufw or firewalld) once the addon is installed.

use serde_json::{Map, Value};
use tokio::process::Command;

pub struct Port {
    from: u16,
    to: u16,
    udp: bool,
}

/// "80/tcp" or "{first}-{last}/tcp", with names in braces taken from the addon's settings.
/// Anything else is ignored.
pub fn resolve(specs: &[String], settings: &Map<String, Value>) -> Vec<Port> {
    specs.iter().filter_map(|spec| {
        let mut s = spec.clone();
        for (k, v) in settings {
            let v = match v {
                Value::String(x) => x.clone(),
                Value::Number(n) => n.as_f64().map(|f| format!("{}", f as i64)).unwrap_or_default(),
                _ => continue,
            };
            s = s.replace(&format!("{{{k}}}"), &v);
        }
        let (range, proto) = s.split_once('/')?;
        let (from, to) = range.split_once('-').unwrap_or((range, range));
        let (from, to): (u16, u16) = (from.parse().ok()?, to.parse().ok()?);
        (from > 0 && from <= to && matches!(proto, "tcp" | "udp")).then_some(Port { from, to, udp: proto == "udp" })
    }).collect()
}

async fn output(prog: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(prog).args(args).env("LC_ALL", "C").output().await.ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The program of an "ss -p" line reachable from outside that listens on `port`.
fn holder(line: &str, port: u16) -> Option<String> {
    let local = line.split_whitespace().nth(3)?;
    let (addr, p) = local.rsplit_once(':')?;
    if p.parse::<u16>().ok()? != port || addr.starts_with("127.") || addr.starts_with("[::1]") {
        return None;
    }
    let name = line.split_once("((\"")?.1.split('"').next()?;
    // The resolver of a container or VM bridge only holds the bridge's address.
    if name == "dnsmasq" && !matches!(addr, "*" | "0.0.0.0" | "[::]") {
        return None;
    }
    Some(name.to_string())
}

/// Fails with a readable message when a single port is taken by a program the addon does not expect.
pub async fn check_free(ports: &[Port], owners: &[String]) -> Result<(), String> {
    for p in ports.iter().filter(|p| p.from == p.to) {
        let flags = if p.udp { "-Hlunp" } else { "-Hltnp" };
        let Some(list) = output("ss", &[flags]).await else { return Ok(()) };
        if let Some(name) = list.lines().filter_map(|l| holder(l, p.from)).find(|n| !owners.contains(n)) {
            return Err(format!(
                "Port {} is already used by \"{name}\". Stop and disable that program (or use an empty server), then install again.",
                p.from
            ));
        }
    }
    Ok(())
}

/// Opens the ports in an active ufw or firewalld. Returns lines for the install log.
pub async fn open(ports: &[Port]) -> String {
    if ports.is_empty() {
        return String::new();
    }
    let ufw = output("ufw", &["status"]).await.is_some_and(|s| s.contains("Status: active"));
    let firewalld = !ufw && output("systemctl", &["is-active", "firewalld"]).await.is_some();
    if !ufw && !firewalld {
        return String::new();
    }
    let mut log = String::new();
    for p in ports {
        let proto = if p.udp { "udp" } else { "tcp" };
        let sep = if ufw { ':' } else { '-' };
        let range = if p.from == p.to { p.from.to_string() } else { format!("{}{sep}{}", p.from, p.to) };
        let spec = format!("{range}/{proto}");
        let ok = if ufw {
            output("ufw", &["allow", &spec]).await.is_some()
        } else {
            output("firewall-cmd", &["--permanent", &format!("--add-port={spec}")]).await.is_some()
        };
        log.push_str(&format!("\n{} port {spec} in the firewall.", if ok { "Opened" } else { "Could not open" }));
    }
    if firewalld {
        let _ = output("firewall-cmd", &["--reload"]).await;
    }
    log
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_and_holders() {
        let mut s = Map::new();
        s.insert("first".into(), Value::from(30000));
        let r = resolve(&["80/tcp".into(), "{first}-30099/tcp".into(), "x/tcp".into(), "9-1/udp".into()], &s);
        assert_eq!(r.len(), 2);
        assert_eq!((r[1].from, r[1].to), (30000, 30099));
        let line = r#"LISTEN 0 511 *:80 *:* users:(("apache2",pid=1,fd=4))"#;
        assert_eq!(holder(line, 80).as_deref(), Some("apache2"));
        let local = r#"UNCONN 0 0 127.0.0.53%lo:53 0.0.0.0:* users:(("systemd-resolve",pid=2,fd=3))"#;
        assert_eq!(holder(local, 53), None);
        let bridge = r#"UNCONN 0 0 10.10.0.1:53 0.0.0.0:* users:(("dnsmasq",pid=3,fd=3))"#;
        assert_eq!(holder(bridge, 53), None);
    }
}
