//! The fixed list of operations the root agent accepts, and the client the
//! panel uses to call it. One JSON line in, one JSON line out, per connection.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Req {
    Ping,
    SystemInfo,
    UserCreate { name: String },
    UserDelete { name: String },
    UserSuspend { name: String },
    UserUnsuspend { name: String },
    UserLimits { name: String, disk_mb: u64, inodes: u64, cpu_pct: u32, ram_mb: u64 },
    ServiceList,
    /// Services the server already runs (web, database, mail, DNS, firewall), for the setup wizard.
    DetectServices,
    ServiceAction { unit: String, action: String },
    ServiceLogs { unit: String, lines: u32 },
    FirewallStatus,
    FirewallApply {
        enabled: bool,
        tcp: Vec<u16>,
        udp: Vec<u16>,
        blocked: Vec<String>,
        /// Live for a minute only: reverted unless FirewallConfirm comes first.
        #[serde(default)]
        trial: bool,
    },
    FirewallConfirm,
    PanelVersions,
    PanelUpdate { version: String },
    PanelRollback { version: String },
    /// Opens a terminal; the connection then carries the session (see agent::terminal).
    /// kind: "user" (the account's shell), "vps" (inside its container), "root" (admin).
    TermOpen { kind: String, user: String, vps: String, cols: u16, rows: u16 },
    FirewallRevert,
    UpdatesCheck,
    UpdatesApply { packages: Vec<String> },
    SetHostname { name: String },
    SetPanelPort { port: u16 },
    RestartPanel,
    Reboot,
    AddonList,
    AddonCatalog,
    AddonInstall {
        id: String,
        #[serde(default = "official")]
        registry: String,
    },
    AddonRegistries,
    AddonRegistryAdd { name: String, url: String, key: String },
    AddonRegistryRemove { id: String },
    AddonUninstall { id: String },
    AddonEnable { id: String, enabled: bool },
    AddonConfigure { id: String, settings: serde_json::Map<String, Value> },
    AddonAction { id: String, action: String },
    AddonHooks { event: String, data: Value },
    /// An incoming webhook for an addon (see panel::hook): the addon's `webhook` script judges it.
    AddonWebhook { addon: String, token: String, headers: Vec<(String, String)>, body: String },
    FsOp { user: String, req: Value },
    FsUpload { user: String, tmp: String, dir: String, name: String, overwrite: bool },
    FsDownload { user: String, path: String },
    AddonResources,
    /// Disk space and files an account uses (from its quota).
    UserUsage { name: String },
    /// Disk use of several accounts at once (for the cached usage the panel shows to managers).
    UsageAll { names: Vec<String> },
    /// Reads the sites' nginx access logs from where the panel stopped last time and adds up
    /// the bytes sent. `pos`: [domain, inode, offset] per site.
    TrafficScan { pos: Vec<(String, u64, u64)> },
    /// File manager tools of the enabled addons.
    AddonTools,
    /// `limits`: the account's package limits for addon resources ({"vps": 2}).
    AddonResList { addon: String, res: String, user: String, domains: Vec<String>, #[serde(default)] limits: BTreeMap<String, i64> },
    AddonResCreate { addon: String, res: String, user: String, inputs: serde_json::Map<String, Value>, domains: Vec<String>, #[serde(default)] limits: BTreeMap<String, i64> },
    AddonResDelete { addon: String, res: String, user: String, id: String, domains: Vec<String>, #[serde(default)] limits: BTreeMap<String, i64> },
    AddonResAction { addon: String, res: String, user: String, id: String, action: String, inputs: serde_json::Map<String, Value>, domains: Vec<String>, #[serde(default)] limits: BTreeMap<String, i64> },
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Resp {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub data: Value,
}

impl Resp {
    pub fn ok(data: Value) -> Self {
        Resp { ok: true, error: None, data }
    }
    pub fn err(msg: impl Into<String>) -> Self {
        Resp { ok: false, error: Some(msg.into()), data: Value::Null }
    }
}

/// Calls the agent. Long operations (updates) need a long timeout.
pub async fn call(req: &Req, timeout: Duration) -> Result<Value, String> {
    let fut = async {
        let stream = UnixStream::connect(crate::util::AGENT_SOCK)
            .await
            .map_err(|e| format!("The system agent is not reachable: {e}"))?;
        let (r, mut w) = stream.into_split();
        let mut line = serde_json::to_vec(req).map_err(|e| e.to_string())?;
        line.push(b'\n');
        w.write_all(&line).await.map_err(|e| e.to_string())?;
        let mut out = String::new();
        BufReader::new(r).read_line(&mut out).await.map_err(|e| e.to_string())?;
        let resp: Resp = serde_json::from_str(&out).map_err(|_| "Bad reply from the agent".to_string())?;
        if resp.ok {
            Ok(resp.data)
        } else {
            Err(resp.error.unwrap_or_else(|| "Agent error".into()))
        }
    };
    match tokio::time::timeout(timeout, fut).await {
        Ok(r) => r,
        Err(_) => Err("The system agent timed out".into()),
    }
}

pub async fn quick(req: Req) -> Result<Value, String> {
    call(&req, Duration::from_secs(30)).await
}

fn official() -> String {
    "official".into()
}
