//! On-demand gateway for paired devices. Only the CLI may prompt or install a tunnel helper.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct GatewayOptions {
    /// Per-user directory containing sessions.json and gateway.json.
    pub state_dir: PathBuf,
    /// Directory containing identity.json and devices.json (<config>/gateway).
    pub data_dir: PathBuf,
    pub bind: SocketAddr,
    pub name: String,
    pub hosts: Vec<String>,
    pub tunnel_enabled: bool,
    /// Resolve an installed helper in PATH or the given data_dir, never download.
    pub cloudflared: fn(&Path) -> Result<Option<PathBuf>>,
    pub idle_timeout: Duration,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GatewayState {
    pub pid: u32,
    pub port: u16,
    pub started_at: String,
    pub version: String,
    pub control_port: u16,
    pub control_token: String,
}
