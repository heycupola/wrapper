//! Process lifecycle (sections 10 and 12): lock, listeners, `gateway.json`,
//! the idle/stop/signal loop and an orderly shutdown.

use anyhow::{Context, Result, bail};
use axum::Router;
use std::fs::TryLockError;
use std::net::Ipv4Addr;
use std::os::unix::fs::FileTypeExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::net::{TcpListener, UnixDatagram};
use tokio::signal::unix::{Signal, SignalKind, signal};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep, sleep_until};
use wrapper_state::{lock_file, private_dir, read_private, write_private};

use crate::control::Control;
use crate::gateway::{Config, Shared, Tuning, VERSION};
use crate::store::{DeviceStore, load_identity};
use crate::util::{b64, b64_32, iso, log, random};
use crate::{GatewayOptions, GatewayState, channel, control, question, registry};

/// Removes `gateway.json` on the way out, unless another process replaced it.
struct Published(PathBuf);

impl Drop for Published {
    fn drop(&mut self) {
        let ours = read_private::<GatewayState>(&self.0)
            .ok()
            .flatten()
            .is_some_and(|s| s.pid == std::process::id());
        if ours {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}

pub(crate) async fn run_with(opts: GatewayOptions, tuning: Tuning) -> Result<()> {
    private_dir(&opts.state_dir)?;
    private_dir(&opts.data_dir)?;
    let lock = lock_file(&opts.state_dir.join("gateway.lock"))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => bail!(
            "a gateway is already running for {}",
            opts.state_dir.display()
        ),
        Err(TryLockError::Error(e)) => return Err(e).context("cannot lock gateway.lock"),
    }
    let state_path = opts.state_dir.join("gateway.json");
    // Left behind by a gateway that crashed; we hold the lock now.
    let _ = std::fs::remove_file(&state_path);

    let identity = load_identity(&opts.data_dir, &opts.name)?;
    let public_key = b64_32(&identity.public_b64).context("invalid public key")?;
    let devices = DeviceStore::load(&opts.data_dir);
    let sessions = registry::load(&opts.state_dir);
    let public = TcpListener::bind(opts.bind)
        .await
        .with_context(|| format!("cannot listen on {}", opts.bind))?;
    let control_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let mut sigint = signal(SignalKind::interrupt())?;
    let mut sigterm = signal(SignalKind::terminate())?;

    let relay = match opts.push_relay.as_deref().map(crate::push::relay) {
        Some(Ok(url)) => Some(url),
        Some(Err(e)) => {
            log!("notifications are off: {e:#}");
            None
        }
        None => None,
    };
    let (push, jobs) = tokio::sync::mpsc::unbounded_channel();
    let config = Config {
        state_dir: opts.state_dir.clone(),
        data_dir: opts.data_dir.clone(),
        bind: public.local_addr()?,
        hosts: opts.hosts.clone(),
        cloudflared: opts.cloudflared,
        started_at: iso(SystemTime::now()),
        push: relay.is_some().then_some(push),
        tuning,
    };
    let shared = Arc::new(Shared::new(config, identity, public_key, devices, sessions));
    shared.refresh_addresses();
    let pusher = relay.map(|url| tokio::spawn(crate::push::run(shared.clone(), url, jobs)));
    let token = b64(&random::<32>());
    let state = GatewayState {
        pid: std::process::id(),
        port: shared.port(),
        started_at: shared.cfg.started_at.clone(),
        version: VERSION.to_owned(),
        control_port: control_listener.local_addr()?.port(),
        control_token: token.clone(),
    };
    let control = Arc::new(Control {
        shared: shared.clone(),
        token,
    });
    let servers = [
        serve(
            public,
            Router::new()
                .fallback(channel::public)
                .with_state(shared.clone()),
            &shared,
        ),
        serve(
            control_listener,
            Router::new().fallback(control::handle).with_state(control),
            &shared,
        ),
    ];
    if opts.tunnel_enabled
        && let Err(failure) = shared.set_tunnel(true).await
    {
        log!("remote access is unavailable: {}", failure.2);
    }

    let outcome = match write_private(&state_path, &state) {
        Ok(()) => {
            let published = Published(state_path);
            log!(3;
                "listening on {} (control on 127.0.0.1:{})",
                shared.cfg.bind,
                state.control_port
            );
            let reason = supervise(&shared, opts.idle_timeout, &mut sigint, &mut sigterm).await;
            log!(3; "stopping: {reason}");
            shutdown(&shared, servers).await;
            drop(published);
            Ok(())
        }
        Err(e) => {
            shutdown(&shared, servers).await;
            Err(e).context("cannot write gateway.json")
        }
    };
    if let Some(pusher) = pusher {
        pusher.abort();
    }
    drop(lock);
    outcome
}

fn serve(listener: TcpListener, app: Router, shared: &Shared) -> JoinHandle<()> {
    let mut stopping = shared.shutdown.subscribe();
    tokio::spawn(async move {
        let server = axum::serve(listener, app).with_graceful_shutdown(async move {
            let _ = stopping.wait_for(|&s| s).await;
        });
        if let Err(e) = server.await {
            log!(1; "listener failed: {e}");
        }
    })
}

/// Section 10: exits after `idle_timeout` with nothing shared, no pairing
/// window and no connected device. Hosts wake us on registry changes. Keep
/// a slow stat fallback for missed datagrams and long Unix socket paths.
async fn supervise(
    shared: &Arc<Shared>,
    idle_timeout: Duration,
    sigint: &mut Signal,
    sigterm: &mut Signal,
) -> &'static str {
    let t = &shared.cfg.tuning;
    let dir = &shared.cfg.state_dir;
    let path = dir.join(wrapper_state::REGISTRY_EVENTS);
    if path
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_socket())
    {
        let _ = std::fs::remove_file(&path);
    }
    let mut events = UnixDatagram::bind(&path).ok();
    let mut stamp = None;
    let mut initial = true;
    let mut reloaded = Instant::now();
    let mut next_registry = Instant::now();
    let mut next_addresses = Instant::now() + t.address_refresh;
    let mut idle_since: Option<Instant> = None;
    let reason = loop {
        let now = Instant::now();
        let active = shared.has_devices();
        if now >= next_registry {
            let current = registry::stamp(dir);
            if initial || current != stamp || now >= reloaded + t.registry_reload {
                initial = false;
                stamp = current;
                reloaded = now;
                log!(4; "refreshing session registry");
                for (session, id) in shared.apply_sessions(registry::load(dir)) {
                    let shared = shared.clone();
                    tokio::spawn(async move {
                        let question = question::fetch(&session, &id).await;
                        shared.question_fetched(&session.id, &id, question);
                    });
                }
            }
            next_registry = now
                + if active {
                    t.registry_active
                } else {
                    t.registry_idle
                };
        } else if active {
            next_registry = next_registry.min(now + t.registry_active);
        }
        if now >= next_addresses {
            if active {
                shared.refresh_addresses();
            }
            next_addresses = now + t.address_refresh;
        }
        let pairing = shared.tick_pairing();
        let mut wake = next_registry.min(next_addresses);
        if let Some(notice) = shared.notify_waiting() {
            wake = wake.min(Instant::from_std(notice));
        }
        if shared.is_idle() {
            let since = *idle_since.get_or_insert(now);
            if let Some(exit_at) = since.checked_add(idle_timeout) {
                if now >= exit_at {
                    break "idle";
                }
                wake = wake.min(exit_at);
            }
        } else {
            idle_since = None;
        }
        if let Some(deadline) = pairing {
            wake = wake.min(Instant::from_std(deadline));
        }
        let mut hint = [0u8];
        tokio::select! {
            biased;
            _ = sigint.recv() => break "SIGINT",
            _ = sigterm.recv() => break "SIGTERM",
            _ = shared.stop.notified() => break "stop requested",
            result = async {
                match &events {
                    Some(socket) => socket.recv(&mut hint).await,
                    None => std::future::pending().await,
                }
            } => {
                if result.is_err() { events = None; }
                next_registry = Instant::now();
            }
            _ = shared.activity.notified() => {}
            _ = sleep_until(wake) => {}
        }
    };
    if events.is_some() {
        let _ = std::fs::remove_file(path);
    }
    reason
}

/// Channels close with 1001, long polls return, the tunnel helper is
/// terminated, `lastSeenAt` is saved and both listeners stop.
async fn shutdown(shared: &Arc<Shared>, servers: [JoinHandle<()>; 2]) {
    shared.begin_shutdown();
    for _ in 0..100 {
        if !shared.tunnel_toggling() {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    shared.stop_tunnel().await;
    shared.flush_devices();
    let deadline = Instant::now() + Duration::from_secs(3);
    for mut server in servers {
        if tokio::time::timeout_at(deadline, &mut server)
            .await
            .is_err()
        {
            server.abort();
        }
    }
    while shared.channel_count() > 0 && Instant::now() < deadline {
        tokio::select! {
            _ = shared.activity.notified() => {}
            _ = sleep(Duration::from_millis(50)) => {}
        }
    }
}
