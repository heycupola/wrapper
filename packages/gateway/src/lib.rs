//! On-demand gateway for paired devices. Only the CLI may prompt or install a tunnel helper.
//!
//! [`run`] serves the device channel and the local control API described in
//! `packages/protocol/GATEWAY.md`; the control API response bodies are the
//! types re-exported from [`api`].

mod addresses;
pub mod api;
mod channel;
mod control;
mod daemon;
mod gateway;
mod outbox;
mod pairing;
mod registry;
mod store;
#[cfg(test)]
mod tests;
mod tunnel;
mod util;

pub use api::{
    ControlError, DeviceInfo, GatewayStatus, PairingInfo, PairingStatus, PairingTicket, Role,
    SessionInfo, TunnelInfo, TunnelStatus,
};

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

/// Serves until SIGINT, SIGTERM, `POST /v1/stop`, or `idle_timeout` with
/// nothing shared, no pairing window and no connected device.
/// `<state_dir>/gateway.json` exists while it is listening and is removed on
/// the way out. Fails if another gateway holds `<state_dir>/gateway.lock`.
/// Needs a Tokio runtime with IO and time enabled; a current-thread one is enough.
pub async fn run(opts: GatewayOptions) -> Result<()> {
    daemon::run_with(opts, gateway::Tuning::default()).await
}
