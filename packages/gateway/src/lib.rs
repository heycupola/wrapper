//! On-demand gateway for paired devices. Only the CLI may prompt or install a tunnel helper.
//!
//! [`run`] serves the device channel and the local control API described in
//! `packages/protocol/GATEWAY.md`; the control API response bodies are the
//! types re-exported from [`api`].

mod addresses;
mod answer;
pub mod api;
mod channel;
mod control;
mod daemon;
mod gateway;
mod outbox;
mod pairing;
mod push;
pub mod question;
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
    /// Per-user directory containing sessions-direct.json and gateway.json.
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
    /// Where notifications for devices go (section 4.5). `None` turns them off.
    pub push_relay: Option<String>,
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

/// Inspect or revoke a pairing without opening a network listener. Taking the
/// daemon's lock also closes the race with a concurrent `wrapper share`.
pub fn offline_devices(
    state_dir: &Path,
    data_dir: &Path,
    revoke: Option<&str>,
) -> Result<Vec<DeviceInfo>> {
    if !data_dir.try_exists()? && revoke.is_none() {
        return Ok(Vec::new());
    }
    wrapper_state::private_dir(state_dir)?;
    let lock = wrapper_state::lock_file(&state_dir.join("gateway.lock"))?;
    lock.try_lock()
        .map_err(|_| anyhow::anyhow!("gateway is starting or stopping; retry in a moment"))?;
    let mut devices = store::DeviceStore::load(data_dir);
    if let Some(id) = revoke {
        let (_, saved) = devices
            .revoke(id)
            .ok_or_else(|| anyhow::anyhow!("unknown device"))?;
        saved?;
    }
    Ok(devices.list().iter().map(|record| record.info(0)).collect())
}
