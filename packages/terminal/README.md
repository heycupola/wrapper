# wrapper-terminal

The native PTY and terminal engine for Wrapper, written in Rust. It runs a
program in a pseudo-terminal, connects your terminal straight to that program,
and serves the session to other local processes on a loopback WebSocket. It
supports macOS and Linux. It needs no helper binary, no FFI shim and no
`stty` subprocess.

## API

```rust
pub struct HostOptions {
    pub state_dir: PathBuf,
    pub shell: OsString,
    pub command: Vec<OsString>, // empty: interactive shell
    pub port: u16,              // 0: kernel-chosen loopback port
    pub prefix: u8,             // e.g. 0x1C for Ctrl+\
    pub shared: bool,           // the gateway is already up
    pub writable: bool,         // guest typing on each share
    pub hud: bool,
    pub notify: bool,
}

pub trait GatewayHooks: Send + Sync + 'static {
    fn ensure(&self) -> impl Future<Output = anyhow::Result<String>> + Send;
    fn status(&self) -> impl Future<Output = anyhow::Result<String>> + Send;
}

pub async fn host(options: HostOptions, hooks: impl GatewayHooks) -> anyhow::Result<i32>;
pub async fn attach(session: &wrapper_state::SessionRecord, prefix: u8, hud: bool) -> anyhow::Result<i32>;
pub async fn view(
    session_id: &str,
    prefix: u8,
    hud: bool,
    incoming: tokio::sync::mpsc::Receiver<serde_json::Value>,
    outgoing: tokio::sync::mpsc::Sender<serde_json::Value>,
) -> anyhow::Result<i32>;
```

Each function runs on a Tokio `current_thread` runtime and returns an exit
code: the program's code, `128 + signal` when the program or Wrapper was
killed, or 0 after a detach.

- `host` starts the session. It creates a 12-character Crockford session id
  and a 32-byte hex local token, registers a `SessionRecord` in `state_dir`,
  and unregisters it when the session ends. It refuses to run when
  `WRAPPER_NESTING_GUARD=1`. The program gets `WRAPPER_WRAPPED=1` and
  `WRAPPER_NESTING_GUARD=1`. `shared` is recorded only after the loopback
  server is ready.
- `attach` shows a session from this machine through its loopback server.
- `view` shows a session whose frames the caller relays, for example from the
  gateway.

The CLI parses the configuration and the prefix, and runs every prompt. The
TUI never prompts.

## Prefix commands

| Keys       | Host                                                           | Viewer                    |
| ---------- | -------------------------------------------------------------- | ------------------------- |
| `prefix s` | Calls `hooks.ensure()` in the background. Shares on success and shows its one-line advice. | Host-only hint |
| `prefix u` | Unshares and turns guest typing off.                           | Host-only hint            |
| `prefix w` | Toggles guest typing.                                          | Host-only hint            |
| `prefix ?` | Shows `hooks.status()`.                                        | Shows the session status  |
| `prefix d` | Explains that the owner ends the session with `exit`.          | Detaches (exit code 0)    |

Press the prefix twice to send it to the program. `prefix Esc` cancels. Any
other key goes to the program with the prefix before it. An armed prefix
expires after 1.5 s and is then sent to the program.

## Architecture

| Module    | Job                                                                          |
| --------- | ---------------------------------------------------------------------------- |
| `pty`     | Opens a PTY with `rustix`, starts the child as a session leader with a controlling tty, and handles resize, foreground-group checks, hangup and reap. |
| `console` | Handles the owner's terminal: raw mode with restore on drop, non-blocking I/O on a reopened tty, pipe and file fallbacks, and signals. |
| `host`    | Runs the session loop: owner bytes, PTY bytes, clients, hooks and feedback.  |
| `server`  | Runs the loopback WebSocket with the token check, per-client queues and close codes. |
| `viewer`  | Runs the `attach` and `view` loop over a WebSocket or channel link.          |
| `frame`   | Builds and parses protocol v1 frames, checked with `wrapper_protocol::valid_frame`. |
| `vt`      | Finds ground state, real bells and OSC titles in the program output.         |
| `text`    | Decodes UTF-8 incrementally and splits it into frames on character boundaries. |
| `replay`  | Keeps a bounded replay buffer for clients that join late.                    |
| `size`    | Picks the session size: the smallest size among the owner and the clients.   |
| `input`   | Contains the prefix filter and strips terminal replies from viewer input.    |

## Guarantees

- **Direct local path.** Bytes go from the owner's terminal to the PTY and
  back directly, with no JSON or socket hop. All I/O waits on readiness
  (kqueue or epoll through Tokio). There is no polling loop.
- **Bounded memory.** The replay buffer keeps 256 KiB. Each client queue holds
  128 frames, and a slow client is closed with code 4008. Owner input and
  program output have backpressure limits. Inbound WebSocket messages are
  limited to 512 KiB.
- **Whole characters.** Remote frames carry at most 16 KiB of UTF-8 and never
  split a character.
- **Clean injection.** Wrapper writes titles, hints and bells only when the
  program output is between escape sequences and characters. It writes
  inline hints only at an idle prompt and otherwise uses a desktop
  notification. When stdout is not a terminal, Wrapper writes nothing of its
  own, so output from a pipe or a redirect contains only program output.
- **Terminal state.** Raw mode is restored on every exit path. Ctrl+C and
  Ctrl+Z go to the program as bytes. When the owner's terminal hangs up, the
  program gets SIGHUP. SIGTSTP suspends Wrapper with the terminal restored,
  and SIGCONT resumes it. A terminal that reports a zero size gets 80x24.
- **Loopback protocol.** The server listens only on
  `ws://127.0.0.1:<port>/?token=<localToken>`. A wrong token gets HTTP 401,
  checked in constant time. The server accepts `input`, `resize` and `detach`.
  It sends `session.opened`, the replay, live `output`, then `session.closed`
  and close code 4001. See `packages/protocol/GATEWAY.md`.
- **Doorbell.** When `notify` is on, a real BEL from the program sends a
  desktop notification. It is skipped while the owner is typing and limited
  to one notification every 30 s.

## Platforms

Tested on macOS (arm64). The Linux code paths use the same POSIX and `rustix`
calls, but the tests have not run on Linux yet.

## Tests

```sh
cargo fmt -p wrapper-terminal
cargo test -p wrapper-terminal
cargo clippy -p wrapper-terminal --all-targets -- -D warnings
```

The tests use real PTYs and a fake owner terminal, which is a second PTY
pair. Each test gets its own temporary state, `HOME` and XDG directories, and
records desktop notifications instead of showing them. The tests cover:

- interactive shells and commands, with Ctrl+C, Ctrl+Z and the prefix keys
- the registry lifecycle and share state
- loopback replay, input, resize consensus and exit
- token rejection
- `attach` and `view`
- UTF-8 boundaries
- pipes
- zero-size terminals
