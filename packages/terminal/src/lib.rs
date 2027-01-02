//! Native session host. The owner's terminal talks to the PTY directly.

pub mod agent;
mod answer;
mod console;
mod feedback;
mod frame;
mod host;
mod input;
mod mirror;
mod pty;
mod replay;
pub mod screen;
mod server;
mod size;
mod sync;
mod text;
mod typing;
mod viewer;
mod vt;
mod waiting;

#[cfg(test)]
mod tests;

use anyhow::{Result, ensure};
use console::Console;
pub use size::Size;
use std::ffi::OsString;
use std::path::PathBuf;
use tokio::sync::mpsc;
use wrapper_state::SessionRecord;

pub struct HostOptions {
    pub state_dir: PathBuf,
    pub shell: OsString,
    /// Empty for an interactive shell.
    pub command: Vec<OsString>,
    /// Zero lets the kernel choose a local attach port.
    pub port: u16,
    pub prefix: u8,
    /// The CLI has already started the gateway before an initial share.
    pub shared: bool,
    /// Allow guest input on each new share, never while unshared.
    pub writable: bool,
    pub hud: bool,
    pub notify: bool,
}

/// The host never starts a prompt inside a running shell or full-screen app.
/// Both calls return a single line suitable for the in-session status hint.
pub trait GatewayHooks: Send + Sync + 'static {
    fn ensure(&self) -> impl Future<Output = Result<String>> + Send;
    fn status(&self) -> impl Future<Output = Result<String>> + Send;
}

/// Loopback header with which a host agrees to `?screen=<seq>`.
pub const SCREEN_HEADER: &str = server::SCREEN_HEADER;

/// Loopback header with which a host agrees to `?answer=<question>`. Its one
/// message is then `{"answered": true}`, or `false` when the question is gone.
pub const ANSWER_HEADER: &str = server::ANSWER_HEADER;

/// Runs a session in this terminal until its program exits, and returns the
/// program's exit code (128 + signal when it was killed, or when Wrapper was).
/// Registers the session for its lifetime and serves it on loopback.
pub async fn host(options: HostOptions, hooks: impl GatewayHooks) -> Result<i32> {
    ensure!(
        std::env::var_os("WRAPPER_NESTING_GUARD").is_none_or(|v| v != "1"),
        "already inside a Wrapper session (WRAPPER_NESTING_GUARD=1); refusing to nest a session host"
    );
    let env = host::Env {
        console: Console::stdio()?,
        process_signals: true,
        child_env: Vec::new(),
        notifier: feedback::Notifier::Desktop,
    };
    host::run(options, hooks, env).await
}

/// Displays a session on this machine through its loopback server. Returns
/// the session's exit code when it ends, 0 after `prefix d`.
pub async fn attach(session: &SessionRecord, prefix: u8, hud: bool) -> Result<i32> {
    let link = viewer::WsLink::connect(session.port, &session.local_token).await?;
    let options = viewer::Options {
        session_id: &session.id,
        prefix,
        hud,
        place: "local",
        process_signals: true,
    };
    viewer::run(options, link, Console::stdio()?).await
}

/// What the caller of [`view`] relays from the host.
#[derive(Debug)]
pub enum Incoming {
    Frame(serde_json::Value),
    /// The connection is gone. Another `session.opened` follows, or the end.
    Lost,
}

/// The size of the terminal this process writes to, if it is one.
pub fn window() -> Option<Size> {
    let size = rustix::termios::tcgetwinsize(std::io::stdout()).ok()?;
    Some(Size::from_winsize(&size))
}

/// Displays a session whose frames the caller relays. `outgoing` receives
/// `input`, `resize`, `detach`, `screen.ack` and `screen.history`.
pub async fn view(
    session_id: &str,
    prefix: u8,
    hud: bool,
    incoming: mpsc::Receiver<Incoming>,
    outgoing: mpsc::Sender<serde_json::Value>,
) -> Result<i32> {
    let link = viewer::ChannelLink { incoming, outgoing };
    let options = viewer::Options {
        session_id,
        prefix,
        hud,
        place: "remote",
        process_signals: true,
    };
    viewer::run(options, link, Console::stdio()?).await
}
