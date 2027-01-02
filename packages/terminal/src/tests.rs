//! End to end: real PTYs stand in for the user's terminals, temporary
//! directories for every piece of state, `/bin/sh` without rc files for the
//! user's shell. Process-wide signal handlers stay untouched.

use crate::console::{Console, reactor};
use crate::feedback::Notifier;
use crate::host::{self, Env};
use crate::pty::{open_pair, set_nonblocking};
use crate::size::Size;
use crate::viewer::{self, ChannelLink, WsLink};
use crate::{GatewayHooks, HostOptions, Incoming};
use anyhow::{Result, bail};
use futures_util::{SinkExt, StreamExt};
use rustix::termios::tcsetwinsize;
use serde_json::{Value, json};
use std::ffi::OsString;
use std::future::Future;
use std::os::fd::{AsFd, OwnedFd};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::TempDir;
use tokio::io::Interest;
use tokio::io::unix::AsyncFd;
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use wrapper_state::{SessionRecord, list_sessions};

const WAIT: Duration = Duration::from_secs(10);

/// The user's terminal: tests type into the master and read the screen.
struct Terminal {
    master: AsyncFd<OwnedFd>,
    slave: OwnedFd,
    screen: Vec<u8>,
    cursor: usize,
}

impl Terminal {
    fn new(cols: u16, rows: u16) -> Terminal {
        let (master, slave) = open_pair().unwrap();
        let ws = Size { cols, rows }.winsize();
        tcsetwinsize(&slave, rustix::termios::Winsize { ..ws }).unwrap();
        set_nonblocking(&master).unwrap();
        Terminal {
            master: reactor(master, Interest::READABLE | Interest::WRITABLE).unwrap(),
            slave,
            screen: Vec::new(),
            cursor: 0,
        }
    }

    fn console(&self) -> Console {
        Console::new(self.slave.as_fd(), self.slave.as_fd()).unwrap()
    }

    fn resize(&self, cols: u16, rows: u16) {
        tcsetwinsize(&self.slave, Size { cols, rows }.winsize()).unwrap();
    }

    async fn keys(&self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            let mut guard = self.master.writable().await.unwrap();
            if let Ok(n) = guard.try_io(|fd| Ok(rustix::io::write(fd.get_ref(), bytes)?)) {
                bytes = &bytes[n.unwrap()..];
            }
        }
    }

    /// Reads until `needle` appears after the previous match; returns the
    /// screen text in between.
    async fn expect(&mut self, needle: &str) -> String {
        let found = timeout(WAIT, async {
            loop {
                let text = String::from_utf8_lossy(&self.screen[self.cursor..]).into_owned();
                if let Some(at) = text.find(needle) {
                    self.cursor += text[..at + needle.len()].len();
                    return text[..at + needle.len()].to_owned();
                }
                let mut guard = self.master.readable().await.unwrap();
                let mut buf = [0u8; 8192];
                if let Ok(n) = guard.try_io(|fd| Ok(rustix::io::read(fd.get_ref(), &mut buf[..])?))
                {
                    self.screen.extend_from_slice(&buf[..n.unwrap()]);
                }
            }
        })
        .await;
        found.unwrap_or_else(|_| {
            panic!(
                "timed out waiting for {needle:?}; screen after cursor: {:?}",
                String::from_utf8_lossy(&self.screen[self.cursor..])
            )
        })
    }

    fn everything(&self) -> String {
        String::from_utf8_lossy(&self.screen).into_owned()
    }
}

#[derive(Clone, Default)]
struct Hooks {
    calls: Arc<Mutex<Vec<&'static str>>>,
    fail: bool,
}

impl GatewayHooks for Hooks {
    async fn ensure(&self) -> Result<String> {
        self.calls.lock().unwrap().push("ensure");
        if self.fail {
            bail!("gateway did not start");
        }
        Ok("shared with 1 paired device · Ctrl+\\ then u to stop".into())
    }

    async fn status(&self) -> Result<String> {
        self.calls.lock().unwrap().push("status");
        Ok("gateway running on 9727".into())
    }
}

struct Fixture {
    state: TempDir,
    home: TempDir,
    notifications: Arc<Mutex<Vec<String>>>,
}

impl Fixture {
    fn new() -> Fixture {
        Fixture {
            state: tempfile::tempdir().unwrap(),
            home: tempfile::tempdir().unwrap(),
            notifications: Arc::default(),
        }
    }

    fn options(&self, command: &[&str]) -> HostOptions {
        HostOptions {
            state_dir: self.state.path().join("wrapper"),
            shell: "/bin/sh".into(),
            command: command.iter().map(OsString::from).collect(),
            port: 0,
            prefix: 0x1C,
            shared: false,
            writable: false,
            hud: true,
            notify: false,
        }
    }

    fn env(&self, console: Console) -> Env {
        let home = self.home.path();
        let vars = [
            ("HOME", home.to_owned()),
            ("XDG_CONFIG_HOME", home.join("config")),
            ("XDG_STATE_HOME", home.join("state")),
            ("ENV", "".into()),
            ("PS1", "$ ".into()),
            ("HISTFILE", "/dev/null".into()),
        ];
        Env {
            console,
            process_signals: false,
            child_env: vars
                .into_iter()
                .map(|(k, v)| (k.into(), v.into_os_string()))
                .collect(),
            notifier: Notifier::Record(self.notifications.clone()),
        }
    }

    fn sessions(&self) -> Vec<SessionRecord> {
        list_sessions(&self.state.path().join("wrapper")).unwrap()
    }

    async fn session(&self) -> SessionRecord {
        timeout(WAIT, async {
            loop {
                if let Some(s) = self.sessions().pop() {
                    return s;
                }
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("session never registered")
    }
}

/// Runs the host and the scripted user side by side on this thread.
async fn with_host<T>(
    host: impl Future<Output = Result<i32>>,
    script: impl Future<Output = T>,
) -> (i32, T) {
    let (code, out) = timeout(Duration::from_secs(60), async {
        tokio::join!(host, script)
    })
    .await
    .expect("test timed out");
    (code.unwrap(), out)
}

fn assert_record(record: &SessionRecord, state_dir: &Path) {
    assert_eq!(record.id.len(), 12);
    assert!(
        record
            .id
            .bytes()
            .all(|b| wrapper_protocol::CODE_ALPHABET.contains(&b))
    );
    assert_eq!(record.local_token.len(), 64);
    assert!(record.local_token.bytes().all(|b| b.is_ascii_hexdigit()));
    assert!(record.port > 0);
    assert_eq!(record.pid, std::process::id());
    assert!(state_dir.join(wrapper_state::REGISTRY_FILE).exists());
    assert!(!state_dir.join("sessions.json").exists());
}

async fn connect(port: u16, token: &str) -> WsClient {
    let url = format!("ws://127.0.0.1:{port}/?token={token}");
    let (ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    WsClient(ws)
}

struct WsClient(
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
);

impl WsClient {
    async fn send(&mut self, frame: Value) {
        self.0.send(Message::text(frame.to_string())).await.unwrap();
    }

    async fn next(&mut self) -> Message {
        timeout(WAIT, self.0.next())
            .await
            .expect("no message")
            .expect("socket ended")
            .unwrap()
    }

    async fn frame(&mut self) -> Value {
        loop {
            match self.next().await {
                Message::Text(text) => {
                    let value: Value = serde_json::from_str(&text).unwrap();
                    assert!(wrapper_protocol::valid_frame(&value), "{value}");
                    return value;
                }
                Message::Close(frame) => panic!("closed: {frame:?}"),
                _ => {}
            }
        }
    }

    /// Concatenated `output` until `needle` shows up.
    async fn output_until(&mut self, needle: &str) -> String {
        let mut seen = String::new();
        while !seen.contains(needle) {
            let frame = self.frame().await;
            if frame["type"] == "output" {
                seen.push_str(frame["data"].as_str().unwrap());
            }
        }
        seen
    }

    async fn close_code(&mut self) -> u16 {
        loop {
            if let Message::Close(frame) = self.next().await {
                return frame.map_or(0, |f| u16::from(f.code));
            }
        }
    }
}

#[tokio::test]
async fn interactive_shell_owner_controls_and_registry() {
    let fx = Fixture::new();
    let mut term = Terminal::new(100, 30);
    let hooks = Hooks::default();
    let calls = hooks.calls.clone();
    let host = host::run(fx.options(&[]), hooks, fx.env(term.console()));
    let (code, ()) = with_host(host, async {
        let record = fx.session().await;
        assert_record(&record, &fx.state.path().join("wrapper"));
        assert_eq!(record.shell, "/bin/sh");
        assert!(!record.shared && !record.guest_input);
        let tag = &record.id[..6];
        term.expect(&format!("wrapper • host • {tag} • local"))
            .await;
        term.expect("$ ").await;
        // The hint waits for an idle prompt and never lands inside output.
        term.expect("controls: Ctrl+\\ then s share").await;

        term.keys(b"stty size; echo W=$WRAPPER_WRAPPED$WRAPPER_NESTING_GUARD\r")
            .await;
        term.expect("30 100").await;
        term.expect("W=11").await;

        // Size follows the owner's terminal; zero-size reports are clamped.
        term.resize(90, 20);
        // Tests leave process signals alone, so nudge the host directly.
        rustix::process::kill_process(rustix::process::getpid(), rustix::process::Signal::WINCH)
            .unwrap();
        sleep(Duration::from_millis(100)).await;
        term.keys(b"stty size\r").await;
        term.expect("20 90").await;

        // Ctrl+C reaches the foreground job through the inner line discipline.
        term.keys(b"sleep 30\r").await;
        sleep(Duration::from_millis(300)).await;
        term.keys(b"\x03").await;
        term.keys(b"echo rc=$?\r").await;
        term.expect("rc=130").await;

        term.keys(b"\x1c?").await;
        term.expect(&format!(
            "session {tag} · not shared · gateway running on 9727"
        ))
        .await;

        term.keys(b"\x1cw").await;
        term.expect("share first, then allow typing").await;

        term.keys(b"\x1cs").await;
        term.expect(&format!("wrapper • host • {tag} • shared • view"))
            .await;
        term.expect("shared with 1 paired device").await;
        let record = fx.session().await;
        assert!(record.shared && !record.guest_input);

        term.keys(b"\x1cw").await;
        term.expect("view-only devices can type").await;
        assert!(fx.session().await.guest_input);

        term.keys(b"\x1cs").await;
        term.expect("shared with 1 paired device").await;
        assert!(fx.session().await.guest_input);

        term.keys(b"\x1cu").await;
        term.expect("session unshared").await;
        let record = fx.session().await;
        assert!(!record.shared && !record.guest_input);

        term.keys(b"\x1cs\x1cu").await;
        term.expect("sharing canceled").await;
        term.keys(b"\x1c?").await;
        term.expect("not shared · gateway running").await;
        assert!(!fx.session().await.shared);

        // <prefix><prefix> is a literal Ctrl+\ (SIGQUIT here); unknown keys pass through.
        term.keys(b"\x1cx").await;
        term.keys(b"\x15echo after-$((1+1))\r").await;
        term.expect("after-2").await;

        term.keys(b"exit 3\r").await;
    })
    .await;
    assert_eq!(code, 3);
    assert_eq!(
        *calls.lock().unwrap(),
        ["status", "ensure", "ensure", "ensure", "status"]
    );
    assert!(fx.sessions().is_empty(), "session left in the registry");
    // The title HUD is cleared on exit.
    term.expect("\x1b]0;\x07").await;
}

#[tokio::test]
async fn failed_share_leaves_the_session_private() {
    let fx = Fixture::new();
    let mut term = Terminal::new(80, 24);
    let hooks = Hooks {
        fail: true,
        ..Hooks::default()
    };
    let host = host::run(fx.options(&[]), hooks, fx.env(term.console()));
    let (code, ()) = with_host(host, async {
        term.expect("$ ").await;
        term.keys(b"echo ready\r").await;
        term.expect("ready").await;
        term.keys(b"\x1cs").await;
        term.expect("could not share: gateway did not start").await;
        assert!(!fx.session().await.shared);
        term.keys(b"exit\r").await;
    })
    .await;
    assert_eq!(code, 0);
}

#[tokio::test]
async fn initial_share_is_recorded() {
    let fx = Fixture::new();
    let mut term = Terminal::new(80, 24);
    let mut options = fx.options(&["/bin/sh", "-c", "read x"]);
    options.shared = true;
    options.writable = true;
    let host = host::run(options, Hooks::default(), fx.env(term.console()));
    let (code, ()) = with_host(host, async {
        let record = fx.session().await;
        assert!(record.shared && record.guest_input);
        assert_eq!(record.shell, "/bin/sh -c read x");
        term.expect("shared • rw").await;
        term.keys(b"\r").await;
    })
    .await;
    assert_eq!(code, 0);
}

#[tokio::test]
async fn loopback_clients_replay_input_resize_and_exit() {
    let fx = Fixture::new();
    let mut term = Terminal::new(100, 30);
    let script = "echo READY; while IFS= read -r line; do eval \"$line\"; done";
    let host = host::run(
        fx.options(&["/bin/sh", "-c", script]),
        Hooks::default(),
        fx.env(term.console()),
    );
    let (code, ()) = with_host(host, async {
        term.expect("READY").await;
        let record = fx.session().await;
        let id = record.id.clone();

        let denied = tokio_tungstenite::connect_async(format!(
            "ws://127.0.0.1:{}/?token={}",
            record.port,
            "0".repeat(64)
        ))
        .await;
        match denied {
            Err(tokio_tungstenite::tungstenite::Error::Http(resp)) => {
                assert_eq!(resp.status(), 401)
            }
            other => panic!("expected 401, got {other:?}"),
        }

        let mut a = connect(record.port, &record.local_token).await;
        let opened = a.frame().await;
        assert_eq!(opened["type"], "session.opened");
        assert_eq!(opened["sessionId"], id.as_str());
        assert_eq!(opened["size"], json!({ "cols": 100, "rows": 30 }));
        assert_eq!(opened["protocolVersion"], 1);
        a.output_until("READY").await;

        a.0.send(Message::text("not json")).await.unwrap();
        assert_eq!(a.frame().await["code"], "bad_message");
        a.send(json!({ "type": "input", "sessionId": "OTHER", "data": "x" }))
            .await;
        assert_eq!(a.frame().await["code"], "wrong_session");

        a.send(json!({ "type": "input", "sessionId": id, "data": "echo got:héllo😀\r" }))
            .await;
        a.output_until("got:héllo😀").await;
        term.expect("got:héllo😀").await;

        // Owner 100x30 and viewer 50x10: everyone gets 50x10.
        a.send(json!({ "type": "resize", "sessionId": id, "size": { "cols": 50, "rows": 10 } }))
            .await;
        sleep(Duration::from_millis(50)).await;
        a.send(json!({ "type": "input", "sessionId": id, "data": "stty size\r" }))
            .await;
        a.output_until("10 50").await;

        // Multi-byte output split across frames is never cut in a character.
        a.send(json!({ "type": "input", "sessionId": id,
            "data": "i=0; while [ $i -lt 3000 ]; do printf 'é€😀'; i=$((i+1)); done; echo END$((1+1))\r" }))
            .await;
        let text = a.output_until("END2").await;
        assert!(!text.contains('\u{FFFD}'));
        assert!(text.contains(&"é€😀".repeat(3000)));
        term.expect("END2").await;

        // A late joiner sees the recent screen.
        let mut b = connect(record.port, &record.local_token).await;
        assert_eq!(b.frame().await["size"], json!({ "cols": 50, "rows": 10 }));
        b.output_until("got:héllo😀").await;

        // Detach closes normally and gives the space back.
        a.send(json!({ "type": "detach", "sessionId": id })).await;
        assert_eq!(a.close_code().await, 1000);
        b.send(json!({ "type": "input", "sessionId": id, "data": "stty size\r" }))
            .await;
        b.output_until("30 100").await;

        b.send(json!({ "type": "input", "sessionId": id, "data": "exit 5\r" }))
            .await;
        loop {
            let frame = b.frame().await;
            if frame["type"] == "session.closed" {
                assert_eq!(frame["exitCode"], 5);
                break;
            }
        }
        assert_eq!(b.close_code().await, u16::from(CloseCode::from(4001)));
    })
    .await;
    assert_eq!(code, 5);
    assert!(fx.sessions().is_empty());
}

#[tokio::test]
async fn attach_shows_and_types_into_the_session() {
    let fx = Fixture::new();
    let mut owner = Terminal::new(120, 40);
    let mut guest = Terminal::new(80, 20);
    let script = "echo READY; while IFS= read -r line; do eval \"$line\"; done";
    let host = host::run(
        fx.options(&["/bin/sh", "-c", script]),
        Hooks::default(),
        fx.env(owner.console()),
    );
    let (code, ()) = with_host(host, async {
        owner.expect("READY").await;
        let record = fx.session().await;
        let link = WsLink::connect(record.port, &record.local_token)
            .await
            .unwrap();
        let options = viewer::Options {
            session_id: &record.id,
            prefix: 0x1C,
            hud: true,
            place: "local",
            process_signals: false,
        };
        let attached = viewer::run(options, link, guest.console());
        let script = async {
            guest.expect("controls: Ctrl+\\ then d detach").await;
            guest.expect("wrapper • viewer • ").await;
            guest.expect("READY").await;
            // The viewer's terminal answering a query must not reach the program.
            guest.keys(b"\x1b[5;5Recho from-guest\r").await;
            owner.expect("from-guest").await;
            guest.expect("from-guest").await;
            guest.keys(b"stty size\r").await;
            guest.expect("20 80").await;
            guest.keys(b"\x1c?").await;
            guest.expect("· local · can type").await;
            guest.keys(b"\x1cs").await;
            guest.expect("only the session host can share").await;
            guest.keys(b"\x1cd").await;
        };
        let (code, ()) = tokio::join!(attached, script);
        assert_eq!(code.unwrap(), 0);
        assert!(!owner.everything().contains("5;5R"));
        // The host gives the owner's size back after the viewer leaves, so a
        // command typed straight away can still see the viewer's size.
        let mut size = String::new();
        for attempt in 0..50 {
            owner
                .keys(format!("stty size; echo siz\"\"e-{attempt}\r").as_bytes())
                .await;
            size = owner.expect(&format!("size-{attempt}\r\n")).await;
            if size.contains("40 120") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert!(
            size.contains("40 120"),
            "the owner's size was not restored: {size:?}"
        );
        owner.keys(b"exit 0\r").await;
    })
    .await;
    assert_eq!(code, 0);
}

#[tokio::test]
async fn remote_view_follows_caps_and_keeps_characters_whole() {
    let mut term = Terminal::new(70, 22);
    let (to_viewer, incoming) = mpsc::channel(16);
    let (outgoing, mut from_viewer) = mpsc::channel(16);
    let options = viewer::Options {
        session_id: "4J8K2PQ7XYZA",
        prefix: 0x1C,
        hud: false,
        place: "remote",
        process_signals: false,
    };
    let link = ChannelLink { incoming, outgoing };
    let view = viewer::run(options, link, term.console());
    let script = async {
        let id = "4J8K2PQ7XYZA";
        let caps = |can| json!({ "type": "viewer.caps", "sessionId": id, "peerId": "dev_x", "canInput": can });
        to_viewer.send(Incoming::Frame(caps(false))).await.unwrap();
        to_viewer
            .send(Incoming::Frame(json!({ "type": "session.opened", "sessionId": id, "size": { "cols": 70, "rows": 22 } })))
            .await
            .unwrap();
        let resize = from_viewer.recv().await.unwrap();
        assert_eq!(resize["type"], "resize");
        assert_eq!(resize["size"], json!({ "cols": 70, "rows": 22 }));
        to_viewer
            .send(Incoming::Frame(
                json!({ "type": "output", "sessionId": id, "data": "remote é\r\n" }),
            ))
            .await
            .unwrap();
        term.expect("remote é").await;

        // Watch only: typing is not sent.
        term.keys(b"ignored").await;
        sleep(Duration::from_millis(100)).await;
        while let Ok(frame) = from_viewer.try_recv() {
            assert_eq!(frame["type"], "resize");
        }

        to_viewer.send(Incoming::Frame(caps(true))).await.unwrap();
        sleep(Duration::from_millis(50)).await;
        let e = "é".as_bytes();
        term.keys(&e[..1]).await;
        sleep(Duration::from_millis(50)).await;
        term.keys(&e[1..]).await;
        let mut typed = String::new();
        while typed != "é" {
            let frame = timeout(WAIT, from_viewer.recv()).await.unwrap().unwrap();
            assert!(wrapper_protocol::valid_frame(&frame));
            // Another test's SIGWINCH reaches every viewer in this process.
            if frame["type"] == "resize" {
                continue;
            }
            assert_eq!(frame["type"], "input");
            typed.push_str(frame["data"].as_str().unwrap());
        }

        to_viewer
            .send(Incoming::Frame(
                json!({ "type": "session.closed", "sessionId": id, "exitCode": 7 }),
            ))
            .await
            .unwrap();
    };
    let (code, ()) = timeout(Duration::from_secs(30), async {
        tokio::join!(view, script)
    })
    .await
    .unwrap();
    assert_eq!(code.unwrap(), 7);
    // HUD off: no titles at all.
    assert!(!term.everything().contains("\x1b]0;"));
}

#[tokio::test]
async fn pipes_carry_only_program_output() {
    let fx = Fixture::new();
    let (in_read, mut in_write) = std::io::pipe().unwrap();
    let (mut out_read, out_write) = std::io::pipe().unwrap();
    let console = Console::new(in_read.as_fd(), out_write.as_fd()).unwrap();
    drop((in_read, out_write));
    let mut options = fx.options(&[
        "/bin/sh",
        "-c",
        "printf 'bell\\007\\007'; read x; echo \"in:$x\"; cat; echo eof",
    ]);
    options.notify = true;
    let host = host::run(options, Hooks::default(), fx.env(console));
    let writer = async move {
        use std::io::Write;
        sleep(Duration::from_millis(200)).await;
        in_write.write_all(b"abc\n").unwrap();
        drop(in_write);
    };
    let (code, ()) = with_host(host, writer).await;
    assert_eq!(code, 0);
    let mut output = String::new();
    std::io::Read::read_to_string(&mut out_read, &mut output).unwrap();
    assert_eq!(output, "bell\x07\x07in:abc\r\neof\r\n");
    // A real bell rings the doorbell once; the debounce swallows the second.
    let rung = fx.notifications.lock().unwrap().clone();
    assert_eq!(rung.len(), 1);
    assert!(rung[0].starts_with("Session ") && rung[0].ends_with(" needs you."));
}

#[tokio::test]
async fn zero_sized_terminal_falls_back_to_80x24() {
    let fx = Fixture::new();
    let mut term = Terminal::new(0, 0);
    let host = host::run(
        fx.options(&["/bin/sh", "-c", "stty size"]),
        Hooks::default(),
        fx.env(term.console()),
    );
    let (code, ()) = with_host(host, async {
        term.expect("24 80").await;
    })
    .await;
    assert_eq!(code, 0);
}

#[test]
fn ids_and_tokens() {
    let ids: Vec<String> = (0..100).map(|_| host::session_id()).collect();
    for id in &ids {
        assert_eq!(id.len(), 12);
        assert!(
            id.bytes()
                .all(|b| wrapper_protocol::CODE_ALPHABET.contains(&b))
        );
    }
    assert_ne!(ids[0], ids[1]);
    let token = host::local_token();
    assert_eq!(token.len(), 64);
    assert!(
        token
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    );
}

/// Asks as Claude Code does, and notes the number of the question.
const ASK: &str = r#"
stty -icanon -echo min 1
ask() {
  printf '\033[2J\033[H──────────────────\r\n Bash command\r\n\r\n╌╌╌╌╌╌╌╌\r\n %s\r\n╌╌╌╌╌╌╌╌\r\n' "$2"
  printf ' Do you want to proceed?\r\n ❯ 1. Yes\r\n   2. No\r\n\r\n esc to cancel\r\n'
  echo "$1" > asked
}
"#;

/// Asks one question after the other, each on a clean screen, and notes every
/// key with the question that was on the screen when it came. `n` skips to the
/// next question without an answer, and `s` asks the same one again.
const AGENT: &str = r#"
n=1
while :; do
  ask "$n" "make step-$n"
  while key=$(dd bs=1 count=1 2>/dev/null); [ "$key" = "$(printf '\033')" ]; do
    dd bs=1 count=2 >/dev/null 2>&1
  done
  echo "$key $n" >> keys
  case $key in
    q) exit 0 ;;
    s) ;;
    *) n=$((n + 1)) ;;
  esac
done
"#;

struct Agent<'a> {
    fx: &'a Fixture,
    record: SessionRecord,
}

impl Agent<'_> {
    /// A program with the name of an agent.
    fn options(fx: &Fixture, script: &str) -> HostOptions {
        let program = fx.home.path().join("claude");
        let script = format!("cd \"${{0%/*}}\" || exit 9\n{ASK}\n{script}");
        std::fs::write(&program, script).unwrap();
        fx.options(&["/bin/sh", program.to_str().unwrap()])
    }

    async fn start(fx: &Fixture) -> Agent<'_> {
        let record = fx.session().await;
        Agent { fx, record }
    }

    /// Waits until the agent asks question `n`, and returns its id.
    async fn asks(&self, n: u32, other_than: &str) -> String {
        timeout(WAIT, async {
            loop {
                let id = self.fx.session().await.wait.and_then(|w| w.question);
                if let Some(id) = id.filter(|id| self.asked() == n && id != other_than) {
                    return id;
                }
                sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("question {n} never came"))
    }

    fn asked(&self) -> u32 {
        let asked = std::fs::read_to_string(self.fx.home.path().join("asked"));
        asked.unwrap_or_default().trim().parse().unwrap_or(0)
    }

    /// The keys the agent got, each with the question it was for.
    async fn keys(&self, count: usize) -> Vec<String> {
        timeout(WAIT, async {
            loop {
                let keys = std::fs::read_to_string(self.fx.home.path().join("keys"));
                let keys: Vec<_> = keys
                    .unwrap_or_default()
                    .lines()
                    .map(str::to_owned)
                    .collect();
                if keys.len() >= count {
                    return keys;
                }
                sleep(Duration::from_millis(2)).await;
            }
        })
        .await
        .expect("the agent got fewer keys")
    }

    async fn answer(&self, id: &str, choice: usize) -> bool {
        let SessionRecord {
            port, local_token, ..
        } = &self.record;
        let url = format!("ws://127.0.0.1:{port}/?token={local_token}&answer={id}&choice={choice}");
        let (ws, response) = tokio_tungstenite::connect_async(url).await.unwrap();
        assert!(response.headers().contains_key(crate::ANSWER_HEADER));
        let Message::Text(text) = WsClient(ws).next().await else {
            panic!("no verdict");
        };
        serde_json::from_str::<Value>(&text).unwrap()["answered"] == true
    }

    /// Past the time in which an answer could meet someone else's typing.
    async fn settle(&self) {
        sleep(crate::answer::QUIET + Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn an_answer_reaches_only_its_own_question() {
    let fx = Fixture::new();
    let term = Terminal::new(80, 24);
    let host = host::run(
        Agent::options(&fx, AGENT),
        Hooks::default(),
        fx.env(term.console()),
    );
    let (code, ()) = with_host(host, async {
        let agent = Agent::start(&fx).await;
        let first = agent.asks(1, "").await;
        assert!(!agent.answer("another", 0).await);
        assert!(!agent.answer(&first, 2).await, "there is no third choice");
        assert!(agent.answer(&first, 1).await);
        assert_eq!(agent.keys(1).await, ["2 1"]);

        // One answer each, and none for the question after it.
        let second = agent.asks(2, &first).await;
        agent.settle().await;
        assert!(!agent.answer(&first, 0).await);
        assert!(agent.answer(&second, 0).await);
        assert_eq!(agent.keys(2).await, ["2 1", "1 2"]);

        // The same words asked again are another question.
        let third = agent.asks(3, &second).await;
        term.keys(b"s").await;
        let again = agent.asks(3, &third).await;
        agent.settle().await;
        // A terminal that loses its focus says so. That is nobody typing.
        term.keys(b"\x1b[O").await;
        sleep(Duration::from_millis(20)).await;
        assert!(!agent.answer(&third, 0).await);
        assert!(agent.answer(&again, 0).await);
        assert_eq!(agent.keys(4).await[2..], ["s 3", "1 3"]);

        term.keys(b"q").await;
    })
    .await;
    assert_eq!(code, 0);
}

/// The owner types at the same moment as two devices answer. Whoever is
/// first, no answer may land in the question after it.
#[tokio::test]
async fn answers_race_the_keyboard_and_each_other() {
    let fx = Fixture::new();
    let term = Terminal::new(80, 24);
    let host = host::run(
        Agent::options(&fx, AGENT),
        Hooks::default(),
        fx.env(term.console()),
    );
    let (code, ()) = with_host(host, async {
        let agent = Agent::start(&fx).await;
        let (mut id, mut answered, mut stale) = (String::new(), Vec::new(), 0);
        for round in 0..16u64 {
            agent.settle().await;
            let n = agent.asked();
            id = agent.asks(n, &id).await;
            // From well before the answers to well after them.
            let owner = async {
                sleep(Duration::from_micros(round * 300)).await;
                term.keys(b"n").await;
            };
            let device = async |later: u64| {
                sleep(Duration::from_micros((15 - round) * 300 + later)).await;
                agent.answer(&id, 0).await
            };
            let ((), a, b) = tokio::join!(owner, device(0), device(round % 3 * 300));
            assert!(!(a && b), "two answers to one question");
            if a || b {
                answered.push(format!("1 {n}"));
            } else {
                stale += 1;
            }
        }
        agent.settle().await;
        let keys = agent.keys(16 + answered.len()).await;
        let got: Vec<_> = keys.into_iter().filter(|k| k.starts_with('1')).collect();
        assert_eq!(got, answered, "{stale} answers were refused");
        assert!(
            stale > 0 && !answered.is_empty(),
            "no race: {stale} refused"
        );
        term.keys(b"q").await;
    })
    .await;
    assert_eq!(code, 0);
}

/// The program moves on by itself, and the answer is sent before the host has
/// had a turn to read the new question.
#[tokio::test]
async fn an_answer_checks_output_nobody_has_read_yet() {
    let script = r#"
ask 1 ls
while [ ! -e go ]; do sleep 0.01; done
ask 2 'make release'
key=$(dd bs=1 count=1 2>/dev/null)
echo "$key" > keys
"#;
    let fx = Fixture::new();
    let term = Terminal::new(80, 24);
    let options = Agent::options(&fx, script);
    let host = host::run(options, Hooks::default(), fx.env(term.console()));
    let (code, ()) = with_host(host, async {
        let agent = Agent::start(&fx).await;
        let id = agent.asks(1, "").await;
        // Connected, but the answer goes out only after the screen changed.
        std::fs::write(fx.home.path().join("go"), "").unwrap();
        // Blocks this thread, and with it the host.
        while agent.asked() != 2 {
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_millis(5));
        assert!(!agent.answer(&id, 0).await);
        term.keys(b"x").await;
    })
    .await;
    assert_eq!(code, 0);
    let keys = std::fs::read_to_string(fx.home.path().join("keys")).unwrap();
    assert_eq!(keys.trim(), "x");
}

/// What a recorded agent printed until `mark`.
fn recorded(name: &str, mark: &str) -> String {
    let path = format!(
        "{}/../../tools/recordings/agents/{name}.cast",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap();
    let events = text
        .lines()
        .skip(1)
        .map(|l| serde_json::from_str(l).unwrap());
    events
        .take_while(|event: &Value| event[1] != "m" || event[2] != mark)
        .filter(|event| event[1] == "o")
        .map(|event| event[2].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn a_question_reaches_the_registry_and_loopback() {
    let fx = Fixture::new();
    let mut term = Terminal::new(120, 40);
    // A program with the name of an agent that prints what the agent printed.
    let bin = tempfile::tempdir().unwrap();
    let program = bin.path().join("claude");
    let output = recorded("claude-120", "command");
    std::fs::write(bin.path().join("command"), output).unwrap();
    let script = "cd \"${0%/*}\"; stty raw -echo; cat command; dd bs=1 count=5 >/dev/null 2>&1; printf '\\033[H\\033[J'; echo GONE; dd bs=1 count=1";
    std::fs::write(&program, script).unwrap();
    let host = host::run(
        fx.options(&["/bin/sh", program.to_str().unwrap()]),
        Hooks::default(),
        fx.env(term.console()),
    );
    let waits = async |expected: bool| {
        timeout(WAIT, async {
            loop {
                let record = fx.session().await;
                if record.waiting == expected {
                    return record;
                }
                sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("the registry never changed")
    };
    let ask = async |record: &SessionRecord| -> Value {
        let url = format!(
            "ws://127.0.0.1:{}/?token={}&question=1",
            record.port, record.local_token
        );
        let (ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        let mut client = WsClient(ws);
        let Message::Text(answer) = client.next().await else {
            panic!("expected one text message");
        };
        serde_json::from_str(&answer).unwrap()
    };
    with_host(host, async {
        let record = waits(true).await;
        let wait = record.wait.clone().unwrap();
        assert_eq!(wait.kind, Some(wrapper_state::WaitKind::Permission));
        assert_eq!(wait.agent.as_deref(), Some("Claude Code"));
        let question = ask(&record).await;
        assert_eq!(question["id"], wait.question.clone().unwrap());
        assert_eq!(question["command"], "npm test");
        assert_eq!(question["complete"], true);
        assert_eq!(
            question["choices"][0],
            json!({ "label": "Yes", "role": "allow" })
        );
        // Nothing that was asked is on disk.
        let file = fx.state.path().join("wrapper/sessions-direct.json");
        assert!(!std::fs::read_to_string(file).unwrap().contains("npm test"));

        // The terminal itself answers: that is no key.
        term.keys(b"\x1b[I").await;
        sleep(Duration::from_millis(300)).await;
        assert_eq!(fx.session().await.wait, Some(wait.clone()));
        // A key that leaves the question: another id, the same wait.
        term.keys(b"x").await;
        waits(false).await;
        assert_eq!(ask(&record).await, json!({}));
        let again = waits(true).await.wait.unwrap();
        assert_eq!(again.since, wait.since);
        assert_ne!(again.question, wait.question);

        term.keys(b"y").await;
        term.expect("GONE").await;
        waits(false).await;
        sleep(Duration::from_millis(1500)).await;
        assert!(!fx.session().await.waiting);
        term.keys(b"\x03").await;
    })
    .await;
}
