//! Setting litePanel up on a server, and taking it off again. install.sh only downloads
//! and checks the binary, then runs `litepanel install`; uninstall.sh runs
//! `litepanel uninstall`. `litepanel quota-setup` runs at every boot (litepanel-quota.service).
//!
//! Options of `install` (environment):
//!   LP_PORT=8899        panel port (when not given and busy, the next free one is used)
//!   LP_YES=1            do not ask for confirmation on a server that already runs services
//!   LP_HTTP=1           serve plain HTTP (only behind your own HTTPS proxy)
//!   LP_FORCE=1          install even when another control panel is found
//!   LP_NO_WIZARD=1      skip the setup wizard: create the admin now and print its password
//!   LP_ADMIN_USER=name  same, with this admin username (default "admin")

use std::io::{BufRead, IsTerminal, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::util::ENV_FILE;

const BIN: &str = "/usr/local/bin/litepanel";
const LIB: &str = "/usr/local/lib/litepanel";
const UNITS: &str = "/etc/systemd/system";
const UNIT_NAMES: [&str; 4] = ["litepanel.service", "litepanel-agent.service", "litepanel-firewall.service", "litepanel-quota.service"];

const AGENT_UNIT: &str = "[Unit]
Description=litePanel agent (root operations)
After=network.target

[Service]
ExecStart=/usr/local/bin/litepanel agent
Restart=always
RestartSec=2
RuntimeDirectory=litepanel
RuntimeDirectoryMode=0750
RuntimeDirectoryPreserve=yes

[Install]
WantedBy=multi-user.target
";

const PANEL_UNIT: &str = "[Unit]
Description=litePanel web panel
After=network-online.target litepanel-agent.service
Wants=network-online.target litepanel-agent.service

[Service]
User=litepanel
Group=litepanel
EnvironmentFile=/etc/litepanel/litepanel.env
ExecStart=/usr/local/bin/litepanel panel
Restart=always
RestartSec=2
AmbientCapabilities=CAP_NET_BIND_SERVICE
CapabilityBoundingSet=CAP_NET_BIND_SERVICE
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectControlGroups=yes
RestrictSUIDSGID=yes
LockPersonality=yes
ReadWritePaths=/var/lib/litepanel /run/litepanel

[Install]
WantedBy=multi-user.target
";

// Turned on in the background (it may install the kernel's quota module) and checked
// again at every boot, so package disk limits are enforced.
const QUOTA_UNIT: &str = "[Unit]
Description=litePanel disk quotas
After=local-fs.target network-online.target
Wants=network-online.target

[Service]
Type=oneshot
ExecStart=/usr/local/bin/litepanel quota-setup
TimeoutStartSec=900
# It may install a kernel module package (and rebuild the initramfs): stay out of the way.
Nice=19
CPUSchedulingPolicy=idle
IOSchedulingClass=idle

[Install]
WantedBy=multi-user.target
";

fn say(m: &str) {
    println!("\x1b[1;34m==>\x1b[0m {m}");
}

fn warn(m: &str) {
    eprintln!("\x1b[1;33mwarning:\x1b[0m {m}");
}

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

/// Runs a command quietly; true when it succeeded.
fn run(cmd: &str, args: &[&str]) -> bool {
    Command::new(cmd).args(args).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

/// Runs a command and returns its standard output when it succeeded.
fn output(cmd: &str, args: &[&str]) -> Option<String> {
    let o = Command::new(cmd).args(args).stderr(Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

fn has(cmd: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
        .unwrap_or(false)
}

fn is_root() -> bool {
    // SAFETY: geteuid has no preconditions and cannot fail.
    unsafe { libc::geteuid() == 0 }
}

/// The id of a user or group, from /etc/passwd or /etc/group.
fn lookup(file: &str, name: &str) -> Option<u32> {
    std::fs::read_to_string(file).ok()?.lines().find_map(|l| {
        let mut f = l.split(':');
        (f.next() == Some(name)).then(|| f.nth(1)?.parse().ok()).flatten()
    })
}

fn group_members(name: &str) -> Vec<String> {
    std::fs::read_to_string("/etc/group")
        .unwrap_or_default()
        .lines()
        .find(|l| l.split(':').next() == Some(name))
        .and_then(|l| l.split(':').nth(3))
        .map(|m| m.split(',').filter(|u| !u.is_empty()).map(String::from).collect())
        .unwrap_or_default()
}

/// Creates a folder (or fixes an existing one) with this mode and owner.
fn dir(path: &str, mode: u32, user: &str, group: &str) -> Result<(), String> {
    std::fs::create_dir_all(path).map_err(|e| format!("{path}: {e}"))?;
    own(path, mode, user, group)
}

fn own(path: &str, mode: u32, user: &str, group: &str) -> Result<(), String> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).map_err(|e| format!("{path}: {e}"))?;
    let uid = lookup("/etc/passwd", user).ok_or(format!("no user {user}"))?;
    let gid = lookup("/etc/group", group).ok_or(format!("no group {group}"))?;
    std::os::unix::fs::chown(path, Some(uid), Some(gid)).map_err(|e| format!("{path}: {e}"))
}

fn write(path: &str, body: &str, mode: u32) -> Result<(), String> {
    std::fs::write(path, body).map_err(|e| format!("{path}: {e}"))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).map_err(|e| format!("{path}: {e}"))
}

fn os_release() -> Result<Vec<(String, String)>, String> {
    if !Path::new("/etc/os-release").exists() {
        return Err("cannot read /etc/os-release.".into());
    }
    Ok(crate::util::read_env_file("/etc/os-release"))
}

fn get<'a>(kv: &'a [(String, String)], k: &str) -> &'a str {
    kv.iter().find(|(x, _)| x == k).map(|(_, v)| v.as_str()).unwrap_or("")
}

enum Family {
    Debian,
    Rhel,
}

/// Supported systems: Ubuntu 24.04+ (22.04 with a warning), Debian 12+, and
/// AlmaLinux, Rocky Linux or CentOS Stream 9+.
fn check_os(os: &[(String, String)]) -> Result<Family, String> {
    let (id, ver, name, pretty) = (get(os, "ID"), get(os, "VERSION_ID"), get(os, "NAME"), get(os, "PRETTY_NAME"));
    let major: u32 = ver.split('.').next().and_then(|m| m.parse().ok()).unwrap_or(0);
    match id {
        "ubuntu" => {
            if ver == "22.04" {
                warn("Ubuntu 22.04 works, but 24.04 LTS or newer is recommended.");
            } else if ver != "24.04" && ver != "24.10" && major < 25 {
                return Err(format!("Ubuntu {ver} is not supported. Use 24.04 LTS or newer."));
            }
            Ok(Family::Debian)
        }
        "debian" if major >= 12 => Ok(Family::Debian),
        "debian" => Err(format!("Debian {ver} is not supported. Use Debian 12 or 13.")),
        // centos: CentOS Stream (the old CentOS Linux 7/8 stops at the version check).
        "almalinux" | "rocky" | "centos" if major >= 9 => Ok(Family::Rhel),
        "almalinux" | "rocky" | "centos" => Err(format!("{name} {ver} is not supported. Use version 9 or 10.")),
        _ => Err(format!(
            "{pretty} is not supported. Use Ubuntu 24.04+, Debian 12/13, AlmaLinux 9/10, Rocky Linux 9/10 or CentOS Stream 9/10."
        )),
    }
}

fn port_busy(port: u16) -> bool {
    // Fails for a listener on any address, IPv6 dual-stack ones included.
    std::net::TcpListener::bind(("0.0.0.0", port)).is_err()
}

fn free_mb(path: &str) -> u64 {
    let c = std::ffi::CString::new(path).unwrap_or_default();
    // SAFETY: statvfs fills the struct it is given; c is a valid C string.
    unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(c.as_ptr(), &mut s) != 0 {
            return 0;
        }
        s.f_bavail as u64 * s.f_frsize as u64 / (1024 * 1024)
    }
}

fn ram_mb() -> u64 {
    std::fs::read_to_string("/proc/meminfo")
        .unwrap_or_default()
        .lines()
        .find_map(|l| l.strip_prefix("MemTotal:")?.split_whitespace().next()?.parse::<u64>().ok())
        .unwrap_or(0)
        / 1024
}

/// Asks on the terminal. With "curl | bash" standard input is the script, so the answer
/// comes from /dev/tty. None when nobody can answer.
fn ask(question: &str) -> Option<bool> {
    if !std::io::stdout().is_terminal() {
        return None;
    }
    let tty = std::fs::File::open("/dev/tty").ok()?;
    eprint!("{question} [y/N] ");
    let _ = std::io::stderr().flush();
    let mut answer = String::new();
    let _ = std::io::BufReader::new(tty).read_line(&mut answer);
    Some(matches!(answer.trim(), "y" | "Y" | "yes" | "o" | "O" | "oui"))
}

/// Checks before anything is changed, on a first install. Returns the port to use.
fn first_install_checks(mut port: u16) -> Result<u16, String> {
    for d in ["/usr/local/cpanel", "/usr/local/directadmin", "/usr/local/psa", "/usr/local/hestia", "/usr/local/vesta", "/usr/local/CyberCP", "/www/server/panel"] {
        if !Path::new(d).is_dir() {
            continue;
        }
        if env("LP_FORCE").is_none() {
            return Err(format!(
                "another control panel is installed ({d}). Two panels break each other: use an empty server (or LP_FORCE=1 at your own risk)."
            ));
        }
        warn(&format!("another control panel is installed ({d})."));
    }

    let disk = free_mb("/usr");
    if disk < 500 {
        return Err(format!("less than 500 MB of free disk space ({disk} MB). Free some space first."));
    }
    let ram = ram_mb();
    if ram < 450 {
        warn(&format!("only {ram} MB of memory: 512 MB or more is recommended."));
    }

    let found: Vec<&str> = [
        "nginx", "apache2", "httpd", "lighttpd", "caddy", "mariadb", "mysqld", "mysql", "postgresql", "postfix", "exim4", "dovecot", "named", "bind9", "docker",
    ]
    .into_iter()
    .filter(|s| run("systemctl", &["is-active", "--quiet", s]))
    .collect();
    if !found.is_empty() {
        warn(&format!("this server already runs: {}", found.join(" ")));
        eprintln!("    An empty server is recommended. Nothing listed above is changed unless you later");
        eprintln!("    install or adopt the matching addon in litePanel.");
        if env("LP_YES").is_none() && env("LP_NO_WIZARD").is_none() && ask("    Continue anyway?") == Some(false) {
            return Err("stopped. Nothing was changed.".into());
        }
    }

    if port_busy(port) {
        if env("LP_PORT").is_some() {
            return Err(format!("port {port} is already used by another program. Choose another LP_PORT."));
        }
        let free = (8900..=8920).find(|p| !port_busy(*p)).ok_or("ports 8899 to 8920 are all used. Choose a free one with LP_PORT.")?;
        warn(&format!("port {port} is already used: the panel will use port {free}."));
        port = free;
    }
    Ok(port)
}

/// apt-get, waiting for the package manager: a new server often runs its own updates
/// right after boot.
fn apt(args: &[&str]) -> Result<(), String> {
    let mut err = String::new();
    for i in 0..60 {
        let o = Command::new("apt-get")
            .args(["-o", "DPkg::Lock::Timeout=600"])
            .args(args)
            .env("DEBIAN_FRONTEND", "noninteractive")
            .stdout(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        if o.status.success() {
            return Ok(());
        }
        err = String::from_utf8_lossy(&o.stderr).into_owned();
        if !err.contains("Could not get lock") && !err.contains("Unable to acquire") {
            break;
        }
        if i == 0 {
            say("Waiting for another package installation to finish");
        }
        std::thread::sleep(Duration::from_secs(10));
    }
    Err(err.trim().to_string())
}

/// Installs system packages with apt or dnf.
fn packages(family: &Family, names: &[&str]) -> Result<(), String> {
    match family {
        Family::Debian => {
            if let Err(e) = apt(&["update", "-qq"]) {
                warn(&format!("the package lists could not be refreshed. {e}"));
            }
            apt(&[&["install", "-y", "-qq"][..], names].concat())
        }
        Family::Rhel => {
            run("dnf", &[&["install", "-y", "-q"][..], names].concat()).then_some(()).ok_or_else(|| "dnf failed".to_string())
        }
    }
}

/// Copies this binary to /usr/local/bin. A rename, so a running copy is never overwritten.
fn place_binary() -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    if me == Path::new(BIN) {
        return Ok(());
    }
    let tmp = format!("{BIN}.new");
    std::fs::copy(&me, &tmp).map_err(|e| format!("{tmp}: {e}"))?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, BIN).map_err(|e| format!("{BIN}: {e}"))
}

fn users_and_folders(port: u16) -> Result<u16, String> {
    if lookup("/etc/group", "litepanel").is_none() && !run("groupadd", &["--system", "litepanel"]) {
        return Err("could not create the litepanel group.".into());
    }
    if lookup("/etc/passwd", "litepanel").is_none()
        && !run(
            "useradd",
            &["--system", "--gid", "litepanel", "--no-create-home", "--home-dir", "/var/lib/litepanel", "--shell", "/usr/sbin/nologin", "litepanel"],
        )
    {
        return Err("could not create the litepanel user.".into());
    }
    if lookup("/etc/group", "litepanel-users").is_none() && !run("groupadd", &["--system", "litepanel-users"]) {
        return Err("could not create the litepanel-users group.".into());
    }
    dir("/etc/litepanel", 0o750, "root", "litepanel")?;
    dir("/var/lib/litepanel", 0o700, "litepanel", "litepanel")?;
    if !Path::new(ENV_FILE).exists() {
        write(ENV_FILE, &format!("LP_PORT={port}\nLP_BIND=0.0.0.0\n"), 0o640)?;
    }
    own(ENV_FILE, 0o640, "root", "litepanel")?;
    Ok(crate::util::panel_port())
}

fn units() -> Result<(), String> {
    write(&format!("{UNITS}/litepanel-agent.service"), AGENT_UNIT, 0o644)?;
    write(&format!("{UNITS}/litepanel.service"), PANEL_UNIT, 0o644)?;
    write(&format!("{UNITS}/litepanel-quota.service"), QUOTA_UNIT, 0o644)?;
    // The firewall's boot unit comes with the Firewall addon.
    std::fs::create_dir_all(LIB).map_err(|e| e.to_string())?;
    // Older releases kept the quota setup in a shell script.
    let _ = std::fs::remove_file(format!("{LIB}/quota-setup.sh"));
    Ok(())
}

fn open_firewall(port: u16) {
    if has("ufw") && output("ufw", &["status"]).is_some_and(|s| s.contains("Status: active")) {
        run("ufw", &["allow", &format!("{port}/tcp")]);
    } else if run("systemctl", &["is-active", "--quiet", "firewalld"])
        && !(run("firewall-cmd", &["--permanent", &format!("--add-port={port}/tcp")]) && run("firewall-cmd", &["--reload"]))
    {
        warn(&format!("port {port} could not be opened in firewalld."));
    }
}

/// Waits until the panel answers; returns the scheme it answers on.
fn wait_for_panel(port: u16) -> Option<&'static str> {
    let bind = crate::util::read_env_file(ENV_FILE).into_iter().rev().find(|(k, _)| k == "LP_BIND").map(|(_, v)| v).unwrap_or_default();
    let host = match bind.as_str() {
        "" | "0.0.0.0" | "[::]" | "::" => "127.0.0.1".to_string(),
        h => h.to_string(),
    };
    for _ in 0..40 {
        for scheme in ["http", "https"] {
            let url = format!("{scheme}://{host}:{port}/api/health");
            if output("curl", &["-fsSgk", "--noproxy", "*", "-m", "3", &url]).is_some_and(|b| b.contains("\"ok\":true")) {
                return Some(scheme);
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    None
}

fn as_panel_user(args: &[&str]) -> Option<String> {
    output("runuser", &[&["-u", "litepanel", "--", BIN][..], args].concat())
}

/// The address to show at the end.
fn server_ip() -> Option<String> {
    let route = output("ip", &["-4", "route", "get", "1.1.1.1"]).unwrap_or_default();
    let mut w = route.split_whitespace();
    while let Some(x) = w.next() {
        if x == "src" {
            return w.next().map(String::from);
        }
    }
    output("hostname", &["-I"]).and_then(|s| s.split_whitespace().next().map(String::from))
}

pub fn install() -> Result<(), String> {
    if !is_root() {
        return Err("run this as root (sudo).".into());
    }
    let os = os_release()?;
    let family = check_os(&os)?;
    if std::env::consts::ARCH != "x86_64" {
        return Err("only x86_64 servers are supported for now.".into());
    }
    if !Path::new("/run/systemd/system").is_dir() {
        return Err("systemd is required.".into());
    }
    say(&format!("Installing litePanel {} on {}", crate::panel::VERSION, get(&os, "PRETTY_NAME")));

    let mut port: u16 = env("LP_PORT").map(|p| p.parse().map_err(|_| format!("LP_PORT={p} is not a port number."))).transpose()?.unwrap_or(8899);
    if !Path::new(ENV_FILE).exists() {
        port = first_install_checks(port)?;
    }

    // Only the basics: curl and tar for addons. Everything else (the firewall's
    // nftables, archive tools...) comes with the addon that needs it.
    let need: Vec<&str> = ["tar", "curl"].into_iter().filter(|c| !has(c)).collect();
    if !need.is_empty() {
        say(&format!("Installing {}", need.join(" ")));
        packages(&family, &need).map_err(|e| format!("could not install {}. {e}", need.join(" ")))?;
    }

    place_binary()?;
    let port = users_and_folders(port)?;
    units()?;

    // A new panel starts on HTTPS with a certificate made here, so the password never
    // travels in clear text. Let's Encrypt replaces it from the setup wizard or Settings.
    // Only before the panel's first start (also after an interrupted first run): an update
    // never changes it.
    let mut fingerprint = String::new();
    if !Path::new("/var/lib/litepanel/panel.db").exists() && env("LP_HTTP").is_none() {
        match output(BIN, &["tls-self-signed"]) {
            Some(f) => fingerprint = f.trim().to_string(),
            None => warn("no certificate could be made; the panel uses plain HTTP."),
        }
    }

    run("systemctl", &["daemon-reload"]);
    // Restart, not just start: on an update the running agent still uses the old binary.
    for (verb, unit) in [
        ("enable", "litepanel-agent.service"),
        ("restart", "litepanel-agent.service"),
        ("enable", "litepanel.service"),
        ("enable", "litepanel-quota.service"),
    ] {
        if !run("systemctl", &[verb, unit]) {
            return Err(format!("systemctl {verb} {unit} failed."));
        }
    }
    run("systemctl", &["start", "--no-block", "litepanel-quota.service"]);
    if !run("systemctl", &["restart", "litepanel.service"]) {
        return Err("the panel's service could not be started.".into());
    }

    open_firewall(port);

    // The panel must answer before anything is announced.
    let Some(scheme) = wait_for_panel(port) else {
        let _ = Command::new("journalctl").args(["-u", "litepanel", "-n", "15", "--no-pager"]).stdout(Stdio::inherit()).status();
        return Err(format!("litePanel was installed but does not answer on port {port}. The lines above say why."));
    };

    // First admin account.
    let has_admin = as_panel_user(&["accounts"]).is_some_and(|out| out.lines().skip(1).any(|l| l.split_whitespace().nth(1) == Some("admin")));
    let (mut admin_out, mut setup_out) = (String::new(), String::new());
    if !has_admin {
        let user = env("LP_ADMIN_USER");
        if env("LP_NO_WIZARD").is_some() || user.is_some() {
            admin_out = as_panel_user(&["create-admin", user.as_deref().unwrap_or("admin")]).ok_or("could not create the admin account.")?;
        } else {
            setup_out = as_panel_user(&["setup-link"]).ok_or("could not make the setup link.")?;
        }
    }

    let indent = |s: &str| s.trim_end().lines().map(|l| format!("    {l}")).collect::<Vec<_>>().join("\n");
    println!();
    say(&format!("litePanel {} is installed.", crate::panel::VERSION));
    if !setup_out.is_empty() {
        println!("{}", indent(&setup_out));
        println!("    Lost the link? Run: litepanel setup-link");
    } else {
        println!("    Open: {scheme}://{}:{port}/", server_ip().unwrap_or_else(|| "your-server-ip".into()));
    }
    if !admin_out.is_empty() {
        println!("{}", indent(&admin_out));
        println!("    Save this password now. Reset it later with: litepanel reset-password admin");
    }
    if !fingerprint.is_empty() {
        println!();
        println!("    Your browser warns once, because this certificate was made by your server.");
        println!("    Choose \"Advanced\" then \"Continue\". {fingerprint}");
    }
    println!("    If the page does not open, allow TCP port {port} in your provider's firewall.");
    println!();
    Ok(())
}

/// Removes litePanel. Hosting accounts (Linux users and their files) are kept unless
/// --purge is given.
pub fn uninstall(args: &[String]) -> Result<(), String> {
    if !is_root() {
        return Err("run this as root (sudo).".into());
    }
    let purge = args.iter().any(|a| a == "--purge");
    // One by one: systemctl gives up on all of them when one is missing (the firewall unit
    // only exists with the Firewall addon).
    for u in UNIT_NAMES {
        run("systemctl", &["disable", "--now", u]);
    }
    run("nft", &["delete", "table", "inet", "litepanel"]);

    if purge && lookup("/etc/group", "litepanel-users").is_some() {
        for u in group_members("litepanel-users") {
            run("pkill", &["-KILL", "-u", &u]);
            run("userdel", &["-r", &u]);
            println!("removed account {u}");
        }
        run("groupdel", &["litepanel-users"]);
    }

    for u in UNIT_NAMES {
        let _ = std::fs::remove_file(format!("{UNITS}/{u}"));
    }
    let _ = std::fs::remove_dir_all(LIB);
    if let Ok(rd) = std::fs::read_dir(UNITS) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.starts_with("user-") && n.ends_with(".slice.d") {
                let _ = std::fs::remove_file(e.path().join("50-litepanel.conf"));
            }
        }
    }
    run("systemctl", &["daemon-reload"]);
    let _ = std::fs::remove_file(BIN);
    for d in ["/etc/litepanel", "/var/lib/litepanel", "/run/litepanel"] {
        let _ = std::fs::remove_dir_all(d);
    }
    run("userdel", &["litepanel"]);
    run("groupdel", &["litepanel"]);
    println!("litePanel removed.{}", if purge { "" } else { " Hosting accounts were kept; run with --purge to remove them too." });
    Ok(())
}

fn qlog(m: &str) {
    println!("litepanel-quota: {m}");
}

/// Installs a package without waiting on the user: apt waits for its lock (another
/// install, or the litePanel package itself finishing).
fn quiet_install(name: &str) -> bool {
    if has("apt-get") {
        Command::new("apt-get")
            .args(["-o", "DPkg::Lock::Timeout=600", "install", "-y", "-qq", name])
            .env("DEBIAN_FRONTEND", "noninteractive")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    } else {
        run("dnf", &["install", "-y", "-q", name])
    }
}

/// Adds a mount option to the /etc/fstab line of a mount point.
fn fstab_add(mnt: &str, opt: &str) -> std::io::Result<()> {
    let old = std::fs::read_to_string("/etc/fstab")?;
    let new = fstab_with(&old, mnt, opt);
    if new != old {
        // Written in place: /etc/fstab keeps its owner, mode and SELinux label.
        std::fs::write("/etc/fstab", new)?;
    }
    Ok(())
}

fn fstab_with(fstab: &str, mnt: &str, opt: &str) -> String {
    let mut out: String = fstab
        .lines()
        .map(|l| {
            let mut f: Vec<String> = l.split_whitespace().map(String::from).collect();
            if l.trim_start().starts_with('#') || f.len() < 4 || f[1] != mnt || f[3].split(',').any(|o| o == opt) {
                return l.to_string();
            }
            f[3] = format!("{},{opt}", f[3]);
            f.join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n");
    if fstab.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Turns on disk quotas for /home so package disk limits are enforced. Runs at install and
/// at every boot; safe to run again. Problems are logged, never fatal.
pub fn quota_setup() -> Result<(), String> {
    let findmnt = |col: &str| output("findmnt", &["-no", col, "--target", "/home"]).map(|s| s.trim().to_string()).unwrap_or_default();
    let (mnt, fs) = (findmnt("TARGET"), findmnt("FSTYPE"));
    let has_opt = |names: &[&str]| findmnt("OPTIONS").split(',').any(|o| names.contains(&o));

    if !has("setquota") {
        quiet_install("quota");
    }
    if !has("setquota") {
        qlog("the quota tools could not be installed; disk limits are not enforced");
        return Ok(());
    }

    match fs.as_str() {
        "ext4" | "ext3" => {
            // Ubuntu's cloud kernels keep the quota module in linux-modules-extra.
            let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default().trim().to_string();
            let builtin = std::fs::read_to_string(format!("/lib/modules/{kernel}/modules.builtin")).is_ok_and(|b| b.contains("quota_v2"));
            if !run("modprobe", &["-q", "quota_v2"]) && !builtin {
                if has("apt-get") {
                    quiet_install(&format!("linux-modules-extra-{kernel}"));
                }
                if !run("modprobe", &["-q", "quota_v2"]) {
                    qlog("this kernel has no quota support; disk limits are not enforced");
                    return Ok(());
                }
            }
            if !has_opt(&["usrquota"]) {
                let _ = fstab_add(&mnt, "usrquota");
                if !run("mount", &["-o", "remount,usrquota", &mnt]) {
                    qlog(&format!("could not turn on quotas for {mnt}"));
                    return Ok(());
                }
            }
            if !output("quotaon", &["-pu", &mnt]).is_some_and(|s| s.contains("is on")) {
                run("quotacheck", &["-cum", &mnt]);
                if !run("quotaon", &["-u", &mnt]) {
                    qlog(&format!("could not turn on quotas for {mnt}"));
                    return Ok(());
                }
            }
        }
        "xfs" => {
            if !has_opt(&["usrquota", "uquota"]) {
                // XFS only turns quotas on at mount time: once for the next boot.
                let _ = fstab_add(&mnt, "uquota");
                if mnt == "/" {
                    root_flags_uquota();
                }
                let _ = std::fs::write("/run/reboot-required", "");
                qlog("disk quotas turn on after the next reboot");
                return Ok(());
            }
        }
        other => {
            qlog(&format!("disk quotas are not supported on {other}; disk limits are not enforced"));
            return Ok(());
        }
    }

    // Limits saved while quotas were off.
    for line in output(BIN, &["quotas"]).unwrap_or_default().lines() {
        let mut f = line.split_whitespace();
        let (Some(u), d, i) = (f.next(), f.next().and_then(|x| x.parse::<u64>().ok()).unwrap_or(0), f.next().and_then(|x| x.parse::<u64>().ok()).unwrap_or(0)) else {
            continue;
        };
        if (d > 0 || i > 0) && lookup("/etc/passwd", u).is_some() {
            let (blocks, inodes) = ((d * 1024).to_string(), i.to_string());
            run("setquota", &["-u", u, &blocks, &blocks, &inodes, &inodes, &mnt]);
        }
    }
    qlog(&format!("disk quotas are on for {mnt}"));
    Ok(())
}

/// For XFS on /: the kernel must mount the root file system with quotas.
fn root_flags_uquota() {
    if has("grubby") {
        run("grubby", &["--update-kernel=ALL", "--args=rootflags=uquota"]);
        return;
    }
    let path = "/etc/default/grub";
    let Ok(g) = std::fs::read_to_string(path) else { return };
    if g.contains("rootflags=uquota") {
        return;
    }
    let new = g.replacen("\nGRUB_CMDLINE_LINUX=\"", "\nGRUB_CMDLINE_LINUX=\"rootflags=uquota ", 1);
    if new != g && std::fs::write(path, new).is_ok() {
        if has("update-grub") {
            run("update-grub", &[]);
        } else {
            run("grub2-mkconfig", &["-o", "/boot/grub2/grub.cfg"]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fstab() {
        let f = "# /home\nUUID=1 / ext4 defaults 0 1\nUUID=2 /home ext4 defaults,usrquota 0 2\n";
        assert_eq!(fstab_with(f, "/", "usrquota"), "# /home\nUUID=1\t/\text4\tdefaults,usrquota\t0\t1\nUUID=2 /home ext4 defaults,usrquota 0 2\n");
        assert_eq!(fstab_with(f, "/home", "usrquota"), f);
        assert_eq!(fstab_with(f, "/srv", "uquota"), f);
    }

    #[test]
    fn systems() {
        let os = |id: &str, v: &str| vec![("ID".to_string(), id.to_string()), ("VERSION_ID".to_string(), v.to_string())];
        assert!(check_os(&os("ubuntu", "24.04")).is_ok() && check_os(&os("ubuntu", "26.04")).is_ok() && check_os(&os("ubuntu", "22.04")).is_ok());
        assert!(check_os(&os("ubuntu", "20.04")).is_err() && check_os(&os("debian", "11")).is_err());
        assert!(matches!(check_os(&os("debian", "13")), Ok(Family::Debian)));
        assert!(matches!(check_os(&os("almalinux", "10.0")), Ok(Family::Rhel)));
        assert!(check_os(&os("centos", "8")).is_err() && check_os(&os("arch", "")).is_err());
    }
}
