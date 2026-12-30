//! `wrapper attach --remote` in a real terminal, over a network that delays,
//! loses packets and goes away.

#[allow(dead_code)]
#[path = "../../../tools/xtask/src/net/link.rs"]
mod link;

use link::{Conditions, Link};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use serde_json::json;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wrapper_state::{list_sessions, private_dir, write_private};
use wrapper_terminal::{Size, screen::Terminal};

const WAIT: Duration = Duration::from_secs(20);
const SIZE: Size = Size { cols: 60, rows: 12 };

fn wrapper(home: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_wrapper"));
    command
        .env_clear()
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("PATH", "/usr/bin:/bin")
        .env("SHELL", "/bin/sh")
        .env("TERM", "xterm-256color")
        .env("WRAPPER_NOTIFY", "off")
        .env("CI", "1")
        .current_dir(home)
        .args(args);
    command
}

fn eventually(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < WAIT, "waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A program in a terminal of its own. Everything it wrote stays in `seen`.
struct Window {
    child: Child,
    keys: File,
    screen: Arc<Mutex<(Terminal, Vec<u8>)>>,
}

impl Window {
    fn open(mut command: Command) -> Window {
        let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
        grantpt(&master).unwrap();
        unlockpt(&master).unwrap();
        let name = ptsname(&master, Vec::new()).unwrap();
        let name = name.into_string().unwrap();
        let slave = OpenOptions::new()
            .read(true)
            .write(true)
            .open(name)
            .unwrap();
        let size = rustix::termios::Winsize {
            ws_col: SIZE.cols,
            ws_row: SIZE.rows,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        rustix::termios::tcsetwinsize(&slave, size).unwrap();
        let child = command
            .stdin(Stdio::from(slave.try_clone().unwrap()))
            .stdout(Stdio::from(slave.try_clone().unwrap()))
            .stderr(Stdio::from(slave))
            .spawn()
            .unwrap();
        let keys = File::from(master);
        let mut output = keys.try_clone().unwrap();
        let screen = Arc::new(Mutex::new((Terminal::new(SIZE), Vec::new())));
        let shared = screen.clone();
        std::thread::spawn(move || {
            let mut buf = [0; 4096];
            while let Ok(n @ 1..) = output.read(&mut buf) {
                let mut screen = shared.lock().unwrap();
                screen.0.feed(&buf[..n]);
                screen.1.extend_from_slice(&buf[..n]);
            }
        });
        Window {
            child,
            keys,
            screen,
        }
    }

    fn text(&self) -> String {
        self.screen.lock().unwrap().0.screen(0).text().join("\n")
    }

    fn until(&self, needle: &str) {
        let start = Instant::now();
        while !self.text().contains(needle) {
            assert!(
                start.elapsed() < WAIT,
                "waiting for {needle:?} on\n{}",
                self.text()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn seen(&self) -> String {
        String::from_utf8_lossy(&self.screen.lock().unwrap().1).into_owned()
    }

    fn write(&mut self, keys: &str) {
        self.keys.write_all(keys.as_bytes()).unwrap();
    }

    fn wait(&mut self, code: i32) {
        eventually("the end", || self.child.try_wait().unwrap().is_some());
        assert_eq!(self.child.wait().unwrap().code(), Some(code));
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Home(tempfile::TempDir);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = wrapper(self.0.path(), &["gateway", "stop"]).output();
    }
}

const PROGRAM: &str = r#"
for n in $(seq 30); do echo "line $n"; done
echo READY
while IFS= read -r line; do
  case $line in
    secret) printf 'Password: '; stty -echo; IFS= read -r word; stty echo; echo; echo "got ${#word}";;
    wait) wrapper=$WRAPPER_TEST_BINARY; "$wrapper" notify --state waiting; echo waiting;;
    quit) exit 9;;
    *) echo "reply:$line";;
  esac
done
"#;

#[test]
fn a_remote_terminal_survives_a_lost_network() {
    let host = Home(tempfile::tempdir_in("/tmp").unwrap());
    let guest = Home(tempfile::tempdir_in("/tmp").unwrap());
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let conditions = Conditions {
        round_trip: Duration::from_millis(200),
        loss: 0.05,
    };
    let link = Link::start(([127, 0, 0, 1], port).into(), conditions).unwrap();
    let config = host.0.path().join("config/wrapper");
    private_dir(&config).unwrap();
    write_private(
        &config.join("config.json"),
        &json!({ "remote": "off", "gateway": {
            "bind": "127.0.0.1", "port": port, "hosts": [format!("ws://{}", link.address)]
        } }),
    )
    .unwrap();

    let mut share = wrapper(host.0.path(), &["share", "--", "/bin/sh", "-c", PROGRAM]);
    share.env("WRAPPER_TEST_BINARY", env!("CARGO_BIN_EXE_wrapper"));
    let mut owner = Window::open(share);
    owner.until("READY");
    let mut ticket = wrapper(host.0.path(), &["pair", "--uri-only"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut client = wrapper(guest.0.path(), &["remote", "add", "--name", "work", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut uri = String::new();
    let mut out = std::io::BufReader::new(ticket.stdout.take().unwrap());
    std::io::BufRead::read_line(&mut out, &mut uri).unwrap();
    client
        .stdin
        .take()
        .unwrap()
        .write_all(uri.as_bytes())
        .unwrap();
    assert!(client.wait().unwrap().success());
    ticket.wait().unwrap();

    let state = host.0.path().join("state/wrapper");
    let waiting = || list_sessions(&state).unwrap()[0].waiting;
    let mut remote = Window::open(wrapper(guest.0.path(), &["attach", "--remote", "work"]));
    remote.until("READY");
    // What had scrolled away before is in the scrollback, once and in order.
    eventually("scrollback", || {
        let screen = remote.screen.lock().unwrap();
        let lines: Vec<_> = screen.0.history(u64::MAX, u64::MAX).1.collect();
        lines.iter().filter(|l| l.starts_with("line ")).count() >= 19
    });
    {
        let screen = remote.screen.lock().unwrap();
        let lines = screen.0.history(u64::MAX, u64::MAX).1;
        let lines: Vec<_> = lines.filter(|l| l.starts_with("line ")).collect();
        let expected: Vec<_> = (1..=lines.len()).map(|n| format!("line {n}")).collect();
        assert_eq!(lines, expected);
    }
    remote.write("hello\r");
    remote.until("reply:hello");

    // Nothing typed at a password prompt is ever drawn.
    remote.write("secret\r");
    remote.until("Password:");
    let before = remote.seen().len();
    for key in ["Z", "Q", "Z", "Q"] {
        remote.write(key);
        std::thread::sleep(Duration::from_millis(60));
    }
    remote.write("\r");
    remote.until("got 4");
    let drawn = &remote.seen()[before..];
    assert!(!drawn.contains(['Z', 'Q']), "{drawn:?}");

    // The program says that it waits, and typing ends that.
    remote.write("wait\r");
    remote.until("reply:hello");
    eventually("waiting", waiting);
    remote.write("x\r");
    eventually("not waiting", || !waiting());

    link.hang_up();
    remote.until("[wrapper] reconnecting");
    owner.write("meanwhile\r");
    owner.until("reply:meanwhile");
    remote.write("lost\r");
    std::thread::sleep(Duration::from_millis(300));
    link.restore();
    remote.until("reply:meanwhile");
    remote.write("after\r");
    remote.until("reply:after");
    assert!(!owner.text().contains("lost"));

    remote.write("quit\r");
    remote.wait(9);
    owner.wait(9);
    // The shell goes on below, on a line of its own.
    let seen = remote.seen();
    let rest = seen.trim_end_matches("\x1b]0;\x07");
    assert!(rest.ends_with("\x1b[m\r\n"), "{seen:?}");
}
