//! Small helpers shared by the panel, the agent and the CLI.

use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("no OS randomness");
    b
}

pub fn hex(bytes: &[u8]) -> String {
    const H: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(H[(b >> 4) as usize] as char);
        s.push(H[(b & 15) as usize] as char);
    }
    s
}

pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex(&Sha256::digest(data))
}

/// Shortest password the panel ever generates, whatever a caller asks for.
pub const MIN_GENERATED_PASSWORD: usize = 24;

/// A random password: easy-to-read letters and digits plus symbols that are safe to paste in a
/// shell, a URL or a config file. It always holds a lowercase and an uppercase letter, a digit and
/// a symbol, and is never shorter than MIN_GENERATED_PASSWORD.
pub fn random_password(len: usize) -> String {
    const LOWER: &[u8] = b"abcdefghijkmnpqrstuvwxyz";
    const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    const DIGIT: &[u8] = b"23456789";
    const SYMBOL: &[u8] = b"!#%+-=@^_~";
    const ALL: &[u8] = b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789!#%+-=@^_~";
    let len = len.max(MIN_GENERATED_PASSWORD);
    // One uniform pick from a set (rejection sampling keeps the distribution even).
    fn pick(set: &[u8]) -> u8 {
        loop {
            for b in random_bytes::<32>() {
                if (b as usize) < 256 - 256 % set.len() {
                    return set[b as usize % set.len()];
                }
            }
        }
    }
    let mut out: Vec<u8> = vec![pick(LOWER), pick(UPPER), pick(DIGIT), pick(SYMBOL)];
    while out.len() < len {
        out.push(pick(ALL));
    }
    // Shuffle so the guaranteed classes are not always first (Fisher-Yates).
    for i in (1..out.len()).rev() {
        let j = loop {
            let b = random_bytes::<1>()[0] as usize;
            if b < 256 - 256 % (i + 1) {
                break b % (i + 1);
            }
        };
        out.swap(i, j);
    }
    String::from_utf8(out).unwrap_or_default()
}

const RESERVED: &[&str] = &[
    "root", "admin", "administrator", "litepanel", "daemon", "bin", "sys", "sync", "games", "man",
    "lp", "mail", "news", "uucp", "proxy", "www", "www-data", "backup", "list", "irc", "nobody",
    "systemd", "sshd", "postfix", "dovecot", "mysql", "postgres", "redis", "nginx", "apache",
    "httpd", "ftp", "named", "bind", "ubuntu", "debian", "rocky", "alma", "cloud", "test", "user",
    "reseller", "support", "operator", "adm", "wheel", "sudo", "staff", "polkitd", "chrony",
];

/// Usernames become Linux account names, so keep them short and plain.
pub fn valid_username(name: &str) -> bool {
    let b = name.as_bytes();
    (3..=16).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && !RESERVED.contains(&name)
}

pub fn valid_domain(name: &str) -> bool {
    if name.len() > 253 || !name.contains('.') {
        return false;
    }
    name.split('.').all(|l| {
        let b = l.as_bytes();
        !b.is_empty()
            && b.len() <= 63
            && b[0] != b'-'
            && b[b.len() - 1] != b'-'
            && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
    }) && !name.rsplit('.').next().unwrap_or("").bytes().all(|c| c.is_ascii_digit())
}

pub fn valid_hostname(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 253
        && name.split('.').all(|l| {
            let b = l.as_bytes();
            !b.is_empty()
                && b.len() <= 63
                && b[0] != b'-'
                && b[b.len() - 1] != b'-'
                && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'-')
        })
}

pub fn valid_unit(name: &str) -> bool {
    name.len() <= 100
        && name.ends_with(".service")
        && name.len() > 8
        && !name.starts_with('-')
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || b"@._-:".contains(&c))
}

pub fn valid_ip(s: &str) -> bool {
    // Plain address or CIDR range.
    let (addr, mask) = match s.split_once('/') {
        Some((a, m)) => (a, Some(m)),
        None => (s, None),
    };
    match addr.parse::<std::net::IpAddr>() {
        Ok(ip) => match mask {
            None => true,
            Some(m) => match m.parse::<u8>() {
                Ok(m) => m <= if ip.is_ipv4() { 32 } else { 128 },
                Err(_) => false,
            },
        },
        Err(_) => false,
    }
}

/// Reads KEY=VALUE lines (the systemd EnvironmentFile format).
pub fn read_env_file(path: &str) -> Vec<(String, String)> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.starts_with('#') {
                return None;
            }
            let (k, v) = l.split_once('=')?;
            Some((k.trim().to_string(), v.trim().trim_matches('"').to_string()))
        })
        .collect()
}

pub const ENV_FILE: &str = "/etc/litepanel/litepanel.env";
pub const AGENT_SOCK: &str = "/run/litepanel/agent.sock";
pub const DEFAULT_PORT: u16 = 8899;

pub fn panel_port() -> u16 {
    read_env_file(ENV_FILE)
        .into_iter()
        .find(|(k, _)| k == "LP_PORT")
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(DEFAULT_PORT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validators() {
        assert!(valid_username("alice1"));
        assert!(!valid_username("root"));
        assert!(!valid_username("Al"));
        assert!(!valid_username("1abc"));
        assert!(valid_domain("example.com"));
        assert!(valid_domain("a-b.example.co.uk"));
        assert!(!valid_domain("-a.com"));
        assert!(!valid_domain("localhost"));
        assert!(!valid_domain("1.2.3.4"));
        assert!(valid_unit("nginx.service"));
        assert!(!valid_unit("../x.service"));
        assert!(valid_ip("10.0.0.0/8"));
        assert!(valid_ip("2001:db8::1"));
        assert!(!valid_ip("10.0.0.0/33"));
        assert_eq!(random_password(30).len(), 30);
        // Never shorter than the minimum, and always every class of character.
        for _ in 0..50 {
            let p = random_password(8);
            assert_eq!(p.len(), MIN_GENERATED_PASSWORD);
            assert!(p.bytes().any(|b| b.is_ascii_lowercase()));
            assert!(p.bytes().any(|b| b.is_ascii_uppercase()));
            assert!(p.bytes().any(|b| b.is_ascii_digit()));
            assert!(p.bytes().any(|b| b"!#%+-=@^_~".contains(&b)));
        }
    }
}

/// Kills a whole process group when dropped (a script and everything it started),
/// unless disarmed: an operation that was stopped leaves nothing running behind.
pub struct KillGroup(Option<i32>);

impl KillGroup {
    pub fn new(pid: Option<u32>) -> Self {
        KillGroup(pid.map(|p| p as i32).filter(|p| *p > 1))
    }
    pub fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for KillGroup {
    fn drop(&mut self) {
        if let Some(pg) = self.0 {
            unsafe { libc::kill(-pg, libc::SIGTERM) };
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(3));
                unsafe { libc::kill(-pg, libc::SIGKILL) };
            });
        }
    }
}
