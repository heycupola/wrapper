//! Native session host. The owner's terminal talks to the PTY directly.

use anyhow::Result;
use std::ffi::OsString;
use std::path::PathBuf;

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
