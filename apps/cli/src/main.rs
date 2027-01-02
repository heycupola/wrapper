mod config;
mod gateway;
mod logs;
mod paths;
mod remote;
mod setup;
mod shell;
mod tunnel;
mod ui;
mod waiting;

use anyhow::{Context, Result, ensure};
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand, ValueHint};
use config::{Config, toggle};
use paths::Paths;
use serde::Serialize;
use serde_json::{Value, json};
use std::env;
use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;
use wrapper_gateway::Role;
use wrapper_state::{SessionRecord, list_sessions};
use wrapper_terminal::HostOptions;

const LICENSE: &str = include_str!("../../../LICENSE");

#[derive(Parser)]
#[command(
    version,
    arg_required_else_help = true,
    after_help = "In a session, press Ctrl+\\ then ? for status. More: https://docs.wrapper.sh/"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct Host {
    /// Use this loopback attach port instead of a free port.
    #[arg(short, long)]
    port: Option<u16>,
    /// Let view-only devices type when shared.
    #[arg(long)]
    writable: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Share a shell or command with your paired devices.
    Share {
        #[command(flatten)]
        host: Host,
        #[arg(trailing_var_arg = true, value_name = "COMMAND", value_hint = ValueHint::CommandWithArguments)]
        command: Vec<OsString>,
    },
    /// Run one command in a local terminal session.
    Run {
        #[command(flatten)]
        host: Host,
        /// Share immediately.
        #[arg(long)]
        share: bool,
        #[arg(required = true, trailing_var_arg = true, value_name = "COMMAND", value_hint = ValueHint::CommandWithArguments)]
        command: Vec<OsString>,
    },
    /// Attach to a local or paired computer's session.
    Attach {
        #[arg(short, long)]
        id: Option<String>,
        #[arg(short, long, conflicts_with_all = ["id", "remote"])]
        port: Option<u16>,
        #[arg(long, value_name = "NAME")]
        remote: Option<String>,
    },
    /// List local terminal sessions.
    Status {
        /// Print JSON for scripts.
        #[arg(long)]
        json: bool,
    },
    /// List what waits for you, here and on paired computers.
    Waiting {
        /// Print JSON for scripts.
        #[arg(long)]
        json: bool,
    },
    /// Show a one-use QR code and wait for a new device.
    Pair {
        /// Pair as a viewer instead of an owner.
        #[arg(long)]
        view_only: bool,
        /// Only print the private pairing link to stdout.
        #[arg(long)]
        uri_only: bool,
    },
    /// List or revoke paired devices.
    #[command(args_conflicts_with_subcommands = true)]
    Devices {
        /// Print JSON for scripts.
        #[arg(long)]
        json: bool,
        #[command(subcommand)]
        action: Option<Device>,
    },
    /// Configure the optional tunnel or manage paired computers.
    #[command(subcommand)]
    Remote(Remote),
    /// Inspect or stop the local gateway.
    #[command(subcommand)]
    Gateway(Gateway),
    /// Ring the doorbell inside a wrapped terminal.
    Notify {
        /// Also tell paired devices whether this session waits for you.
        #[arg(long, value_enum)]
        state: Option<State>,
    },
    /// Let a coding agent tell Wrapper when it waits for you.
    #[command(subcommand)]
    Setup(Setup),
    /// Show local gateway diagnostics.
    Logs {
        #[arg(short, long)]
        follow: bool,
        #[arg(short = 'n', long, default_value_t = 200)]
        tail: usize,
    },
    /// Wrap new interactive shells (optional).
    Install(shell::Options),
    /// Remove Wrapper's shell integration.
    Uninstall(shell::Options),
    /// Print the shell startup snippet.
    Init { shell: shell::Shell },
    /// Print a tab completion script for your shell.
    Completions { shell: shell::Shell },
    /// Print the license terms that Wrapper is distributed under.
    License,
    #[command(hide = true)]
    ShellHost {
        #[command(flatten)]
        host: Host,
        #[arg(short, long)]
        shell: Option<OsString>,
        #[arg(long)]
        share: bool,
    },
}

#[derive(Subcommand)]
enum Setup {
    /// Add two hooks to Claude Code's settings.
    Claude {
        /// Take the hooks out again.
        #[arg(long)]
        remove: bool,
    },
}

#[derive(Subcommand)]
enum Device {
    /// Disconnect and revoke a device.
    Revoke {
        id: String,
        #[arg(short, long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum Remote {
    /// Show the tunnel preference and current address.
    Status,
    /// Allow a temporary Cloudflare tunnel after confirmation.
    On,
    /// Disable the tunnel, keeping direct connections available.
    Off,
    /// Pair with a computer. Use - to read the link from stdin.
    Add {
        #[arg(value_name = "LINK")]
        link: String,
        #[arg(long)]
        name: Option<String>,
    },
    /// List the computers this one is paired with.
    List {
        /// Print JSON for scripts.
        #[arg(long)]
        json: bool,
    },
    /// Forget a computer and delete its saved credential.
    Remove {
        name: String,
        #[arg(short, long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum Gateway {
    /// Show the gateway port, addresses and connected devices.
    Status,
    /// Disconnect devices and stop the gateway. Sessions keep running.
    Stop,
    #[command(hide = true)]
    Run,
}

/// A reader such as `head` may close the pipe early.
fn print(bytes: &[u8]) -> Result<()> {
    let mut out = io::stdout().lock();
    match out.write_all(bytes).and_then(|()| out.flush()) {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => Err(e.into()),
        _ => Ok(()),
    }
}

fn print_json(value: &impl Serialize) -> Result<()> {
    let mut text = serde_json::to_string_pretty(value)?;
    text.push('\n');
    print(text.as_bytes())
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum State {
    Waiting,
    Working,
}

/// Copies fields one by one, because a record also holds the attach token.
fn session_json(session: &SessionRecord) -> Value {
    let mut value = json!({
        "id": session.id,
        "pid": session.pid,
        "port": session.port,
        "title": session.label.as_ref().unwrap_or(&session.shell),
        "cwd": session.cwd,
        "createdAt": session.created_at,
        "shared": session.shared,
        "guestInput": session.guest_input,
        "waiting": session.waiting,
    });
    if let Some(wait) = &session.wait {
        value["wait"] = waiting::known(wait);
    }
    value
}

fn describe(session: &SessionRecord) -> String {
    let scope = match (session.shared, session.guest_input) {
        (false, _) => "local",
        (true, true) => "shared · guest typing",
        (true, false) => "shared",
    };
    let waiting = if session.waiting { " · waiting" } else { "" };
    format!(
        ":{}  {scope}{waiting}  {}  {}",
        session.port,
        session.label.as_ref().unwrap_or(&session.shell),
        session.cwd
    )
}

async fn start(
    paths: Paths,
    host: Host,
    shell: Option<OsString>,
    command: Vec<OsString>,
    share: bool,
) -> Result<i32> {
    ensure!(
        env::var_os("WRAPPER_NESTING_GUARD").is_none_or(|s| s != "1"),
        "already in a Wrapper session; use Ctrl+\\ then s to share it"
    );
    let cfg = Config::load(&paths)?;
    let mut shared = false;
    if share {
        tunnel::first_share(&paths, cfg.remote).await?;
        match gateway::ensure_running(&paths).await {
            Ok(control) => {
                if control.devices().await?.is_empty() {
                    if ui::interactive() && io::stdout().is_terminal() {
                        if !control.pair(Role::Owner, false).await? {
                            return Ok(130);
                        }
                    } else {
                        eprintln!("No paired devices. Run `wrapper pair` in another terminal.");
                    }
                }
                shared = true;
            }
            Err(e) => {
                eprintln!("Not shared ({e:#}). Continuing locally. Press Ctrl+\\ then s to retry.")
            }
        }
    }
    let options = HostOptions {
        state_dir: paths.state.clone(),
        shell: shell
            .or_else(|| env::var_os("SHELL"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "/bin/sh".into()),
        command,
        port: host.port.unwrap_or_default(),
        prefix: cfg.prefix(),
        shared,
        writable: host.writable,
        hud: toggle("WRAPPER_HUD"),
        notify: toggle("WRAPPER_NOTIFY"),
    };
    wrapper_terminal::host(options, paths).await
}

async fn dispatch(paths: Paths, cmd: Command) -> Result<i32> {
    match cmd {
        Command::Share { host, command } => return start(paths, host, None, command, true).await,
        Command::Run {
            host,
            share,
            command,
        } => return start(paths, host, None, command, share).await,
        Command::ShellHost { host, shell, share } => {
            return start(paths, host, shell, vec![], share).await;
        }
        Command::Attach { id, port, remote } => {
            let prefix = Config::load(&paths)?.prefix();
            let hud = toggle("WRAPPER_HUD");
            if let Some(name) = remote {
                return remote::attach(&paths, &name, id.as_deref(), prefix, hud).await;
            }
            let list = list_sessions(&paths.state)?;
            let session = match port {
                Some(port) => list
                    .iter()
                    .find(|s| s.port == port)
                    .context("no session on that port")?,
                None => ui::select(&list, id.as_deref(), |s| &s.id, describe)?,
            };
            return wrapper_terminal::attach(session, prefix, hud).await;
        }
        Command::Waiting { json } => waiting::list(&paths, json).await?,
        Command::Pair {
            view_only,
            uri_only,
        } => {
            let role = if view_only { Role::Viewer } else { Role::Owner };
            if !gateway::ensure_running(&paths)
                .await?
                .pair(role, uri_only)
                .await?
            {
                return Ok(130);
            }
        }
        Command::Devices { json, action } => match action {
            None => gateway::devices(&paths, None, false, json).await?,
            Some(Device::Revoke { id, yes }) => {
                gateway::devices(&paths, Some(&id), yes, false).await?
            }
        },
        Command::Gateway(action) => match action {
            Gateway::Run => gateway::run(&paths).await?,
            Gateway::Stop => gateway::stop(&paths).await?,
            Gateway::Status => println!("{}", gateway::status(&paths, true).await?),
        },
        Command::Remote(action) => match action {
            Remote::Status => tunnel::status(&paths).await?,
            Remote::On => tunnel::configure(&paths, true).await?,
            Remote::Off => tunnel::configure(&paths, false).await?,
            Remote::Add { link, name } => remote::add(&paths, &link, name.as_deref()).await?,
            Remote::List { json } => remote::list(&paths, json)?,
            Remote::Remove { name, yes } => remote::remove(&paths, &name, yes)?,
        },
        Command::Logs { follow, tail } => logs::show(&paths, tail, follow).await?,
        _ => unreachable!("synchronous command"),
    }
    Ok(0)
}

fn run() -> Result<i32> {
    // A frequent shell startup path: don't build a runtime or touch state.
    let mut args = env::args_os().skip(1);
    let first = args.next();
    if matches!(
        first.as_deref().and_then(|s| s.to_str()),
        Some("--version" | "-V")
    ) && args.next().is_none()
    {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return Ok(0);
    }
    let mut cmd = Cli::command();
    if first.is_none()
        || matches!(
            first.as_deref().and_then(|s| s.to_str()),
            Some("--help" | "-h" | "help")
        )
    {
        cmd = cmd.before_help(ui::banner());
    }
    if first.is_none() {
        cmd.print_help()?;
        return Ok(0);
    }
    let cli = Cli::from_arg_matches_mut(&mut cmd.get_matches())?;
    match cli.command {
        Command::Init { shell } => println!("{}", shell.snippet()),
        Command::Completions { shell } => {
            print(&shell.completions(&Cli::command()))?;
        }
        Command::License => print(LICENSE.as_bytes())?,
        Command::Notify { state } => {
            if env::var("WRAPPER_WRAPPED").as_deref() != Ok("1") {
                eprintln!("wrapper: run `wrapper notify` inside a wrapped terminal.");
                return Ok(2);
            }
            if let Some(state) = state {
                let id = env::var("WRAPPER_SESSION_ID")
                    .context("this session was started by an older Wrapper; start a new one")?;
                let waiting = matches!(state, State::Waiting);
                wrapper_state::set_waiting(&Paths::resolve()?.state, &id, waiting)?;
                if !waiting {
                    return Ok(0);
                }
            }
            io::stdout().write_all(b"\x07")?;
        }
        Command::Status { json } => {
            let sessions = list_sessions(&Paths::resolve()?.state)?;
            if json {
                print_json(&sessions.iter().map(session_json).collect::<Vec<_>>())?;
                return Ok(0);
            }
            if sessions.is_empty() {
                println!("No active sessions.");
            }
            for session in sessions {
                println!(
                    "{}  {}",
                    ui::label(&session.id),
                    ui::label(&describe(&session))
                );
            }
        }
        Command::Setup(Setup::Claude { remove }) => setup::claude(remove)?,
        Command::Install(options) => shell::edit(&Paths::resolve()?, options, false)?,
        Command::Uninstall(options) => shell::edit(&Paths::resolve()?, options, true)?,
        command => {
            return tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?
                .block_on(dispatch(Paths::resolve()?, command));
        }
    }
    Ok(0)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("wrapper: {e:#}");
            ExitCode::FAILURE
        }
    }
}
