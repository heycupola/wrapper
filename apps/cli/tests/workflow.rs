//! Public CLI exercised across process boundaries, including the detached
//! gateway. No ambient user config, shell profiles, public listeners or tunnel.

use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use wrapper_state::{list_sessions, private_dir, write_private};

struct Computer(tempfile::TempDir);

impl Computer {
    fn new() -> Self {
        let root = tempfile::tempdir_in("/tmp").unwrap();
        let cfg = root.path().join("config/wrapper");
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        private_dir(&cfg).unwrap();
        write_private(&cfg.join("config.json"), &json!({
            "remote":"off",
            "gateway":{"bind":"127.0.0.1","port":port,"hosts":[format!("ws://127.0.0.1:{port}")]}
        })).unwrap();
        Self(root)
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_wrapper"));
        cmd.env_clear()
            .env("HOME", self.0.path())
            .env("XDG_CONFIG_HOME", self.0.path().join("config"))
            .env("XDG_STATE_HOME", self.0.path().join("state"))
            .env("PATH", "/usr/bin:/bin")
            .env("SHELL", "/bin/sh")
            .env("WRAPPER_NOTIFY", "off")
            .env("WRAPPER_HUD", "off")
            .env("CI", "1")
            .current_dir(self.0.path())
            .args(args);
        cmd
    }

    fn run(&self, args: &[&str]) -> String {
        let out = self.command(args).output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.run(args)).unwrap()
    }

    fn start(&self, args: &[&str]) -> Session {
        Session::spawn(&mut self.command(args))
    }
}

impl Session {
    fn spawn(command: &mut Command) -> Self {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdout = child.stdout.take().unwrap();
        let (sender, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut buf = [0; 4096];
            while let Ok(n) = stdout.read(&mut buf) {
                if n == 0 || sender.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        Session {
            child,
            rx,
            buffer: Vec::new(),
        }
    }
}

impl Computer {
    fn pair(&self, device: &Computer, viewer: bool) {
        let mut args = vec!["pair", "--uri-only"];
        if viewer {
            args.push("--view-only");
        }
        let mut ticket = self.start(&args);
        let uri = ticket.until("\n");
        assert!(uri.starts_with("wrapper://pair?"));
        let mut client = device.start(&["remote", "add", "--name", "test-host", "-"]);
        client.write(&uri);
        client.until("Paired with test-host");
        client.wait(0);
        ticket.wait(0);
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        if self.0.path().join("state/wrapper/gateway.json").exists() {
            let _ = self.command(&["gateway", "stop"]).output();
        }
    }
}

struct Session {
    child: Child,
    rx: Receiver<Vec<u8>>,
    buffer: Vec<u8>,
}

impl Session {
    fn write(&mut self, keys: &str) {
        self.child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(keys.as_bytes())
            .unwrap();
    }

    fn until(&mut self, needle: &str) -> String {
        let start = Instant::now();
        loop {
            if let Some(i) = self
                .buffer
                .windows(needle.len())
                .position(|w| w == needle.as_bytes())
            {
                return String::from_utf8_lossy(
                    &self.buffer.drain(..i + needle.len()).collect::<Vec<_>>(),
                )
                .into_owned();
            }
            let timeout = Duration::from_secs(8).saturating_sub(start.elapsed());
            match self.rx.recv_timeout(timeout) {
                Ok(bytes) => self.buffer.extend(bytes),
                Err(e) => panic!(
                    "waiting for {needle:?}: {e}; status {:?}",
                    self.child.try_wait()
                ),
            }
        }
    }

    fn wait(&mut self, code: i32) {
        let start = Instant::now();
        while self.child.try_wait().unwrap().is_none() {
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "process did not exit"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(self.child.wait().unwrap().code(), Some(code));
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn two_cli_processes_pair_exchange_pty_bytes_and_revoke() {
    let host = Computer::new();
    let guest = Computer::new();
    let mut session = host.start(&["share", "--", "/bin/sh", "-c",
        "stty -echo; echo READY; while IFS= read -r msg; do [ \"$msg\" = quit ] && exit 17; printf 'reply:%s\\n' \"$msg\"; done"]);
    session.until("READY");
    assert!(host.run(&["status"]).contains("shared"));
    host.pair(&guest, false);
    let id = list_sessions(&host.0.path().join("state/wrapper"))
        .unwrap()
        .remove(0)
        .id;
    let args = ["attach", "--remote", "test-host", "--id", &id];
    let mut attached = guest.start(&args);
    attached.until("READY");
    attached.write("from-device\r");
    session.until("reply:from-device");
    attached.until("reply:from-device");
    let devices = host.run(&["devices"]);
    let device_id = devices.split_whitespace().next().unwrap();
    assert!(device_id.starts_with("dev_") && devices.contains("owner"));
    host.run(&["devices", "revoke", device_id, "--yes"]);
    attached.wait(1);
    assert!(!guest.command(&args).output().unwrap().status.success());
    // The PTY is still alive. Re-pair the revoked client with a more
    // restrictive role; the owner must allow guest input explicitly.
    host.pair(&guest, true);
    let mut viewer = guest.start(&args);
    viewer.until("READY");
    viewer.until("reply:from-device");
    viewer.write("not-authorized\r");
    assert!(session.rx.recv_timeout(Duration::from_millis(120)).is_err());
    session.write("still-viewing\r");
    assert!(
        !viewer
            .until("reply:still-viewing")
            .contains("reply:not-authorized")
    );
    session.until("reply:still-viewing");
    session.write("\x1cw");
    // Pipes intentionally receive no HUD. Check the first accepted line
    // after the live caps update, not an arbitrary rendering delay.
    let start = Instant::now();
    loop {
        viewer.write("allowed\r");
        if let Ok(data) = session.rx.recv_timeout(Duration::from_millis(80)) {
            session.buffer.extend(data);
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(3));
    }
    assert!(
        !session
            .until("reply:allowed")
            .contains("reply:not-authorized")
    );
    session.write("\x1cu");
    viewer.wait(1);
    assert!(!guest.command(&args).output().unwrap().status.success());
    host.run(&["gateway", "stop"]);
    let offline = host.run(&["devices"]);
    assert!(offline.contains("viewer"));
    host.run(&[
        "devices",
        "revoke",
        offline.split_whitespace().next().unwrap(),
        "-y",
    ]);
    assert!(host.run(&["gateway", "status"]).contains("not running"));
    session.write("quit\r");
    session.wait(17);
    assert!(host.run(&["status"]).contains("No active"));
}

#[test]
fn paired_computers_can_be_listed_and_removed() {
    let host = Computer::new();
    let guest = Computer::new();
    assert!(guest.run(&["remote", "list"]).contains("No paired"));
    assert_eq!(guest.json(&["remote", "list", "--json"]), json!([]));
    let mut session = host.start(&["share", "--", "/bin/sh", "-c", "echo READY; read x"]);
    session.until("READY");
    host.pair(&guest, false);

    let file = guest.0.path().join("config/wrapper/remotes.json");
    let saved: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let token = saved["test-host"]["token"].as_str().unwrap();
    let text = guest.run(&["remote", "list"]);
    let listed = guest.json(&["remote", "list", "--json"]);
    assert!(text.starts_with("test-host  ws://127.0.0.1:"));
    assert_eq!(listed[0]["name"], "test-host");
    assert_eq!(listed[0]["addresses"], saved["test-host"]["addresses"]);
    assert!(!text.contains(token) && !listed.to_string().contains(token));

    let devices = host.json(&["devices", "--json"]);
    let device = devices[0]["id"].as_str().unwrap();
    assert_eq!(listed[0]["deviceId"], device);
    assert_eq!(devices[0]["role"], "owner");

    // Removal is never implied without a terminal to confirm it on.
    let remove = ["remote", "remove", "test-host"];
    assert!(!guest.command(&remove).output().unwrap().status.success());
    assert_eq!(guest.json(&["remote", "list", "--json"]), listed);
    let removed = guest.run(&["remote", "remove", "test-host", "--yes"]);
    assert!(removed.contains(&format!("wrapper devices revoke {device}")));
    assert!(!std::fs::read_to_string(&file).unwrap().contains(token));
    for args in [
        &["remote", "remove", "test-host", "--yes"][..],
        &["attach", "--remote", "test-host"],
    ] {
        let out = guest.command(args).output().unwrap();
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("wrapper remote list"));
    }
    // The name is free again.
    host.pair(&guest, false);
    session.write("quit\r");
    session.wait(0);
}

#[test]
fn status_json_describes_sessions_without_their_token() {
    let computer = Computer::new();
    assert_eq!(computer.json(&["status", "--json"]), json!([]));
    assert_eq!(computer.json(&["devices", "--json"]), json!([]));
    let mut session = computer.start(&["run", "--", "/bin/sh", "-c", "echo READY; read x"]);
    session.until("READY");
    let record = list_sessions(&computer.0.path().join("state/wrapper"))
        .unwrap()
        .remove(0);
    assert_eq!(
        computer.json(&["status", "--json"]),
        json!([{
            "id": record.id,
            "pid": record.pid,
            "port": record.port,
            "title": record.label.unwrap_or(record.shell),
            "cwd": record.cwd,
            "createdAt": record.created_at,
            "shared": false,
            "guestInput": false,
            "waiting": false,
        }])
    );
    session.write("quit\r");
    session.wait(0);
}

#[test]
fn completions_offer_public_commands_only() {
    let computer = Computer::new();
    for shell in ["bash", "zsh", "fish"] {
        let script = computer.run(&["completions", shell]);
        for word in ["share", "attach", "remove", "view-only"] {
            assert!(script.contains(word), "{shell}: {word}");
        }
        assert!(!script.contains("shell-host"), "{shell}");
    }
    assert!(!computer.0.path().join("state").exists());
}

#[test]
fn local_only_and_profile_dry_run_are_network_free() {
    let computer = Computer::new();
    computer.run(&["install", "--dry-run", "--shell", "bash"]);
    assert!(!computer.0.path().join(".bashrc").exists());
    for action in ["install", "install", "uninstall"] {
        computer.run(&[action, "--shell", "bash", "--yes"]);
    }
    assert_eq!(
        std::fs::read(computer.0.path().join(".bashrc")).unwrap(),
        b""
    );
    let mut local = computer.start(&[
        "run",
        "--",
        "/bin/sh",
        "-c",
        "printf 'started\\n'; read x; echo answer:$x",
    ]);
    local.until("started");
    assert!(computer.run(&["status"]).contains("local"));
    assert!(
        !computer
            .0
            .path()
            .join("state/wrapper/gateway.json")
            .exists()
    );
    assert!(!computer.0.path().join("config/wrapper/gateway").exists());
    local.write("yes\r");
    local.until("answer:yes");
    local.wait(0);
    assert_eq!(
        computer.run(&["--version"]).trim(),
        env!("CARGO_PKG_VERSION")
    );
    assert!(computer.run(&["--help"]).contains("share"));
}

#[test]
fn license_prints_embedded_terms_without_touching_state() {
    let computer = Computer::new();
    let out = computer.command(&["license"]).output().unwrap();
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    assert_eq!(out.stdout, include_bytes!("../../../LICENSE"));
    assert!(computer.run(&["--help"]).contains("license"));
    assert!(
        computer
            .run(&["license", "--help"])
            .contains("license terms")
    );
    let entries: Vec<_> = std::fs::read_dir(computer.0.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(entries, ["config"]);
    assert_eq!(
        std::fs::read_dir(computer.0.path().join("config/wrapper"))
            .unwrap()
            .count(),
        1
    );
    assert_eq!(
        computer.run(&["--version"]),
        format!("{}\n", env!("CARGO_PKG_VERSION"))
    );
}

/// Optional cross-language test. The peer is a local test executable built
/// from the viewer sources, never a production device or a stored credential.
/// It reads one ephemeral loopback URI on stdin and sends the line `interop`.
#[test]
#[ignore = "requires the separately built viewer test executable"]
fn external_viewer_interop() {
    let program = std::env::var_os("WRAPPER_TEST_VIEWER")
        .expect("set WRAPPER_TEST_VIEWER to the local viewer test executable");
    let host = Computer::new();
    let mut session = host.start(&[
        "share",
        "--",
        "/bin/sh",
        "-c",
        "stty -echo; echo READY; read x; echo reply:$x; read quit",
    ]);
    session.until("READY");
    let mut ticket = host.start(&["pair", "--uri-only"]);
    let uri = ticket.until("\n");
    let guest = tempfile::tempdir().unwrap();
    let mut client = Session::spawn(
        Command::new(program)
            .env_clear()
            .env("HOME", guest.path())
            .env("PATH", "/bin:/usr/bin")
            .current_dir(guest.path()),
    );
    client.write(&uri);
    client.child.stdin.take();
    session.until("reply:interop");
    client.wait(0);
    ticket.wait(0);
    session.write("quit\r");
    session.wait(0);
}

/// `cargo test --release -p wrapper --test workflow measure_local_session -- --ignored --nocapture`
/// Wall clock includes spawning the CLI and waiting for it. PTY measurements
/// include both pipes and a real shell read/printf loop, not a mocked parser.
#[test]
#[ignore = "release benchmark; not a timing gate on shared runners"]
fn measure_local_session() {
    fn report(name: &str, mut timings: Vec<Duration>) {
        timings.sort_unstable();
        println!(
            "{name}: n={}, p50={:?}, p95={:?}",
            timings.len(),
            timings[timings.len() / 2],
            timings[timings.len() * 95 / 100]
        );
    }
    fn footprint(pid: u32) -> String {
        let ps = Command::new("ps")
            .args(["-p", &pid.to_string(), "-o", "rss=,time="])
            .output()
            .unwrap();
        assert!(ps.status.success());
        String::from_utf8(ps.stdout).unwrap().trim().to_owned()
    }
    let computer = Computer::new();
    println!(
        "binary: {} bytes",
        std::fs::metadata(env!("CARGO_BIN_EXE_wrapper"))
            .unwrap()
            .len()
    );
    for arg in ["--version", "status"] {
        let timings = (0..100)
            .map(|_| {
                let start = Instant::now();
                computer.run(&[arg]);
                start.elapsed()
            })
            .collect();
        report(arg, timings);
    }
    let mut session = computer.start(&[
        "run",
        "--",
        "/bin/sh",
        "-c",
        "stty -echo; echo READY; while read -r line; do printf '%s\\n' \"$line\"; done",
    ]);
    session.until("READY");
    let pid = session.child.id();
    println!("idle host before (KiB RSS / CPU time): {}", footprint(pid));
    assert!(matches!(
        session.rx.recv_timeout(Duration::from_secs(3)),
        Err(mpsc::RecvTimeoutError::Timeout)
    ));
    println!(
        "idle host after 3s (KiB RSS / CPU time): {}",
        footprint(pid)
    );
    report(
        "PTY line round trip",
        (0..1000)
            .map(|_| {
                let start = Instant::now();
                session.write("ping\r");
                session.until("ping\r\n");
                start.elapsed()
            })
            .collect(),
    );
    session.write("\x04");
    session.wait(0);
}
