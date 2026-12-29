//! `cargo xtask net`: what a phone sees of a session on a bad network, with
//! the raw stream and with a synchronized screen (GATEWAY.md section 5.2).
//! Runs the real program and gateway; only the network between is simulated.

mod link;
mod phone;

use anyhow::{Context, Result, bail, ensure};
use link::{Conditions, Link};
use phone::Phone;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use wrapper_terminal::{Size, screen::Terminal};

const USAGE: &str =
    "usage: cargo xtask net [--trip <ms>] [--loss <percent>] [--minutes <n>] [recording.cast…]
Needs `cargo build --release -p wrapper` first. Without a recording it uses tools/recordings.";
const LINES: usize = 200_000;

/// One recorded piece of output and when it came.
fn events(file: &Path) -> Result<(Size, Vec<(Duration, String)>)> {
    let text = std::fs::read_to_string(file).with_context(|| file.display().to_string())?;
    let mut lines = text.lines();
    let head: Value = serde_json::from_str(lines.next().context("empty recording")?)?;
    let size = Size::from_json(&json!({ "cols": head["width"], "rows": head["height"] }))
        .context("the recording has no size")?;
    let mut events = Vec::new();
    for line in lines {
        let event: Value = serde_json::from_str(line)?;
        if event[1] == "o" {
            let at = Duration::from_secs_f64(event[0].as_f64().context("time")?);
            events.push((at, event[2].as_str().context("output")?.to_owned()));
        }
    }
    Ok((size, events))
}

fn clock() -> f64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.unwrap_or_default().as_secs_f64()
}

/// The program inside the measured session. It starts and ends with a key,
/// and notes when it drew the last thing.
pub fn program(args: &[String]) -> Result<()> {
    let [scene, note] = args else { bail!(USAGE) };
    let mut key = [0; 64];
    let mut stdin = std::io::stdin().lock();
    let mut out = std::io::stdout().lock();
    let _ = Command::new("stty").args(["raw", "-echo"]).status();
    out.write_all(b"ready")?;
    out.flush()?;
    ensure!(stdin.read(&mut key)? > 0, "no key");
    out.write_all(b"\x1b[H\x1b[2J")?;
    if scene == "flood" {
        drop(stdin);
        let (sender, stopped) = std::sync::mpsc::channel();
        std::thread::spawn(move || sender.send(std::io::stdin().read(&mut [0; 64])));
        for n in (0..LINES).cycle() {
            write!(out, "line {n} of a program that prints without a pause\r\n")?;
            if stopped.try_recv().is_ok() {
                break;
            }
        }
        out.write_all(b"\x1b[H\x1b[2Jstopped")?;
    } else {
        let start = Instant::now();
        for (at, data) in events(Path::new(scene))?.1 {
            out.flush()?;
            std::thread::sleep(at.saturating_sub(start.elapsed()));
            out.write_all(data.as_bytes())?;
        }
    }
    out.flush()?;
    std::fs::write(note, clock().to_string())?;
    // The one who measures ends the session.
    std::thread::sleep(Duration::from_secs(120));
    Ok(())
}

/// A computer with a gateway and one shared session, all in one directory.
struct Computer {
    home: tempfile::TempDir,
    binary: PathBuf,
    port: u16,
    session: Option<Child>,
}

impl Computer {
    fn start(binary: &Path, scene: &str) -> Result<Computer> {
        let home = tempfile::tempdir()?;
        let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
        let config = home.path().join("config/wrapper");
        wrapper_state::private_dir(&config)?;
        wrapper_state::write_private(
            &config.join("config.json"),
            &json!({ "remote": "off", "gateway": {
                "bind": "127.0.0.1", "port": port, "hosts": [format!("ws://127.0.0.1:{port}")]
            } }),
        )?;
        let mut computer = Computer {
            home,
            binary: binary.to_owned(),
            port,
            session: None,
        };
        let program = std::env::current_exe()?;
        let session = computer
            .wrapper()
            .args(["share", "--"])
            .arg(program)
            .args(["net-program", scene])
            .arg(computer.note())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        computer.session = Some(session);
        Ok(computer)
    }

    fn note(&self) -> PathBuf {
        self.home.path().join("finished")
    }

    fn wrapper(&self) -> Command {
        let mut command = Command::new(&self.binary);
        let home = self.home.path();
        command
            .env_clear()
            .env("HOME", home)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_STATE_HOME", home.join("state"))
            .env("PATH", "/usr/bin:/bin")
            .env("SHELL", "/bin/sh")
            .env("WRAPPER_NOTIFY", "off")
            .env("CI", "1");
        command
    }

    /// Waits for the session, then returns a pairing link.
    fn pair(&self) -> Result<String> {
        let state = self.home.path().join("state/wrapper");
        let start = Instant::now();
        while !wrapper_state::list_sessions(&state).is_ok_and(|s| s.iter().any(|s| s.shared)) {
            ensure!(start.elapsed().as_secs() < 20, "the session did not start");
            std::thread::sleep(Duration::from_millis(50));
        }
        let mut child = self
            .wrapper()
            .args(["pair", "--uri-only"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut line = String::new();
        let mut out = std::io::BufReader::new(child.stdout.take().context("stdout")?);
        std::io::BufRead::read_line(&mut out, &mut line)?;
        // It waits until the phone has paired, and says so.
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut out, &mut std::io::sink());
            child.wait()
        });
        Ok(line.trim().to_owned())
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        if let Some(mut session) = self.session.take() {
            let _ = session.kill();
            let _ = session.wait();
        }
        let _ = self.wrapper().args(["gateway", "stop"]).output();
    }
}

struct Row {
    scene: String,
    synchronized: bool,
    text: String,
}

fn seconds(duration: f64) -> String {
    format!("{duration:.1} s")
}

struct Setup {
    computer: Computer,
    link: Link,
    phone: Phone,
}

async fn setup(
    binary: &Path,
    scene: &str,
    size: Size,
    conditions: Conditions,
    synchronized: bool,
) -> Result<Setup> {
    let computer = Computer::start(binary, scene)?;
    let link = Link::start(([127, 0, 0, 1], computer.port).into(), conditions)?;
    let (computer, uri) = tokio::task::spawn_blocking(move || {
        let uri = computer.pair();
        (computer, uri)
    })
    .await?;
    let mut phone = Phone::pair(&uri?, link.address, size, synchronized).await?;
    phone.open().await?;
    phone
        .until(|p| p.text().iter().any(|l| l == "ready"))
        .await?;
    Ok(Setup {
        computer,
        link,
        phone,
    })
}

/// Bytes, and how long after the program the phone shows its last screen.
async fn recorded(binary: PathBuf, file: PathBuf, net: Conditions, sync: bool) -> Result<Row> {
    let (size, events) = events(&file)?;
    let mut last = Terminal::new(size);
    events
        .iter()
        .for_each(|(_, data)| last.feed(data.as_bytes()));
    let last = last.screen(0);
    let scene = file.to_string_lossy().into_owned();
    let mut s = setup(&binary, &scene, size, net, sync).await?;
    let before = s.link.bytes();
    s.phone.key("\r").await?;
    let note = s.computer.note();
    s.phone
        .until(|p| note.exists() && p.text() == last.text() && p.cursor() == last.cursor())
        .await
        .with_context(|| format!("{scene}: the last screen never came"))?;
    let behind = clock() - std::fs::read_to_string(&note)?.parse::<f64>()?;
    let [up, down] = s.link.bytes();
    Ok(Row {
        scene: file
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into(),
        synchronized: sync,
        text: format!(
            "{:>7} bytes down, {:>6} up, last screen after {}",
            down - before[1],
            up - before[0],
            seconds(behind)
        ),
    })
}

/// How long a program that prints without a pause goes on after a key.
async fn flood(binary: PathBuf, net: Conditions, sync: bool) -> Result<Row> {
    let size = Size { cols: 52, rows: 34 };
    let mut s = setup(&binary, "flood", size, net, sync).await?;
    s.phone.key("\r").await?;
    let started = Instant::now();
    let stopped = async {
        s.phone.listen(Duration::from_secs(8)).await?;
        let start = Instant::now();
        s.phone.key("q").await?;
        s.phone
            .until(|p| p.text().first().is_some_and(|l| l == "stopped"))
            .await?;
        anyhow::Ok(start.elapsed().as_secs_f64())
    };
    let text = match stopped.await {
        Ok(time) => format!("shows that it stopped {} after the key", seconds(time)),
        // The gateway gives up on a device that falls too far behind.
        Err(_) if !sync => {
            let time = seconds(started.elapsed().as_secs_f64());
            format!("connection lost after {time}")
        }
        Err(e) => return Err(e.context("flood")),
    };
    Ok(Row {
        scene: "flood".into(),
        synchronized: sync,
        text,
    })
}

/// What it takes to show the current screen after 30 seconds without a network.
async fn dropped(binary: PathBuf, file: PathBuf, net: Conditions, sync: bool) -> Result<Row> {
    let (size, _) = events(&file)?;
    let mut s = setup(&binary, &file.to_string_lossy(), size, net, sync).await?;
    s.phone.key("\r").await?;
    s.phone.listen(Duration::from_secs(5)).await?;
    s.link.cut();
    s.phone.listen(Duration::from_secs(30)).await?;
    s.link.restore();
    let before = s.link.bytes();
    let start = Instant::now();
    s.phone.reconnect().await?;
    let messages = s.phone.messages;
    s.phone.until(|p| p.messages > messages).await?;
    let [_, down] = s.link.bytes();
    Ok(Row {
        scene: "30 s drop".into(),
        synchronized: sync,
        text: format!(
            "current screen in {} message, {} after the network is back, {} bytes down",
            s.phone.messages - messages,
            seconds(start.elapsed().as_secs_f64()),
            down - before[1]
        ),
    })
}

/// Whether one connection lasts, with a program that keeps drawing.
async fn lasting(binary: PathBuf, net: Conditions, minutes: u64) -> Result<Row> {
    let size = Size { cols: 52, rows: 34 };
    let mut s = setup(&binary, "flood", size, net, true).await?;
    s.phone.key("\r").await?;
    let before = (s.link.connections(), s.link.bytes()[1]);
    let messages = s.phone.messages;
    let longest = s.phone.listen(Duration::from_secs(60 * minutes)).await?;
    ensure!(s.link.connections() == before.0, "it connected again");
    Ok(Row {
        scene: format!("{minutes} min flood"),
        synchronized: true,
        text: format!(
            "one connection, {} screens, {} bytes down, longest wait {}",
            s.phone.messages - messages,
            s.link.bytes()[1] - before.1,
            seconds(longest.as_secs_f64())
        ),
    })
}

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let mut files = Vec::new();
    let (mut trip, mut loss, mut minutes) = (300.0, 5.0, 0u64);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut number = || -> Result<f64> { Ok(args.next().context(USAGE)?.parse()?) };
        match &**arg {
            "--trip" => trip = number()?,
            "--loss" => loss = number()?,
            "--minutes" => minutes = number()? as u64,
            flag if flag.starts_with('-') => bail!(USAGE),
            file => files.push(Path::new(file).canonicalize()?),
        }
    }
    let shipped = root.join("tools/recordings");
    if files.is_empty() {
        for name in ["claude", "codex", "vim", "htop", "text"] {
            files.push(shipped.join(name).with_extension("cast"));
        }
    }
    let binary = root.join("target/release/wrapper");
    ensure!(binary.exists(), "{USAGE}");
    let net = Conditions {
        round_trip: Duration::from_secs_f64(trip / 1000.0),
        loss: loss / 100.0,
    };
    println!(
        "{trip} ms there and back, {loss} % lost, {:.0} KB/s",
        net.rate() / 1000.0
    );
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let rows: Vec<Result<Row>> = runtime.block_on(async {
        let mut jobs = Vec::new();
        for sync in [false, true] {
            for file in &files {
                jobs.push(tokio::spawn(recorded(
                    binary.clone(),
                    file.clone(),
                    net,
                    sync,
                )));
            }
            jobs.push(tokio::spawn(flood(binary.clone(), net, sync)));
            jobs.push(tokio::spawn(dropped(
                binary.clone(),
                files[0].clone(),
                net,
                sync,
            )));
        }
        if minutes > 0 {
            jobs.push(tokio::spawn(lasting(binary.clone(), net, minutes)));
        }
        let mut rows = Vec::new();
        for job in jobs {
            rows.push(job.await.map_err(Into::into).and_then(|row| row));
        }
        rows
    });
    let mut failed = false;
    let mut done = Vec::new();
    for row in rows {
        match row {
            Ok(row) => done.push(row),
            Err(e) => {
                failed = true;
                eprintln!("failed: {e:#}");
            }
        }
    }
    done.sort_by(|a, b| (&a.scene, a.synchronized).cmp(&(&b.scene, b.synchronized)));
    for row in done {
        let kind = if row.synchronized { "screen" } else { "raw" };
        println!("{:<12} {kind:<7} {}", row.scene, row.text);
    }
    ensure!(!failed, "not everything could be measured");
    Ok(())
}
