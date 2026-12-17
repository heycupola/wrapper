//! Section 9 remote access through a Cloudflare quick tunnel:
//! `cloudflared tunnel --no-autoupdate --url http://127.0.0.1:<port>`. The
//! helper is resolved by the caller (never downloaded here), supervised with
//! exponential backoff, and its URL is advertised only after a Noise
//! handshake through it reaches this gateway. The tunnel sees ciphertext only.

use anyhow::{Context, Result, bail};
use futures_util::{SinkExt, StreamExt};
use rustix::process::{Pid, Signal, kill_process};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, Command};
use tokio::sync::oneshot;
use tokio::time::{Instant, sleep, sleep_until};
use tokio_tungstenite::tungstenite::Message;
use wrapper_protocol::{CHANNEL_PATH, initiate};

use crate::api::TunnelStatus;
use crate::gateway::{BoxFuture, Shared};

const MAX_LINE: usize = 8192;
const REGISTERED: &str = "registered tunnel connection";

/// The first `https://<name>.trycloudflare.com` in a line, as a `wss://` address.
pub(crate) fn quick_tunnel_url(line: &str) -> Option<String> {
    const SUFFIX: &str = ".trycloudflare.com";
    let mut rest = line;
    while let Some(start) = rest.find("https://") {
        let tail = &rest[start + 8..];
        let len = tail
            .bytes()
            .take_while(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
            .count();
        let label = &tail[..len];
        let after = tail[len..].strip_prefix(SUFFIX);
        let ends = after.is_some_and(|a| {
            !a.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        });
        let valid = (3..=63).contains(&label.len())
            && label.contains('-')
            && !label.starts_with('-')
            && !label.ends_with('-')
            && !label.contains("--");
        if ends && valid {
            return Some(format!("wss://{label}{SUFFIX}"));
        }
        rest = tail;
    }
    None
}

/// Proves that `base` reaches this gateway: only its static key can answer
/// handshake message 1. Uses the system resolver and webpki roots for `wss`.
pub(crate) async fn verify_reachable(base: String, public_key: [u8; 32]) -> Result<()> {
    let url = format!("{base}{CHANNEL_PATH}");
    let (mut ws, _) = tokio_tungstenite::connect_async(url.as_str())
        .await
        .with_context(|| format!("cannot open {url}"))?;
    let (initiator, first) = initiate(&public_key)?;
    ws.send(Message::Binary(first.into())).await?;
    loop {
        match ws.next().await {
            Some(Ok(Message::Binary(reply))) => {
                initiator
                    .finish(&reply)
                    .context("the tunnel reaches a different gateway")?;
                break;
            }
            Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_))) => {}
            Some(Ok(_)) => bail!("unexpected reply through the tunnel"),
            Some(Err(e)) => return Err(e.into()),
            None => bail!("the tunnel closed the connection"),
        }
    }
    let _ = ws.close(None).await;
    Ok(())
}

/// Splits a child's output into bounded lines.
struct Lines<R> {
    reader: Option<R>,
    buffer: Vec<u8>,
}

impl<R: AsyncRead + Unpin> Lines<R> {
    fn new(reader: Option<R>) -> Self {
        Lines {
            reader,
            buffer: Vec::new(),
        }
    }

    /// Next line; pends forever once the stream has ended.
    async fn next(&mut self) -> String {
        loop {
            if let Some(end) = self.buffer.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = self.buffer.drain(..=end).collect();
                return String::from_utf8_lossy(&line).into_owned();
            }
            let Some(reader) = self.reader.as_mut() else {
                return std::future::pending().await;
            };
            let mut chunk = [0u8; 4096];
            match reader.read(&mut chunk).await {
                Ok(0) | Err(_) => {
                    self.reader = None;
                    if !self.buffer.is_empty() {
                        let line = std::mem::take(&mut self.buffer);
                        return String::from_utf8_lossy(&line).into_owned();
                    }
                }
                Ok(n) => {
                    self.buffer.extend_from_slice(&chunk[..n]);
                    if self.buffer.len() > MAX_LINE {
                        let excess = self.buffer.len() - MAX_LINE;
                        self.buffer.drain(..excess);
                    }
                }
            }
        }
    }
}

async fn poll<T>(future: &mut Option<BoxFuture<T>>) -> T {
    match future {
        Some(f) => f.await,
        None => std::future::pending().await,
    }
}

enum End {
    Stopped,
    Exited(String),
}

/// Runs until `stop` fires; the gateway owns this task and awaits it.
pub(crate) async fn supervise(
    shared: Arc<Shared>,
    binary: PathBuf,
    mut stop: oneshot::Receiver<()>,
) {
    let t = shared.cfg.tuning.tunnel.clone();
    let mut backoff = t.backoff_initial;
    let mut status = TunnelStatus::Starting;
    let mut last_error = None;
    loop {
        shared.tunnel_update(status, None, last_error.take());
        let started = Instant::now();
        let spawned = Command::new(&binary)
            .args(["tunnel", "--no-autoupdate", "--url"])
            .arg(format!("http://127.0.0.1:{}", shared.port()))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn();
        let reason = match spawned {
            Err(e) => format!("could not start cloudflared: {e}"),
            Ok(mut child) => match watch(&shared, &mut child, &mut stop, status).await {
                End::Exited(reason) => reason,
                End::Stopped => {
                    terminate(&mut child, t.kill_grace).await;
                    return;
                }
            },
        };
        if started.elapsed() >= t.stable_after {
            backoff = t.backoff_initial;
        }
        let delay = backoff;
        backoff = (backoff * 2).min(t.backoff_max);
        shared.tunnel_update(TunnelStatus::Error, None, Some(reason.clone()));
        last_error = Some(reason);
        tokio::select! {
            _ = &mut stop => return,
            _ = sleep(delay) => {}
        }
        status = TunnelStatus::Restarting;
    }
}

async fn watch(
    shared: &Arc<Shared>,
    child: &mut Child,
    stop: &mut oneshot::Receiver<()>,
    status: TunnelStatus,
) -> End {
    let t = &shared.cfg.tuning.tunnel;
    let mut stdout = Lines::new(child.stdout.take());
    let mut stderr = Lines::new(child.stderr.take());
    let mut url: Option<String> = None;
    let mut check_at: Option<Instant> = None;
    let mut checking: Option<BoxFuture<Result<()>>> = None;
    let mut failures = 0u32;
    let mut verified = false;
    loop {
        if let (Some(url), Some(at)) = (&url, check_at)
            && checking.is_none()
            && !verified
            && Instant::now() >= at
        {
            let check = (t.verify)(url, shared.public_key, shared.port());
            let limit = t.verify_timeout;
            checking = Some(Box::pin(async move {
                tokio::time::timeout(limit, check)
                    .await
                    .context("timed out")?
            }));
            check_at = None;
        }
        let wake = check_at.unwrap_or_else(|| Instant::now() + Duration::from_secs(3600));
        let line = tokio::select! {
            _ = &mut *stop => return End::Stopped,
            exit = child.wait() => {
                return End::Exited(match exit {
                    Ok(code) => format!("cloudflared exited ({code})"),
                    Err(e) => format!("cloudflared failed: {e}"),
                });
            }
            line = stdout.next() => line,
            line = stderr.next() => line,
            result = poll(&mut checking) => {
                checking = None;
                let url = url.clone().unwrap_or_default();
                match result {
                    Ok(()) => {
                        verified = true;
                        shared.tunnel_update(TunnelStatus::Running, Some(url), None);
                    }
                    Err(e) => {
                        failures += 1;
                        let delay = Duration::from_secs(2u64.pow(failures.min(4)));
                        check_at = Some(Instant::now() + delay);
                        let error = format!("{url} is not reachable yet: {e:#}");
                        shared.tunnel_update(status, None, Some(error));
                    }
                }
                continue;
            }
            _ = sleep_until(wake) => continue,
        };
        if url.is_none() {
            if let Some(found) = quick_tunnel_url(&line) {
                url = Some(found);
                check_at = Some(Instant::now() + t.registration_grace);
            }
        } else if line.to_ascii_lowercase().contains(REGISTERED) && !verified && checking.is_none()
        {
            let at = Instant::now() + t.verify_delay;
            check_at = Some(check_at.map_or(at, |c| c.min(at)));
        }
    }
}

/// SIGTERM, then SIGKILL after `grace`.
async fn terminate(child: &mut Child, grace: Duration) {
    if let Some(pid) = child.id().and_then(|id| Pid::from_raw(id as i32)) {
        let _ = kill_process(pid, Signal::TERM);
        if tokio::time::timeout(grace, child.wait()).await.is_ok() {
            return;
        }
    }
    let _ = child.start_kill();
    let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_quick_tunnel_urls_only() {
        let banner = "INF |  https://quick-brown-fox.trycloudflare.com      |";
        assert_eq!(
            quick_tunnel_url(banner).as_deref(),
            Some("wss://quick-brown-fox.trycloudflare.com")
        );
        for line in [
            "https://api.trycloudflare.com",
            "see https://www.cloudflare.com/terms",
            "https://a-b.trycloudflare.com.evil.example",
            "https://-ab.trycloudflare.com",
            "https://UPPER-case.trycloudflare.com",
        ] {
            assert_eq!(quick_tunnel_url(line), None, "{line}");
        }
    }
}
