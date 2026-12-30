//! Control traffic is always direct to the second, loopback-only listener.
//! Only `share`, `pair` and the in-session share key can start a daemon.

use crate::config::{self, Config, Remote};
use crate::{logs, paths::Paths, tunnel, ui};
use anyhow::{Context, Result, bail, ensure};
use reqwest::{Client, Method, redirect::Policy};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::net::{Ipv4Addr, SocketAddr};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::{Instant, sleep};
use wrapper_gateway::{
    ControlError, DeviceInfo, GatewayOptions, GatewayState, GatewayStatus, PairingStatus,
    PairingTicket, Role, TunnelInfo, TunnelStatus,
};
use wrapper_state::{alive, read_private};
use wrapper_terminal::GatewayHooks;

pub async fn run(paths: &Paths) -> Result<()> {
    let cfg = Config::load(paths)?;
    let bind = SocketAddr::new(
        cfg.gateway.bind.unwrap_or(Ipv4Addr::UNSPECIFIED.into()),
        cfg.port(paths.dev)?,
    );
    let push_relay = cfg.push_relay(paths.dev);
    wrapper_gateway::run(GatewayOptions {
        state_dir: paths.state.clone(),
        data_dir: paths.config.join("gateway"),
        bind,
        name: config::hostname(),
        hosts: cfg.gateway.hosts,
        tunnel_enabled: cfg.remote == Remote::Tunnel,
        cloudflared: tunnel::installed,
        idle_timeout: Duration::from_secs(60),
        push_relay,
    })
    .await
}

pub struct Control {
    client: Client,
    state: GatewayState,
}

#[derive(Deserialize)]
struct Devices {
    devices: Vec<DeviceInfo>,
}

#[derive(Deserialize)]
struct Failure {
    error: ControlError,
}

impl Control {
    async fn request<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<T> {
        let url = format!("http://127.0.0.1:{}/v1/{path}", self.state.control_port);
        let mut req = self
            .client
            .request(method, url)
            .bearer_auth(&self.state.control_token);
        if let Some(body) = body {
            req = req.json(&body);
        }
        let limit = if path.contains("?wait=") { 35 } else { 6 };
        let mut response = req
            .timeout(Duration::from_secs(limit))
            .send()
            .await
            .context("gateway control request failed")?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(
                bytes.len() + chunk.len() <= 8 * 1024 * 1024,
                "unexpectedly large control response"
            );
            bytes.extend_from_slice(&chunk);
        }
        if !response.status().is_success() {
            let Failure { error } =
                serde_json::from_slice(&bytes).context("invalid control API error")?;
            bail!("{}: {}", ui::label(&error.code), ui::label(&error.message));
        }
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub async fn status(&self) -> Result<GatewayStatus> {
        self.request(Method::GET, "status", None).await
    }

    pub async fn devices(&self) -> Result<Vec<DeviceInfo>> {
        let reply: Devices = self.request(Method::GET, "devices", None).await?;
        Ok(reply.devices)
    }

    pub async fn tunnel(&self, enabled: bool) -> Result<TunnelInfo> {
        #[derive(Deserialize)]
        struct Reply {
            tunnel: TunnelInfo,
        }
        let reply: Reply = self
            .request(Method::PUT, "tunnel", Some(json!({"enabled":enabled})))
            .await?;
        Ok(reply.tunnel)
    }

    async fn ticket(&self, role: Role) -> Result<PairingTicket> {
        // Prefer a scannable LAN code immediately. If this machine has no LAN,
        // allow a short interval for the optional tunnel's reachability check.
        let mut status = self.status().await?;
        let start = Instant::now();
        while status.addresses.is_empty()
            && status.tunnel.enabled
            && start.elapsed() < Duration::from_secs(12)
        {
            sleep(Duration::from_millis(350)).await;
            status = self.status().await?;
        }
        ensure!(
            !status.addresses.is_empty(),
            "no usable address yet; connect to Wi-Fi or a VPN, or check `wrapper remote status`"
        );
        self.request(Method::POST, "pairing", Some(json!({"role":role})))
            .await
    }

    pub async fn pair(&self, role: Role, uri_only: bool) -> Result<bool> {
        #[derive(Deserialize)]
        struct Reply {
            status: PairingStatus,
        }
        let ticket = self.ticket(role).await?;
        let path = format!("pairing/{}", ticket.window_id);
        let wait = async {
            ui::show_ticket(&ticket, uri_only)?;
            let poll = format!("{path}?wait=30000");
            loop {
                let reply: Reply = self.request(Method::GET, &poll, None).await?;
                match reply.status {
                    PairingStatus::Open { .. } => continue,
                    PairingStatus::Paired { device_id } => {
                        let device = self
                            .devices()
                            .await?
                            .into_iter()
                            .find(|d| d.id == device_id)
                            .context("paired device is no longer available")?;
                        eprintln!(
                            "Paired {} ({})",
                            ui::label(&device.name),
                            device.role.as_str()
                        );
                        return Ok(true);
                    }
                    PairingStatus::Expired => bail!("pairing expired; run `wrapper pair` again"),
                    PairingStatus::Cancelled => bail!("pairing window was canceled"),
                    PairingStatus::Invalidated => {
                        bail!("too many wrong codes; run `wrapper pair` again")
                    }
                }
            }
        };
        let result = tokio::select! {
            outcome = wait => outcome,
            _ = tokio::signal::ctrl_c() => Ok(false),
        };
        if !matches!(result, Ok(true)) {
            // The id scopes cancellation to our own window, never a replacement.
            let _ = self.request::<Value>(Method::DELETE, &path, None).await;
        }
        result
    }
}

/// Only a live daemon holding its lifetime lock is entitled to receive the
/// control token. A stale state file alone must not trigger an HTTP request.
pub async fn running(paths: &Paths) -> Result<Option<Control>> {
    let Some(state) = read_private::<GatewayState>(&paths.state.join("gateway.json"))? else {
        return Ok(None);
    };
    if !alive(state.pid) {
        return Ok(None);
    }
    let lock = wrapper_state::lock_file(&paths.state.join("gateway.lock"))?;
    match lock.try_lock() {
        Ok(()) => return Ok(None),
        Err(std::fs::TryLockError::WouldBlock) => {}
        Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
    }
    let client = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .connect_timeout(Duration::from_millis(500))
        .build()?;
    let control = Control { client, state };
    let reply = control
        .status()
        .await
        .context("gateway not responding; check `wrapper logs`")?;
    ensure!(
        reply.pid == control.state.pid && reply.port == control.state.port,
        "gateway state changed; retry the command"
    );
    Ok(Some(control))
}

pub async fn ensure_running(paths: &Paths) -> Result<Control> {
    if let Some(control) = running(paths).await? {
        ensure!(
            control.state.version == env!("CARGO_PKG_VERSION"),
            "a different gateway version is running; use `wrapper gateway stop` then retry"
        );
        return Ok(control);
    }
    let mut command = Command::new(std::env::current_exe()?);
    command
        .args(["gateway", "run"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(logs::sink(paths)?)
        .current_dir("/");
    // SAFETY: setsid is async-signal-safe. The daemon must outlive this TTY.
    unsafe {
        command.pre_exec(|| rustix::process::setsid().map(|_| ()).map_err(Into::into));
    }
    let mut child = command.spawn().context("starting gateway")?;
    let start = Instant::now();
    let mut delay = Duration::from_millis(4);
    while start.elapsed() < Duration::from_secs(8) {
        if let Some(control) = running(paths).await? {
            // If two shells raced, either may have won the kernel lock.
            tokio::spawn(async move {
                let _ = child.wait().await;
            });
            return Ok(control);
        }
        if child.try_wait()?.is_some() && start.elapsed() > Duration::from_millis(500) {
            break;
        }
        sleep(delay).await;
        delay = (delay * 2).min(Duration::from_millis(120));
    }
    bail!("gateway did not start; check `wrapper logs` or set WRAPPER_GATEWAY_PORT")
}

pub async fn stop(paths: &Paths) -> Result<()> {
    let Some(control) = running(paths).await? else {
        println!("Gateway is not running.");
        return Ok(());
    };
    control
        .request::<Value>(Method::POST, "stop", Some(json!({})))
        .await?;
    let start = Instant::now();
    while read_private::<GatewayState>(&paths.state.join("gateway.json"))?
        .is_some_and(|s| s.pid == control.state.pid)
    {
        ensure!(
            start.elapsed() < Duration::from_secs(8),
            "gateway is still stopping"
        );
        sleep(Duration::from_millis(40)).await;
    }
    println!("Gateway stopped.");
    Ok(())
}

pub async fn devices(paths: &Paths, revoke: Option<&str>, yes: bool, json: bool) -> Result<()> {
    if let Some(id) = revoke {
        ensure!(
            id.strip_prefix("dev_").is_some_and(|s| s.len() == 12
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')),
            "invalid device id"
        );
        if !yes && !ui::confirm(&format!("Disconnect and revoke {id}?"))? {
            return Ok(());
        }
    }
    let list = match running(paths).await? {
        Some(control) => {
            if let Some(id) = revoke {
                control
                    .request::<Value>(Method::DELETE, &format!("devices/{id}"), None)
                    .await?;
                Vec::new()
            } else {
                control.devices().await?
            }
        }
        None => {
            wrapper_gateway::offline_devices(&paths.state, &paths.config.join("gateway"), revoke)?
        }
    };
    if let Some(id) = revoke {
        println!("Revoked {id}.");
    } else if json {
        crate::print_json(&list)?;
    } else if list.is_empty() {
        println!("No paired devices. Run `wrapper pair`.");
    } else {
        for device in list {
            let online = if device.channels == 0 {
                "offline"
            } else {
                "connected"
            };
            let push = if device.push { " · notifications" } else { "" };
            println!(
                "{}  {}  {} · {} · {online}{push} · last seen {}",
                device.id,
                ui::label(&device.name),
                device.platform,
                device.role.as_str(),
                ui::label(device.last_seen_at.as_deref().unwrap_or("never"))
            );
        }
    }
    Ok(())
}

pub fn describe_tunnel(tunnel: &TunnelInfo) -> String {
    match tunnel.status {
        TunnelStatus::Off => "off".into(),
        TunnelStatus::Starting => "starting · checking reachability".into(),
        TunnelStatus::Restarting => "reconnecting".into(),
        TunnelStatus::Running => "connected".into(),
        TunnelStatus::Error => format!(
            "unavailable · {}",
            ui::label(tunnel.error.as_deref().unwrap_or("check `wrapper logs`"))
        ),
    }
}

pub async fn status(paths: &Paths, detailed: bool) -> Result<String> {
    let Some(control) = running(paths).await? else {
        return Ok("Gateway is not running.".into());
    };
    let (status, devices) = tokio::try_join!(control.status(), control.devices())?;
    let mut text = format!(
        "Gateway :{} · {} paired · {} connected · tunnel {}",
        status.port,
        devices.len(),
        status.devices.len(),
        describe_tunnel(&status.tunnel)
    );
    if detailed {
        for address in status.addresses {
            text.push_str(&format!("\n  {address}"));
        }
        for d in status.devices {
            text.push_str(&format!(
                "\n  {} · {} · {}",
                d.id,
                ui::label(&d.name),
                d.role.as_str()
            ));
        }
    }
    Ok(text)
}

impl GatewayHooks for Paths {
    async fn ensure(&self) -> Result<String> {
        let control = ensure_running(self).await?;
        if control.devices().await?.is_empty() {
            Ok("shared · run `wrapper pair` in another terminal to connect a device".into())
        } else {
            Ok(String::new())
        }
    }

    async fn status(&self) -> Result<String> {
        status(self, false).await
    }
}
