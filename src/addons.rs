//! Addons: manifest, signed registry, install, hooks and actions.
//!
//! This code runs as root (inside the agent, or the CLI run by root). Addon
//! files live under a root-only folder, so the unprivileged panel can never
//! change code that runs as root.

use crate::util::{self, now};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

pub const ROOT: &str = "/var/lib/litepanel-addons";
pub const DEFAULT_REGISTRY: &str = "https://raw.githubusercontent.com/toscani-tenekeu/litepanel-addons/main";
const KEYS_FILE: &str = "/etc/litepanel/addon-keys";

/// Ed25519 public keys (hex) trusted for the official registry.
pub const OFFICIAL_KEYS: &[&str] = &["5c27228cd4d31e1c5eb125242879be349d785629af418b6ba510e5baf03a705f"];

pub const EVENTS: &[&str] = &[
    "account.created",
    "account.suspended",
    "account.unsuspended",
    "account.deleted",
    "account.package_changed",
    // Features turned on or off for an account (own choice, package, or reseller above).
    "account.features_changed",
    // An account went over its monthly bandwidth limit (once per account and month).
    "account.bandwidth_exceeded",
    "domain.added",
    "domain.removed",
    "server.hostname_changed",
    "server.certificate_changed",
    // An account's backup: each addon saves (export) or puts back (import) its own
    // part in LP_EVENT_DIR. LP_EVENT_PARTS lists the parts asked for.
    "backup.export",
    "backup.import",
];

// ---------- manifest ----------

#[derive(Deserialize, Serialize, Clone, Default)]
pub struct Scripts {
    pub install: Option<String>,
    pub uninstall: Option<String>,
    pub configure: Option<String>,
    pub enable: Option<String>,
    pub disable: Option<String>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Setting {
    pub key: String,
    pub label: String,
    #[serde(rename = "type", default = "text")]
    pub kind: String,
    #[serde(default)]
    pub default: Value,
    #[serde(default)]
    pub help: String,
    #[serde(default)]
    pub options: Vec<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    #[serde(default)]
    pub required: bool,
}

fn text() -> String {
    "text".into()
}

fn user_scope() -> String {
    "user".into()
}

fn default_order() -> i64 {
    50
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Action {
    pub id: String,
    pub label: String,
    pub script: String,
    #[serde(default)]
    pub confirm: String,
    #[serde(default)]
    pub danger: bool,
}

/// One input in an addon page form.
#[derive(Deserialize, Serialize, Clone)]
pub struct Field {
    pub key: String,
    pub label: String,
    /// text, name, password, number, select, domain, bool
    #[serde(rename = "type", default = "text")]
    pub kind: String,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub help: String,
    #[serde(default)]
    pub placeholder: String,
    #[serde(default)]
    pub default: Value,
    #[serde(default)]
    pub required: bool,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub max_length: Option<usize>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Column {
    pub key: String,
    pub label: String,
    /// Show the product logo named by this column's value (an app's name, a runtime).
    #[serde(default)]
    pub logo: bool,
    /// A button next to the value copies it (a host name, a command, a clone URL).
    #[serde(default)]
    pub copy: bool,
}

/// A button at the top of a page that opens an address from its first row in a new tab
/// ("Open webmail", "Open phpMyAdmin").
#[derive(Deserialize, Serialize, Clone)]
pub struct OpenLink {
    pub key: String,
    pub label: String,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct RowAction {
    pub id: String,
    pub label: String,
    pub script: String,
    #[serde(default)]
    pub confirm: String,
    #[serde(default)]
    pub danger: bool,
    #[serde(default)]
    pub fields: Vec<Field>,
    /// Shown as this icon only (the label becomes its tooltip).
    #[serde(default)]
    pub icon: Option<String>,
    /// The script prints a web address; the panel opens it in a new tab (one-click sign-in).
    #[serde(default)]
    pub open: bool,
    /// Show the action only on rows where a field has this value: "key=value"
    /// (so a toggle reads "Turn on" or "Turn off", never "on/off").
    #[serde(default)]
    pub when: Option<String>,
}

/// A page an addon adds for hosting accounts: a list, a create form and row actions.
#[derive(Deserialize, Serialize, Clone)]
pub struct Resource {
    pub id: String,
    /// "user" (hosting accounts, the default) or "admin" (the admin's sidebar).
    #[serde(default = "user_scope")]
    pub scope: String,
    pub label: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon: String,
    pub list: String,
    pub create: Option<String>,
    #[serde(default)]
    pub create_label: String,
    /// Asked before a create that has no form fields.
    #[serde(default)]
    pub create_confirm: String,
    pub delete: Option<String>,
    #[serde(default)]
    pub delete_confirm: String,
    #[serde(default)]
    pub columns: Vec<Column>,
    #[serde(default)]
    pub fields: Vec<Field>,
    /// A product logo for this page in menus ("mariadb", "nodedotjs"...), shown instead of the icon.
    #[serde(default)]
    pub logo: Option<String>,
    #[serde(default)]
    pub row_actions: Vec<RowAction>,
    #[serde(default)]
    pub open: Option<OpenLink>,
}

/// A countable thing a package can limit ("vps"): the core stores the number, the addon enforces it.
#[derive(Deserialize, Serialize, Clone)]
pub struct Limit {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub help: String,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    /// The product's logo (a name the panel knows, like "nginx") and who makes it.
    #[serde(default)]
    pub logo: Option<String>,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub homepage: String,
    #[serde(default)]
    pub category: String,
    /// Minimum litePanel version, e.g. ">=0.2.0".
    #[serde(default)]
    pub core: String,
    /// "debian" and/or "rhel"; empty means both.
    #[serde(default)]
    pub families: Vec<String>,
    #[serde(default)]
    pub services: Vec<String>,
    /// Ports opened to the world in ufw or firewalld, like "80/tcp" or "{passive_from}-{passive_to}/tcp"
    /// (names in braces are settings of the addon).
    #[serde(default)]
    pub ports: Vec<String>,
    /// Programs that may already hold those ports (an existing server being adopted).
    #[serde(default)]
    pub port_owners: Vec<String>,
    /// Other addons that must be installed first.
    #[serde(default)]
    pub requires: Vec<String>,
    /// Hook order between addons: lower runs first (default 50).
    #[serde(default = "default_order")]
    pub order: i64,
    /// What the addon changes on the server, shown before install.
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub scripts: Scripts,
    #[serde(default)]
    pub hooks: BTreeMap<String, String>,
    /// Script that handles `POST /hook/<id>/<token>` (see panel::hook); it checks the token and signature.
    #[serde(default)]
    pub webhook: Option<String>,
    #[serde(default)]
    pub settings: Vec<Setting>,
    #[serde(default)]
    pub actions: Vec<Action>,
    #[serde(default)]
    pub resources: Vec<Resource>,
    /// File manager tools this addon brings ("files:zip", "files:media"...).
    #[serde(default)]
    pub provides: Vec<String>,
    /// [[limits]]: numbers packages set for this addon; scripts get LP_LIMIT_<ID>.
    #[serde(default)]
    pub limits: Vec<Limit>,
    /// [translations.<lang>]: the addon's English text -> translation.
    #[serde(default)]
    pub translations: BTreeMap<String, BTreeMap<String, String>>,
}

pub fn valid_id(id: &str) -> bool {
    (2..=40).contains(&id.len())
        && id.as_bytes()[0].is_ascii_lowercase()
        && id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

/// Limit ids become env names (LP_LIMIT_VPS), so no dashes.
pub fn valid_limit_id(id: &str) -> bool {
    (2..=40).contains(&id.len()) && id.as_bytes()[0].is_ascii_lowercase() && id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

pub fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let mut p = v.trim().split('.').map(|x| x.parse::<u64>().ok());
    let r = (p.next()??, p.next()??, p.next()??);
    if p.next().is_some() { None } else { Some(r) }
}

/// Supports a comma-separated list of ">=x.y.z", "<x.y.z", "=x.y.z".
pub fn version_ok(req: &str, have: &str) -> bool {
    let Some(h) = parse_version(have) else { return false };
    req.split(',').map(str::trim).filter(|r| !r.is_empty()).all(|r| {
        let (op, v) = if let Some(v) = r.strip_prefix(">=") {
            (">=", v)
        } else if let Some(v) = r.strip_prefix("<=") {
            ("<=", v)
        } else if let Some(v) = r.strip_prefix('>') {
            (">", v)
        } else if let Some(v) = r.strip_prefix('<') {
            ("<", v)
        } else {
            ("=", r.trim_start_matches('='))
        };
        match parse_version(v) {
            Some(w) => match op {
                ">=" => h >= w,
                "<=" => h <= w,
                ">" => h > w,
                "<" => h < w,
                _ => h == w,
            },
            None => false,
        }
    })
}

fn safe_rel(p: &str) -> bool {
    !p.is_empty()
        && !p.starts_with('/')
        && p.split('/').all(|s| !s.is_empty() && s != ".." && s != ".")
        && p.bytes().all(|c| c.is_ascii_alphanumeric() || b"/._-".contains(&c))
}

/// Checks a manifest against this system and the files in `dir`.
/// File manager tools an addon can turn on.
pub const FILE_TOOLS: &[&str] = &["zip", "tar", "7z", "rar", "disk", "media", "code"];
/// Panel features that live in the core but only work when their addon is installed.
pub const PANEL_FEATURES: &[&str] = &["terminal", "firewall", "updates", "services"];

pub fn validate(m: &Manifest, dir: &Path, family: &str) -> Result<(), String> {
    for p in &m.provides {
        let ok = match (p.strip_prefix("files:"), p.strip_prefix("panel:")) {
            (Some(t), _) => FILE_TOOLS.contains(&t),
            (_, Some(f)) => PANEL_FEATURES.contains(&f),
            _ => false,
        };
        if !ok {
            return Err(format!("Unknown tool in provides: {p}"));
        }
    }
    for l in &m.limits {
        if !valid_limit_id(&l.id) || l.label.trim().is_empty() {
            return Err(format!("Invalid limit {}", l.id));
        }
    }
    for (lang, table) in &m.translations {
        let ok_lang = (2..=5).contains(&lang.len()) && lang.bytes().all(|c| c.is_ascii_lowercase() || c == b'-');
        if !ok_lang || table.len() > 2000 || table.iter().any(|(k, v)| k.len() > 2000 || v.len() > 4000) {
            return Err(format!("Invalid translations for {lang}"));
        }
    }
    if !valid_id(&m.id) {
        return Err(format!("Invalid addon id: {}", m.id));
    }
    if m.name.trim().is_empty() || m.name.len() > 60 {
        return Err("The addon needs a name".into());
    }
    if parse_version(&m.version).is_none() {
        return Err(format!("Invalid version {} (use x.y.z)", m.version));
    }
    if !m.core.is_empty() && !version_ok(&m.core, crate::panel::VERSION) {
        return Err(format!("{} needs litePanel {}; this is {}", m.name, m.core, crate::panel::VERSION));
    }
    if !m.families.is_empty() && !m.families.iter().any(|f| f == family) {
        return Err(format!("{} does not support this system", m.name));
    }
    let mut scripts: Vec<&String> = [&m.scripts.install, &m.scripts.uninstall, &m.scripts.configure, &m.scripts.enable, &m.scripts.disable]
        .into_iter()
        .flatten()
        .collect();
    for (ev, s) in &m.hooks {
        if !EVENTS.contains(&ev.as_str()) {
            return Err(format!("Unknown event {ev}"));
        }
        scripts.push(s);
    }
    scripts.extend(m.webhook.iter());
    for a in &m.actions {
        if !valid_id(&a.id) || a.label.trim().is_empty() {
            return Err(format!("Invalid action {}", a.id));
        }
        scripts.push(&a.script);
    }
    let field_kinds = ["text", "name", "password", "number", "select", "domain", "bool", "textarea"];
    for r in &m.resources {
        if !valid_id(&r.id) || r.label.trim().is_empty() || (r.scope != "user" && r.scope != "admin") {
            return Err(format!("Invalid page {}", r.id));
        }
        scripts.push(&r.list);
        scripts.extend(r.create.iter());
        scripts.extend(r.delete.iter());
        for a in &r.row_actions {
            if !valid_id(&a.id) {
                return Err(format!("Invalid row action {}", a.id));
            }
            scripts.push(&a.script);
        }
        for f in r.fields.iter().chain(r.row_actions.iter().flat_map(|a| a.fields.iter())) {
            if f.key.is_empty() || !f.key.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_') || !field_kinds.contains(&f.kind.as_str()) {
                return Err(format!("Invalid field {} in page {}", f.key, r.id));
            }
        }
    }
    for s in scripts {
        if !safe_rel(s) {
            return Err(format!("Invalid script path {s}"));
        }
        let p = dir.join(s);
        match std::fs::symlink_metadata(&p) {
            Ok(md) if md.file_type().is_file() => {}
            _ => return Err(format!("Missing script {s}")),
        }
    }
    for s in &m.settings {
        if s.key.is_empty() || s.key.len() > 40 || !s.key.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_') {
            return Err(format!("Invalid setting key {}", s.key));
        }
        if !["text", "password", "number", "bool", "select"].contains(&s.kind.as_str()) {
            return Err(format!("Invalid setting type {}", s.kind));
        }
    }
    if m.services.iter().any(|u| !util::valid_unit(u)) {
        return Err("Invalid service name".into());
    }
    if m.requires.iter().any(|r| !valid_id(r) || r == &m.id) {
        return Err("Invalid requires list".into());
    }
    Ok(())
}

pub fn read_manifest(dir: &Path) -> Result<Manifest, String> {
    let text = std::fs::read_to_string(dir.join("addon.toml")).map_err(|_| "addon.toml is missing".to_string())?;
    toml::from_str(&text).map_err(|e| format!("addon.toml: {e}"))
}

// ---------- state ----------

#[derive(Deserialize, Serialize, Clone, Default)]
pub struct State {
    pub enabled: bool,
    #[serde(default)]
    pub settings: Map<String, Value>,
    #[serde(default)]
    pub installed_at: i64,
    #[serde(default)]
    pub source: String,
}

pub fn dir_of(id: &str) -> PathBuf {
    Path::new(ROOT).join("installed").join(id)
}
fn state_path(id: &str) -> PathBuf {
    Path::new(ROOT).join("state").join(format!("{id}.json"))
}
fn data_dir(id: &str) -> PathBuf {
    Path::new(ROOT).join("data").join(id)
}

pub fn load_state(id: &str) -> Option<State> {
    serde_json::from_str(&std::fs::read_to_string(state_path(id)).ok()?).ok()
}

fn save_state(id: &str, s: &State) -> Result<(), String> {
    let p = state_path(id);
    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(s).unwrap()).map_err(|e| e.to_string())?;
    std::fs::rename(tmp, p).map_err(|e| e.to_string())
}

pub fn ensure_root() -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    for d in ["", "installed", "state", "data", "cache"] {
        let p = Path::new(ROOT).join(d);
        std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).ok();
    }
    Ok(())
}

pub fn installed_ids() -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(Path::new(ROOT).join("installed"))
        .map(|rd| rd.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| valid_id(n)).collect())
        .unwrap_or_default();
    ids.sort();
    ids
}

/// Fills in defaults and checks every value against the manifest.
pub fn check_settings(m: &Manifest, input: &Map<String, Value>, old: &Map<String, Value>) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    for s in &m.settings {
        let mut v = input.get(&s.key).cloned().unwrap_or(Value::Null);
        // An empty password field keeps the saved one.
        if s.kind == "password" && v.as_str().map(|x| x.is_empty()).unwrap_or(v.is_null()) {
            v = old.get(&s.key).cloned().unwrap_or(Value::Null);
        }
        if v.is_null() {
            v = old.get(&s.key).cloned().filter(|_| !input.contains_key(&s.key)).unwrap_or_else(|| s.default.clone());
        }
        let v = match s.kind.as_str() {
            "number" => {
                let n = v.as_f64().or_else(|| v.as_str().and_then(|x| x.trim().parse().ok()));
                match n {
                    Some(n) => {
                        if s.min.is_some_and(|m| n < m) || s.max.is_some_and(|m| n > m) {
                            return Err(format!("{} must be between {} and {}", s.label, s.min.unwrap_or(f64::MIN), s.max.unwrap_or(f64::MAX)));
                        }
                        json!(n)
                    }
                    None if !s.required => Value::Null,
                    None => return Err(format!("{} must be a number", s.label)),
                }
            }
            "bool" => json!(v.as_bool().unwrap_or(false)),
            "select" => {
                let x = v.as_str().unwrap_or("").to_string();
                if !s.options.contains(&x) {
                    return Err(format!("Pick a value for {}", s.label));
                }
                json!(x)
            }
            _ => {
                let x = v.as_str().map(String::from).unwrap_or_else(|| if v.is_null() { String::new() } else { v.to_string() });
                if x.len() > 2000 || x.contains('\0') || x.contains('\n') {
                    return Err(format!("{} is not valid", s.label));
                }
                if s.required && x.trim().is_empty() {
                    return Err(format!("{} is required", s.label));
                }
                json!(x)
            }
        };
        out.insert(s.key.clone(), v);
    }
    Ok(out)
}

// ---------- running scripts ----------

pub fn family() -> &'static str {
    let os = util::read_env_file("/etc/os-release");
    let get = |k: &str| os.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone()).unwrap_or_default();
    let id = format!("{} {}", get("ID"), get("ID_LIKE"));
    if ["rhel", "fedora", "centos", "rocky", "almalinux"].iter().any(|x| id.contains(x)) { "rhel" } else { "debian" }
}

pub struct Run {
    pub ok: bool,
    pub output: String,
}

fn tail(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut i = s.len() - max;
    while !s.is_char_boundary(i) {
        i += 1;
    }
    format!("...\n{}", &s[i..])
}

/// Runs one addon script as root with a clean environment. Settings arrive
/// as LP_SETTING_<KEY> variables and, with the event data, as JSON on stdin.
pub async fn run_script(m: &Manifest, rel: &str, settings: &Map<String, Value>, extra_env: &[(&str, String)], stdin: &Value, timeout: Duration) -> Run {
    run_script_raw(m, rel, settings, extra_env, serde_json::to_vec(stdin).unwrap_or_default(), timeout).await
}

/// Like run_script, with the exact bytes to put on stdin.
pub async fn run_script_raw(m: &Manifest, rel: &str, settings: &Map<String, Value>, extra_env: &[(&str, String)], stdin: Vec<u8>, timeout: Duration) -> Run {
    let dir = dir_of(&m.id);
    let data = data_dir(&m.id);
    let _ = std::fs::create_dir_all(&data);
    let mut cmd = Command::new("/bin/bash");
    cmd.arg(dir.join(rel))
        .current_dir(&dir)
        .env_clear()
        .env("PATH", "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin")
        .env("HOME", "/root")
        .env("LANG", "C.UTF-8")
        .env("LC_ALL", "C.UTF-8")
        .env("DEBIAN_FRONTEND", "noninteractive")
        .env("LP_ADDON_ID", &m.id)
        .env("LP_ADDON_VERSION", &m.version)
        .env("LP_ADDON_DIR", &dir)
        .env("LP_DATA_DIR", &data)
        .env("LP_FAMILY", family())
        .env("LP_PANEL_VERSION", crate::panel::VERSION)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .process_group(0)
        .kill_on_drop(true);
    // apt waits for another installation instead of failing at once (dnf already does).
    if family() == "debian" {
        let conf = Path::new(ROOT).join("apt.conf");
        if std::fs::write(&conf, "DPkg::Lock::Timeout \"600\";\n").is_ok() {
            cmd.env("APT_CONFIG", &conf);
        }
    }
    if m.webhook.is_some() {
        cmd.env("LP_PANEL_URL", crate::panel::panel_url());
    }
    for (k, v) in settings {
        let val = match v {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            Value::Bool(b) => if *b { "1".into() } else { "0".into() },
            Value::Number(n) => n.as_f64().filter(|f| f.fract() == 0.0).map(|f| format!("{}", f as i64)).unwrap_or_else(|| n.to_string()),
            other => other.to_string(),
        };
        cmd.env(format!("LP_SETTING_{}", k.to_uppercase()), val);
    }
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Run { ok: false, output: e.to_string() },
    };
    // Stopped or timed out: the script and everything it started go too.
    let mut group = crate::util::KillGroup::new(child.id());
    if let Some(mut si) = child.stdin.take() {
        let _ = si.write_all(&stdin).await;
    }
    match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(Ok(o)) => {
            group.disarm();
            let mut s = String::from_utf8_lossy(&o.stdout).into_owned();
            let e = String::from_utf8_lossy(&o.stderr);
            if !e.trim().is_empty() {
                if !s.is_empty() && !s.ends_with('\n') {
                    s.push('\n');
                }
                s.push_str(&e);
            }
            if !o.status.success() && s.trim().is_empty() {
                // A script that stops without a word (set -e, for example) still says why it failed.
                s = match o.status.code() {
                    Some(c) => format!("The script stopped with exit code {c} and printed nothing."),
                    None => "The script was stopped by a signal and printed nothing.".into(),
                };
            }
            Run { ok: o.status.success(), output: tail(s.trim_end(), 16 * 1024) }
        }
        Ok(Err(e)) => Run { ok: false, output: e.to_string() },
        Err(_) => Run { ok: false, output: format!("Stopped after {} seconds", timeout.as_secs()) },
    }
}

// ---------- registry ----------

pub fn registry_url() -> String {
    util::read_env_file(util::ENV_FILE)
        .into_iter()
        .find(|(k, _)| k == "LP_ADDON_REGISTRY")
        .map(|(_, v)| v.trim_end_matches('/').to_string())
        .filter(|v| v.starts_with("https://"))
        .unwrap_or_else(|| DEFAULT_REGISTRY.to_string())
}

/// Keys for the official catalog: the built-in ones plus any in /etc/litepanel/addon-keys.
fn official_keys() -> Vec<String> {
    let mut keys: Vec<String> = OFFICIAL_KEYS.iter().map(|k| k.to_string()).collect();
    keys.extend(std::fs::read_to_string(KEYS_FILE).unwrap_or_default().lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && !l.starts_with('#')));
    keys
}

/// An addon catalog. "official" is built in; others are added by the admin.
#[derive(Deserialize, Serialize, Clone)]
pub struct Registry {
    pub id: String,
    pub name: String,
    pub url: String,
    /// Hex Ed25519 public keys; a catalog's index must be signed by one of its own keys.
    pub keys: Vec<String>,
    #[serde(default)]
    pub added_at: i64,
}

const OFFICIAL: &str = "official";

fn registries_file() -> PathBuf {
    Path::new(ROOT).join("registries.json")
}

fn extra_registries() -> Vec<Registry> {
    std::fs::read(registries_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn registries() -> Vec<Registry> {
    let mut v = vec![Registry { id: OFFICIAL.into(), name: "litePanel".into(), url: registry_url(), keys: official_keys(), added_at: 0 }];
    v.extend(extra_registries());
    v
}

fn save_registries(list: &[Registry]) -> Result<(), String> {
    ensure_root()?;
    let tmp = registries_file().with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(list).unwrap()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, registries_file()).map_err(|e| e.to_string())
}

/// Which catalog an installed addon came from ("registry" was the official one before 0.9.0).
pub fn source_registry(source: &str) -> Option<&str> {
    match source {
        "registry" => Some(OFFICIAL),
        s => s.strip_prefix("registry:"),
    }
}

pub fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

pub fn verify_with(keys: &[String], data: &[u8], sig_hex: &str) -> bool {
    let Some(sig) = unhex(sig_hex) else { return false };
    keys.iter()
        .filter_map(|k| unhex(k))
        .filter(|k| k.len() == 32)
        .any(|k| ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, k).verify(data, &sig).is_ok())
}

async fn fetch(url: &str, out: &Path, max_bytes: u64) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("Addons are only downloaded over HTTPS".into());
    }
    let max = max_bytes.to_string();
    let o = Command::new("curl")
        .args(["-fsSL", "--proto", "=https", "--max-time", "120", "--max-filesize", &max, "-o"])
        .arg(out)
        .arg(url)
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| format!("curl: {e}"))?;
    if o.status.success() {
        Ok(())
    } else {
        Err(format!("Download failed: {url} ({})", String::from_utf8_lossy(&o.stderr).trim()))
    }
}

/// Downloads one catalog's index and checks it against that catalog's own keys.
async fn fetch_index(reg: &Registry) -> Result<Value, String> {
    let cache = Path::new(ROOT).join("cache").join(format!("registry-{}", reg.id));
    std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let idx = cache.join("index.json");
    let sig = cache.join("index.json.sig");
    fetch(&format!("{}/index.json", reg.url), &idx, 5 << 20).await?;
    fetch(&format!("{}/index.json.sig", reg.url), &sig, 4096).await?;
    let body = std::fs::read(&idx).map_err(|e| e.to_string())?;
    let sig = std::fs::read_to_string(&sig).map_err(|e| e.to_string())?;
    if !verify_with(&reg.keys, &body, &sig) {
        return Err(format!("The index of {} is not signed with its key", reg.name));
    }
    let mut v: Value = serde_json::from_slice(&body).map_err(|_| "The addon registry index is not valid JSON".to_string())?;
    let fam = family();
    if let Some(list) = v["addons"].as_array_mut() {
        list.retain(|a| a["id"].as_str().is_some_and(valid_id));
        for a in list {
            let core = a["core"].as_str().unwrap_or("");
            let fams: Vec<String> = a["families"].as_array().map(|x| x.iter().filter_map(|f| f.as_str().map(String::from)).collect()).unwrap_or_default();
            a["compatible"] = json!((core.is_empty() || version_ok(core, crate::panel::VERSION)) && (fams.is_empty() || fams.iter().any(|f| f == fam)));
            a["registry"] = json!(reg.id);
            a["registry_name"] = json!(reg.name);
            a["official"] = json!(reg.id == OFFICIAL);
        }
    } else {
        v["addons"] = json!([]);
    }
    Ok(v)
}

/// All catalogs, merged. A catalog that can't be read is reported, not fatal.
pub async fn catalog() -> Result<Value, String> {
    ensure_root()?;
    let regs = registries();
    let results = futures_util::future::join_all(regs.iter().map(fetch_index)).await;
    let mut addons: Vec<Value> = Vec::new();
    let mut errors = Vec::new();
    let mut official_ok = false;
    for (reg, r) in regs.iter().zip(results) {
        match r {
            Ok(v) => {
                official_ok |= reg.id == OFFICIAL;
                addons.extend(v["addons"].as_array().cloned().unwrap_or_default())
            }
            Err(e) => errors.push(json!({ "registry": reg.id, "name": reg.name, "error": e })),
        }
    }
    // Official addon names belong to the official source. Without its index to compare,
    // other sources are not shown at all rather than risk shadowing an official addon.
    let official_ids: Vec<String> = addons.iter().filter(|a| a["official"] == json!(true)).filter_map(|a| a["id"].as_str().map(String::from)).collect();
    addons.retain(|a| a["official"] == json!(true) || (official_ok && !official_ids.iter().any(|id| a["id"].as_str() == Some(id))));
    if addons.is_empty() && !errors.is_empty() && regs.len() == 1 {
        return Err(errors[0]["error"].as_str().unwrap_or("").to_string());
    }
    Ok(json!({ "addons": addons, "errors": errors }))
}

pub fn registry_list() -> Value {
    let installed: Vec<(String, String)> = installed_ids().into_iter().filter_map(|id| load(&id).ok().map(|(_, st)| (id, st.source))).collect();
    let list: Vec<Value> = registries()
        .iter()
        .map(|r| {
            let addons: Vec<&String> = installed.iter().filter(|(_, s)| source_registry(s) == Some(r.id.as_str())).map(|(id, _)| id).collect();
            json!({ "id": r.id, "name": r.name, "url": r.url, "keys": r.keys, "official": r.id == OFFICIAL, "added_at": r.added_at, "installed": addons })
        })
        .collect();
    Value::Array(list)
}

/// Adds a third-party catalog after checking that its index is signed by the given key.
pub async fn registry_add(name: &str, url: &str, key: &str) -> Result<Value, String> {
    ensure_root()?;
    let name = name.trim();
    let url = url.trim().trim_end_matches('/');
    let key = key.trim().to_lowercase();
    if name.is_empty() || name.chars().count() > 60 || name.chars().any(|c| c.is_control()) {
        return Err("Give the source a name (60 characters at most)".into());
    }
    if !url.starts_with("https://") || url.len() > 300 || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("The source address must start with https://".into());
    }
    if key.len() != 64 || unhex(&key).is_none() {
        return Err("The public key is 64 hexadecimal characters".into());
    }
    let mut list = extra_registries();
    if registries().iter().any(|r| r.url == url) {
        return Err("This source is already added".into());
    }
    if official_keys().contains(&key) {
        return Err("This is the official key; the official source is already there".into());
    }
    if list.len() >= 20 {
        return Err("20 sources at most".into());
    }
    let mut slug: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    slug = slug.trim_matches('-').chars().take(24).collect();
    if slug.is_empty() || !slug.as_bytes()[0].is_ascii_lowercase() {
        slug = format!("c-{slug}");
    }
    let mut id = slug.clone();
    let mut n = 2;
    while id == OFFICIAL || list.iter().any(|r| r.id == id) {
        id = format!("{slug}-{n}");
        n += 1;
    }
    let reg = Registry { id, name: name.to_string(), url: url.to_string(), keys: vec![key], added_at: now() };
    let index = fetch_index(&reg).await.map_err(|e| format!("Could not add this source: {e}"))?;
    let count = index["addons"].as_array().map(|a| a.len()).unwrap_or(0);
    list.push(reg.clone());
    save_registries(&list)?;
    Ok(json!({ "id": reg.id, "name": reg.name, "addons": count }))
}

pub fn registry_remove(id: &str) -> Result<Value, String> {
    ensure_root()?;
    if id == OFFICIAL {
        return Err("The official source can't be removed".into());
    }
    let mut list = extra_registries();
    let before = list.len();
    list.retain(|r| r.id != id);
    if list.len() == before {
        return Err("Unknown source".into());
    }
    save_registries(&list)?;
    let _ = std::fs::remove_dir_all(Path::new(ROOT).join("cache").join(format!("registry-{id}")));
    Ok(json!({ "ok": true }))
}

fn sha256_file(p: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let data = std::fs::read(p).map_err(|e| e.to_string())?;
    Ok(util::hex(&Sha256::digest(&data)))
}

/// Lists an archive and refuses links, absolute paths and "..".
async fn check_archive(file: &Path) -> Result<(), String> {
    let o = Command::new("tar").arg("-tvzf").arg(file).env("LC_ALL", "C").output().await.map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err("The addon archive is damaged".into());
    }
    for line in String::from_utf8_lossy(&o.stdout).lines() {
        let kind = line.chars().next().unwrap_or('?');
        if kind != '-' && kind != 'd' {
            return Err("The addon archive contains links or special files".into());
        }
    }
    let o = Command::new("tar").arg("-tzf").arg(file).output().await.map_err(|e| e.to_string())?;
    for name in String::from_utf8_lossy(&o.stdout).lines() {
        let n = name.trim_start_matches("./");
        if name.starts_with('/') || n.split('/').any(|s| s == "..") {
            return Err("The addon archive contains unsafe paths".into());
        }
    }
    Ok(())
}

/// Copies a folder tree, skipping links.
fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        let ft = e.file_type().map_err(|e| e.to_string())?;
        let dest = to.join(e.file_name());
        if ft.is_dir() {
            copy_tree(&e.path(), &dest)?;
        } else if ft.is_file() {
            std::fs::copy(e.path(), &dest).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn lock_down(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::process::Command::new("chown").args(["-R", "root:root"]).arg(dir).status();
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
}

/// Moves a staged addon into place and runs its install script.
async fn activate(staged: &Path, source: &str) -> Result<Value, String> {
    let fam = family();
    let m = read_manifest(staged)?;
    validate(&m, staged, fam)?;
    let missing: Vec<&String> = m.requires.iter().filter(|r| !dir_of(r).join("addon.toml").exists()).collect();
    if !missing.is_empty() {
        let _ = std::fs::remove_dir_all(staged);
        return Err(format!("Install {} first", missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
    }
    lock_down(staged);
    let dest = dir_of(&m.id);
    let old = Path::new(ROOT).join("cache").join(format!("{}.previous", m.id));
    let _ = std::fs::remove_dir_all(&old);
    let upgrade = dest.exists();
    if upgrade {
        std::fs::rename(&dest, &old).map_err(|e| e.to_string())?;
    }
    std::fs::rename(staged, &dest).map_err(|e| e.to_string())?;

    let mut state = load_state(&m.id).unwrap_or(State { enabled: true, ..Default::default() });
    let settings = check_settings(&m, &Map::new(), &state.settings).unwrap_or_default();
    let mut log = String::new();
    let ports = crate::ports::resolve(&m.ports, &settings);
    if !upgrade
        && let Err(e) = crate::ports::check_free(&ports, &m.port_owners).await {
            let _ = std::fs::remove_dir_all(&dest);
            return Err(e);
        }
    if let Some(s) = &m.scripts.install {
        let env = [("LP_UPGRADE", if upgrade { "1".to_string() } else { "0".to_string() })];
        let r = run_script(&m, s, &settings, &env, &json!({ "settings": settings }), Duration::from_secs(900)).await;
        log.push_str(&r.output);
        if !r.ok {
            let _ = std::fs::remove_dir_all(&dest);
            if upgrade {
                let _ = std::fs::rename(&old, &dest);
            }
            return Err(format!("The install script failed:\n{}", r.output));
        }
    }
    let _ = std::fs::remove_dir_all(&old);
    crate::agent::isolate_homes().await;
    log.push_str(&crate::ports::open(&ports).await);
    state.settings = settings;
    state.source = source.to_string();
    state.installed_at = now();
    save_state(&m.id, &state)?;
    if !upgrade && !m.settings.is_empty()
        && let Some(s) = &m.scripts.configure {
            let r = run_script(&m, s, &state.settings, &[], &json!({ "settings": state.settings }), Duration::from_secs(300)).await;
            log.push_str(&format!("\n{}", r.output));
        }
    Ok(json!({ "id": m.id, "version": m.version, "upgrade": upgrade, "log": log.trim() }))
}

pub async fn install_from_registry(id: &str, registry: &str) -> Result<Value, String> {
    ensure_root()?;
    if !valid_id(id) {
        return Err("Invalid addon id".into());
    }
    let reg = registries().into_iter().find(|r| r.id == registry).ok_or("Unknown source")?;
    if reg.id != OFFICIAL {
        let official = registries().into_iter().next().ok_or("Unknown source")?;
        let off = fetch_index(&official).await.map_err(|e| format!("Could not check the official addon names: {e}"))?;
        if off["addons"].as_array().is_some_and(|l| l.iter().any(|a| a["id"].as_str() == Some(id))) {
            return Err(format!("{id} is an official addon name, so {} can't provide it", reg.name));
        }
    }
    // An addon updates only from the catalog it came from.
    if let Ok((_, st)) = load(id) {
        let from = source_registry(&st.source);
        if from != Some(reg.id.as_str()) {
            let other = match from {
                Some(r) => registries().into_iter().find(|x| x.id == r).map(|x| x.name).unwrap_or_else(|| r.to_string()),
                None => "a local folder".to_string(),
            };
            return Err(format!("{id} is installed from {other}. Remove it first to install it from {}.", reg.name));
        }
    }
    let cat = fetch_index(&reg).await.map_err(|e| format!("{e}. Nothing was installed."))?;
    let entry = cat["addons"]
        .as_array()
        .and_then(|l| l.iter().find(|a| a["id"].as_str() == Some(id)))
        .cloned()
        .ok_or("This addon is not in the registry")?;
    if entry["compatible"] != json!(true) {
        return Err("This addon does not support this system or litePanel version".into());
    }
    // What it needs is installed first, from the same catalog (or the official one), so a new
    // server needs nothing set up by hand: installing phpMyAdmin brings nginx, PHP and MariaDB.
    let mut first = String::new();
    for r in entry["requires"].as_array().into_iter().flatten().filter_map(|x| x.as_str()) {
        if !valid_id(r) || r == id {
            return Err("Invalid requires list".into());
        }
        if dir_of(r).join("addon.toml").exists() {
            continue;
        }
        let v = match Box::pin(install_from_registry(r, registry)).await {
            Err(e) if registry != OFFICIAL && e.contains("not in the registry") => Box::pin(install_from_registry(r, OFFICIAL)).await,
            other => other,
        }
        .map_err(|e| format!("{r} is needed by {id} but could not be installed: {e}"))?;
        first.push_str(&format!("Installed {r} {} first ({id} needs it).\n", v["version"].as_str().unwrap_or("")));
    }
    let url = entry["url"].as_str().ok_or("The registry entry has no download")?;
    let url = if url.starts_with("https://") { url.to_string() } else { format!("{}/{}", reg.url, url.trim_start_matches('/')) };
    let want = entry["sha256"].as_str().unwrap_or("").to_lowercase();
    let file = Path::new(ROOT).join("cache").join(format!("{id}.tar.gz"));
    fetch(&url, &file, 50 << 20).await?;
    let got = sha256_file(&file)?;
    if want.len() != 64 || got != want {
        let _ = std::fs::remove_file(&file);
        return Err("The downloaded addon does not match the signed registry. Nothing was installed.".into());
    }
    check_archive(&file).await?;
    let staged = Path::new(ROOT).join("cache").join(format!("{id}.new"));
    let _ = std::fs::remove_dir_all(&staged);
    std::fs::create_dir_all(&staged).map_err(|e| e.to_string())?;
    let o = Command::new("tar")
        .args(["-xzf"])
        .arg(&file)
        .args(["--no-same-owner", "--no-same-permissions", "-C"])
        .arg(&staged)
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&file);
    if !o.status.success() {
        return Err("Could not unpack the addon".into());
    }
    let m = read_manifest(&staged)?;
    if m.id != id || Some(m.version.as_str()) != entry["version"].as_str() {
        let _ = std::fs::remove_dir_all(&staged);
        return Err("The addon archive does not match the registry entry".into());
    }
    let mut v = activate(&staged, &format!("registry:{}", reg.id)).await?;
    if !first.is_empty() {
        let log = format!("{first}\n{}", v["log"].as_str().unwrap_or(""));
        v["log"] = json!(log.trim());
    }
    Ok(v)
}

/// Installs an addon from a local folder. Root only (the CLI), for development.
pub async fn install_from_dir(src: &Path) -> Result<Value, String> {
    ensure_root()?;
    let m = read_manifest(src)?;
    if !valid_id(&m.id) {
        return Err("Invalid addon id".into());
    }
    let staged = Path::new(ROOT).join("cache").join(format!("{}.new", m.id));
    let _ = std::fs::remove_dir_all(&staged);
    copy_tree(src, &staged)?;
    activate(&staged, "local").await
}

pub async fn uninstall(id: &str) -> Result<Value, String> {
    let (m, st) = load(id)?;
    let users: Vec<String> = installed_ids().into_iter().filter(|o| o != id).filter(|o| load(o).map(|(om, _)| om.requires.iter().any(|r| r == id)).unwrap_or(false)).collect();
    if !users.is_empty() {
        return Err(format!("Remove {} first: {} need{} it", users.join(", "), users.join(", "), if users.len() == 1 { "s" } else { "" }));
    }
    let mut log = String::new();
    if let Some(s) = &m.scripts.uninstall {
        let r = run_script(&m, s, &st.settings, &[], &json!({ "settings": st.settings }), Duration::from_secs(600)).await;
        log = r.output;
        if !r.ok {
            return Err(format!("The uninstall script failed:\n{log}"));
        }
    }
    let _ = std::fs::remove_dir_all(dir_of(id));
    let _ = std::fs::remove_file(state_path(id));
    let _ = std::fs::remove_dir_all(data_dir(id));
    Ok(json!({ "log": log }))
}

pub fn load(id: &str) -> Result<(Manifest, State), String> {
    if !valid_id(id) {
        return Err("Invalid addon id".into());
    }
    let dir = dir_of(id);
    let m = read_manifest(&dir).map_err(|_| "This addon is not installed".to_string())?;
    Ok((m, load_state(id).unwrap_or_default()))
}

// ---------- listing, settings, actions, hooks ----------

async fn unit_state(unit: &str) -> String {
    match Command::new("systemctl").args(["is-active", unit]).output().await {
        Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        Err(_) => "unknown".into(),
    }
}

fn public_settings(m: &Manifest, st: &State) -> Map<String, Value> {
    // Never send saved passwords back to the browser.
    let mut out = st.settings.clone();
    for s in &m.settings {
        if s.kind == "password" {
            let set = out.get(&s.key).and_then(|v| v.as_str()).is_some_and(|v| !v.is_empty());
            out.insert(s.key.clone(), json!(if set { "********" } else { "" }));
        }
    }
    out
}

pub async fn list() -> Result<Value, String> {
    let mut out = Vec::new();
    for id in installed_ids() {
        let Ok((m, st)) = load(&id) else { continue };
        let mut services = Vec::new();
        for u in &m.services {
            services.push(json!({ "unit": u, "active": unit_state(u).await }));
        }
        out.push(json!({
            "id": m.id, "name": m.name, "version": m.version, "description": m.description,
            "author": m.author, "homepage": m.homepage, "category": m.category, "logo": m.logo, "publisher": m.publisher,
            "permissions": m.permissions, "settings_schema": m.settings,
            "actions": m.actions.iter().map(|a| json!({ "id": a.id, "label": a.label, "confirm": a.confirm, "danger": a.danger })).collect::<Vec<_>>(),
            "hooks": m.hooks.keys().collect::<Vec<_>>(), "requires": m.requires,
            "enabled": st.enabled, "settings": public_settings(&m, &st),
            "installed_at": st.installed_at, "source": st.source, "services": services,
            "translations": m.translations, "limits": m.limits,
            "registry": source_registry(&st.source),
        }));
    }
    Ok(Value::Array(out))
}

pub async fn set_enabled(id: &str, enabled: bool) -> Result<Value, String> {
    let (m, mut st) = load(id)?;
    let script = if enabled { &m.scripts.enable } else { &m.scripts.disable };
    let mut log = String::new();
    if let Some(s) = script {
        let r = run_script(&m, s, &st.settings, &[], &json!({ "settings": st.settings }), Duration::from_secs(300)).await;
        log = r.output;
        if !r.ok {
            return Err(format!("The {} script failed:\n{log}", if enabled { "enable" } else { "disable" }));
        }
    }
    st.enabled = enabled;
    save_state(id, &st)?;
    Ok(json!({ "log": log }))
}

pub async fn configure(id: &str, input: Map<String, Value>) -> Result<Value, String> {
    let (m, mut st) = load(id)?;
    let settings = check_settings(&m, &input, &st.settings)?;
    let mut log = String::new();
    if let Some(s) = &m.scripts.configure {
        let r = run_script(&m, s, &settings, &[], &json!({ "settings": settings }), Duration::from_secs(300)).await;
        log = r.output;
        if !r.ok {
            return Err(format!("The new settings were not applied:\n{log}"));
        }
    }
    st.settings = settings;
    save_state(id, &st)?;
    Ok(json!({ "log": log }))
}

pub async fn action(id: &str, action: &str) -> Result<Value, String> {
    let (m, st) = load(id)?;
    let a = m.actions.iter().find(|a| a.id == action).ok_or("Unknown action")?.clone();
    let r = run_script(&m, &a.script, &st.settings, &[("LP_ACTION", a.id.clone())], &json!({ "settings": st.settings }), Duration::from_secs(300)).await;
    Ok(json!({ "ok": r.ok, "output": r.output }))
}

/// An incoming webhook: runs the addon's `webhook` script with the token, the signature headers
/// (LP_HOOK_*) and the body on stdin. The script decides whether the request is genuine.
pub async fn webhook(id: &str, token: &str, headers: &[(String, String)], body: String) -> Result<Value, String> {
    if !valid_id(id) || !crate::panel::hook::valid_token(token) {
        return Err("Bad webhook address".into());
    }
    let (m, st) = load(id).map_err(|_| "No such addon".to_string())?;
    let script = m.webhook.clone().filter(|_| st.enabled).ok_or("This addon does not take webhooks")?;
    let mut env: Vec<(&str, String)> = vec![("LP_TOKEN", token.to_string())];
    for (k, v) in headers {
        let name = match k.as_str() {
            "x-hub-signature-256" => "LP_HOOK_SIGNATURE",
            "x-gitlab-token" => "LP_HOOK_GITLAB_TOKEN",
            "x-gitea-signature" => "LP_HOOK_GITEA_SIGNATURE",
            "x-github-event" | "x-gitlab-event" | "x-gitea-event" => "LP_HOOK_EVENT",
            _ => continue,
        };
        env.push((name, v.clone()));
    }
    let r = run_script_raw(&m, &script, &st.settings, &env, body.into_bytes(), Duration::from_secs(60)).await;
    Ok(json!({ "ok": r.ok, "output": r.output }))
}

/// Runs every enabled addon's hook for an event, one after another.
pub async fn hooks(event: &str, data: Value) -> Result<Value, String> {
    if !EVENTS.contains(&event) {
        return Err("Unknown event".into());
    }
    // Event data as plain variables too: LP_EVENT_DOMAIN, LP_EVENT_USERNAME...
    // Lists are joined with spaces; nested objects stay in the JSON on stdin.
    let mut env: Vec<(String, String)> = vec![("LP_EVENT".into(), event.to_string())];
    if let Some(obj) = data.as_object() {
        for (k, v) in obj {
            if !k.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
                continue;
            }
            let val = match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                Value::Bool(b) => if *b { "1".into() } else { "0".into() },
                Value::Null => String::new(),
                Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>().join(" "),
                Value::Object(_) => continue,
            };
            env.push((format!("LP_EVENT_{}", k.to_uppercase()), val));
        }
    }
    let mut addons: Vec<(Manifest, State)> = installed_ids().into_iter().filter_map(|id| load(&id).ok()).filter(|(_, st)| st.enabled).collect();
    addons.sort_by(|a, b| (a.0.order, &a.0.id).cmp(&(b.0.order, &b.0.id)));
    let mut results = Vec::new();
    for (m, st) in addons {
        let Some(script) = m.hooks.get(event) else { continue };
        let body = json!({ "event": event, "data": data, "settings": st.settings });
        let env_ref: Vec<(&str, String)> = env.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        // Backups of big accounts take time; other events are quick.
        let limit = if event.starts_with("backup.") { 4 * 3600 } else { 180 };
        let r = run_script(&m, script, &st.settings, &env_ref, &body, Duration::from_secs(limit)).await;
        results.push(json!({ "addon": m.id, "name": m.name, "ok": r.ok, "output": r.output }));
    }
    Ok(Value::Array(results))
}


// ---------- addon pages for hosting accounts ----------

/// Every page that enabled addons offer to hosting accounts (scripts left out).
pub fn resources() -> Result<Value, String> {
    let mut out = Vec::new();
    for id in installed_ids() {
        let Ok((m, st)) = load(&id) else { continue };
        if !st.enabled {
            continue;
        }
        for r in &m.resources {
            out.push(json!({
                "addon": m.id, "addon_name": m.name, "category": m.category, "translations": m.translations, "id": r.id, "scope": r.scope, "label": r.label, "description": r.description,
                "icon": r.icon, "logo": r.logo, "columns": r.columns, "fields": r.fields, "create_label": r.create_label, "create_confirm": r.create_confirm,
                "can_create": r.create.is_some(), "can_delete": r.delete.is_some(), "delete_confirm": r.delete_confirm, "open": r.open,
                "row_actions": r.row_actions.iter().map(|a| json!({ "id": a.id, "label": a.label, "confirm": a.confirm, "danger": a.danger, "fields": a.fields, "icon": a.icon, "open": a.open, "when": a.when })).collect::<Vec<_>>(),
            }));
        }
    }
    Ok(Value::Array(out))
}

/// File manager tools of the enabled addons: [{ "addon", "tool" }].
pub fn file_tools() -> Result<Value, String> {
    let mut out = Vec::new();
    for id in installed_ids() {
        let Ok((m, st)) = load(&id) else { continue };
        if !st.enabled {
            continue;
        }
        for p in &m.provides {
            // File tools by name ("zip"), panel features with their prefix ("panel:firewall").
            if let Some(t) = p.strip_prefix("files:") {
                out.push(json!({ "addon": m.id, "tool": t }));
            } else if p.starts_with("panel:") {
                out.push(json!({ "addon": m.id, "tool": p }));
            }
        }
    }
    Ok(Value::Array(out))
}

/// An empty user means the admin: admin pages need it, account pages refuse it.
fn find_res(addon: &str, res: &str, user: &str) -> Result<(Manifest, State, Resource), String> {
    let (m, st) = load(addon)?;
    if !st.enabled {
        return Err("This addon is turned off".into());
    }
    let r = m.resources.iter().find(|r| r.id == res).cloned().ok_or("Unknown page")?;
    if (r.scope == "admin") != user.is_empty() {
        return Err("This page is not available here".into());
    }
    Ok((m, st, r))
}

/// Checks form inputs against the field list. Returns LP_INPUT_* variables.
pub fn check_inputs(fields: &[Field], inputs: &Map<String, Value>, domains: &[String]) -> Result<Vec<(String, String)>, String> {
    let mut env = Vec::new();
    for f in fields {
        let v = inputs.get(&f.key).cloned().unwrap_or_else(|| f.default.clone());
        let text = match &v {
            Value::String(s) => if f.kind == "textarea" { s.trim_end().to_string() } else { s.trim().to_string() },
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => if *b { "1".into() } else { "0".into() },
            Value::Null => String::new(),
            _ => return Err(format!("{} is not valid", f.label)),
        };
        if text.is_empty() {
            if f.required {
                return Err(format!("{} is required", f.label));
            }
            env.push((format!("LP_INPUT_{}", f.key.to_uppercase()), String::new()));
            continue;
        }
        let multi = f.kind == "textarea";
        let max = f.max_length.unwrap_or(if multi { 20000 } else { 255 }).min(100_000);
        if text.len() > max || (!multi && text.contains('\n')) || text.contains('\0') {
            return Err(format!("{} is too long or has invalid characters", f.label));
        }
        let ok = match f.kind.as_str() {
            "name" => text.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-'),
            "number" => text.parse::<f64>().map(|n| !f.min.is_some_and(|m| n < m) && !f.max.is_some_and(|m| n > m)).unwrap_or(false),
            "select" => f.options.contains(&text),
            "domain" => domains.contains(&text),
            "bool" => text == "1" || text == "0",
            "password" => text.len() >= 8,
            "textarea" => text.chars().all(|c| !c.is_control() || c == '\n' || c == '\t' || c == '\r'),
            _ => text.chars().all(|c| !c.is_control()),
        };
        if !ok {
            return Err(match f.kind.as_str() {
                "name" => format!("{}: use lowercase letters, digits, - and _", f.label),
                "password" => format!("{} needs at least 8 characters", f.label),
                "domain" => format!("Pick one of your domains for {}", f.label),
                _ => format!("{} is not valid", f.label),
            });
        }
        env.push((format!("LP_INPUT_{}", f.key.to_uppercase()), text));
    }
    Ok(env)
}

async fn res_run(m: &Manifest, st: &State, script: &str, user: &str, domains: &[String], limits: &BTreeMap<String, i64>, extra: Vec<(String, String)>) -> Result<String, String> {
    let mut env: Vec<(String, String)> = vec![
        ("LP_USER".into(), user.to_string()),
        ("LP_ROLE".into(), if user.is_empty() { "admin".into() } else { "user".into() }),
        ("LP_HOME".into(), if user.is_empty() { String::new() } else { format!("/home/{user}") }),
        ("LP_DOMAINS".into(), domains.iter().filter(|d| util::valid_domain(d)).cloned().collect::<Vec<_>>().join(" ")),
    ];
    // Only the limits this addon declares; empty means unlimited.
    for l in &m.limits {
        let n = limits.get(&l.id).copied().unwrap_or(0);
        env.push((format!("LP_LIMIT_{}", l.id.to_uppercase()), if n > 0 { n.to_string() } else { String::new() }));
    }
    env.extend(extra);
    let env_ref: Vec<(&str, String)> = env.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    let r = run_script(m, script, &st.settings, &env_ref, &json!({ "user": user, "settings": st.settings }), Duration::from_secs(120)).await;
    if r.ok { Ok(r.output) } else { Err(if r.output.trim().is_empty() { "The addon reported an error".into() } else { r.output }) }
}

pub async fn res_list(addon: &str, res: &str, user: &str, domains: &[String], limits: &BTreeMap<String, i64>) -> Result<Value, String> {
    let (m, st, r) = find_res(addon, res, user)?;
    let out = res_run(&m, &st, &r.list, user, domains, limits, vec![]).await?;
    let rows: Value = serde_json::from_str(out.trim()).map_err(|_| "The addon returned a list the panel can't read".to_string())?;
    if !rows.is_array() {
        return Err("The addon returned a list the panel can't read".into());
    }
    Ok(rows)
}

pub async fn res_create(addon: &str, res: &str, user: &str, inputs: Map<String, Value>, domains: &[String], limits: &BTreeMap<String, i64>) -> Result<Value, String> {
    let (m, st, r) = find_res(addon, res, user)?;
    let script = r.create.clone().ok_or("This page has no create form")?;
    let env = check_inputs(&r.fields, &inputs, domains)?;
    let out = res_run(&m, &st, &script, user, domains, limits, env).await?;
    Ok(json!({ "message": out.trim() }))
}

fn valid_row_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 300 && id.bytes().all(|c| c.is_ascii_alphanumeric() || b"._:@-+=/ ".contains(&c))
}

pub async fn res_delete(addon: &str, res: &str, user: &str, id: &str, domains: &[String], limits: &BTreeMap<String, i64>) -> Result<Value, String> {
    let (m, st, r) = find_res(addon, res, user)?;
    let script = r.delete.clone().ok_or("Items on this page cannot be deleted")?;
    if !valid_row_id(id) {
        return Err("Invalid item".into());
    }
    let out = res_run(&m, &st, &script, user, domains, limits, vec![("LP_ROW_ID".into(), id.to_string())]).await?;
    Ok(json!({ "message": out.trim() }))
}

#[allow(clippy::too_many_arguments)] // one per field of the agent request
pub async fn res_action(addon: &str, res: &str, user: &str, id: &str, action: &str, inputs: Map<String, Value>, domains: &[String], limits: &BTreeMap<String, i64>) -> Result<Value, String> {
    let (m, st, r) = find_res(addon, res, user)?;
    let a = r.row_actions.iter().find(|a| a.id == action).cloned().ok_or("Unknown action")?;
    if !valid_row_id(id) {
        return Err("Invalid item".into());
    }
    let mut env = check_inputs(&a.fields, &inputs, domains)?;
    env.push(("LP_ROW_ID".into(), id.to_string()));
    env.push(("LP_ACTION".into(), a.id.clone()));
    let out = res_run(&m, &st, &a.script, user, domains, limits, env).await?;
    Ok(json!({ "message": out.trim() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(version_ok(">=0.2.0", "0.2.0"));
        assert!(version_ok(">=0.2.0, <1.0.0", "0.9.3"));
        assert!(!version_ok(">=0.3.0", "0.2.9"));
        assert!(!version_ok("<1.0.0", "1.0.0"));
        assert!(version_ok("", "0.2.0"));
        assert!(parse_version("1.2").is_none());
    }

    #[test]
    fn paths_and_ids() {
        assert!(safe_rel("hooks/domain-added.sh"));
        assert!(!safe_rel("../x.sh"));
        assert!(!safe_rel("/etc/passwd"));
        assert!(!safe_rel("a/./b.sh"));
        assert!(valid_id("fail2ban"));
        assert!(!valid_id("Fail2ban"));
        assert!(!valid_id("x"));
    }

    #[test]
    fn settings_rules() {
        let m: Manifest = toml::from_str(
            r#"
            id = "demo"
            name = "Demo"
            version = "1.0.0"
            [[settings]]
            key = "maxretry"
            label = "Max retries"
            type = "number"
            default = 5
            min = 1
            max = 50
            [[settings]]
            key = "mode"
            label = "Mode"
            type = "select"
            options = ["a", "b"]
            default = "a"
            [[settings]]
            key = "token"
            label = "Token"
            type = "password"
            "#,
        )
        .unwrap();
        let s = check_settings(&m, &Map::new(), &Map::new()).unwrap();
        assert_eq!(s["maxretry"], json!(5.0));
        assert_eq!(s["mode"], json!("a"));
        let mut bad = Map::new();
        bad.insert("maxretry".into(), json!(500));
        assert!(check_settings(&m, &bad, &Map::new()).is_err());
        let mut old = Map::new();
        old.insert("token".into(), json!("secret"));
        let mut keep = Map::new();
        keep.insert("token".into(), json!(""));
        assert_eq!(check_settings(&m, &keep, &old).unwrap()["token"], json!("secret"));
    }

    #[test]
    fn signatures() {
        use ring::signature::{Ed25519KeyPair, KeyPair};
        let rng = ring::rand::SystemRandom::new();
        let pk8 = Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        let kp = Ed25519KeyPair::from_pkcs8(pk8.as_ref()).unwrap();
        let sig = util::hex(kp.sign(b"index").as_ref());
        let mine = util::hex(kp.public_key().as_ref());
        let other = util::hex(Ed25519KeyPair::from_pkcs8(Ed25519KeyPair::generate_pkcs8(&rng).unwrap().as_ref()).unwrap().public_key().as_ref());
        // A source is trusted only with its own keys.
        assert!(verify_with(std::slice::from_ref(&mine), b"index", &sig));
        assert!(verify_with(&["zz".into(), mine.clone()], b"index", &sig));
        assert!(!verify_with(std::slice::from_ref(&other), b"index", &sig));
        assert!(!verify_with(&official_keys(), b"index", &sig));
        assert!(!verify_with(&[mine], b"index2", &sig));
        assert!(!verify_with(&[other], b"index", "not hex"));
    }

    #[test]
    fn limit_ids() {
        assert!(valid_limit_id("vps"));
        assert!(valid_limit_id("db_users"));
        assert!(!valid_limit_id("my-vps"));
        assert!(!valid_limit_id("VPS"));
        assert!(!valid_limit_id("v"));
    }

    #[test]
    fn sources() {
        assert_eq!(source_registry("registry"), Some("official"));
        assert_eq!(source_registry("registry:acme"), Some("acme"));
        assert_eq!(source_registry("local"), None);
    }
}
