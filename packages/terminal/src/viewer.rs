//! A terminal displaying someone else's session: `attach` over the loopback
//! WebSocket, `view` over frames the CLI relays from a remote gateway.

use crate::Incoming;
use crate::console::{Console, Event as Signal, READ_BYTES, RawMode, Screen, Signals};
use crate::feedback::{self, BEL, CLEAR_TITLE, Hud, Role};
use crate::frame::{Frames, Update, parse_update};
use crate::input::{Command, PrefixFilter, prefix_label, strip_terminal_replies};
use crate::mirror::Mirror;
use crate::server;
use crate::text::{FRAME_BYTES, Utf8Stream, chunks};
use crate::vt::Scanner;
use anyhow::{Context, Result};
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep, sleep_until};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

const CONNECT_ATTEMPTS: u32 = 5;
/// How long a message stays over a synchronized screen.
const NOTICE: Duration = Duration::from_secs(4);
const CONNECT_RETRY: Duration = Duration::from_millis(100);

/// Where frames come from and go to.
pub(crate) trait Link {
    /// `None` once the connection is gone.
    async fn recv(&mut self) -> Option<Incoming>;
    async fn send(&mut self, frame: Value) -> bool;
}

pub(crate) struct WsLink(WebSocketStream<MaybeTlsStream<TcpStream>>);

impl WsLink {
    pub async fn connect(port: u16, token: &str) -> Result<WsLink> {
        let url = format!("ws://127.0.0.1:{port}/?token={token}");
        let mut attempt = 1;
        loop {
            match tokio_tungstenite::connect_async_with_config(&url, Some(server::config()), true)
                .await
            {
                Ok((ws, _)) => return Ok(WsLink(ws)),
                Err(e) if attempt >= CONNECT_ATTEMPTS => {
                    // The URL carries the token; keep it out of errors.
                    return Err(e).with_context(|| format!("connecting to 127.0.0.1:{port}"));
                }
                Err(_) => {
                    attempt += 1;
                    sleep(CONNECT_RETRY).await;
                }
            }
        }
    }
}

impl Link for WsLink {
    async fn recv(&mut self) -> Option<Incoming> {
        loop {
            let text = match self.0.next().await? {
                Ok(Message::Text(text)) => text.to_string(),
                Ok(Message::Binary(bytes)) => String::from_utf8(bytes.into()).ok()?,
                Ok(Message::Close(_)) | Err(_) => return None,
                Ok(_) => continue,
            };
            if let Ok(value) = serde_json::from_str(&text) {
                return Some(Incoming::Frame(value));
            }
        }
    }

    async fn send(&mut self, frame: Value) -> bool {
        self.0.send(Message::text(frame.to_string())).await.is_ok()
    }
}

pub(crate) struct ChannelLink {
    pub incoming: mpsc::Receiver<Incoming>,
    pub outgoing: mpsc::Sender<Value>,
}

impl Link for ChannelLink {
    async fn recv(&mut self) -> Option<Incoming> {
        self.incoming.recv().await
    }

    async fn send(&mut self, frame: Value) -> bool {
        self.outgoing.send(frame).await.is_ok()
    }
}

pub(crate) struct Options<'a> {
    pub session_id: &'a str,
    pub prefix: u8,
    pub hud: bool,
    /// HUD status once connected: `local` or `remote`.
    pub place: &'static str,
    pub process_signals: bool,
}

pub(crate) async fn run(
    options: Options<'_>,
    mut link: impl Link,
    console: Console,
) -> Result<i32> {
    let Console {
        mut input,
        output,
        raw,
    } = console;
    let mut viewer = Viewer {
        frames: Frames::new(options.session_id),
        tag: options.session_id.chars().take(6).collect(),
        label: prefix_label(options.prefix),
        hud: options.hud,
        place: options.place,
        output,
        raw,
        scanner: Scanner::default(),
        prefix: PrefixFilter::new(options.prefix),
        utf8: Utf8Stream::default(),
        opened: false,
        can_input: true,
        title_dirty: false,
        injected: Vec::new(),
        mirror: None,
        notice_until: None,
    };
    let mut signals = Signals::new(options.process_signals)?;
    if let Some(raw) = &mut viewer.raw {
        raw.enter()?;
    }
    let hint = format!(
        "viewing {} · {} · session keeps running",
        viewer.tag,
        feedback::controls_hint(Role::Viewer, &viewer.label)
    );
    viewer.inject(&feedback::inline(&hint));
    viewer.paint_title();

    let mut buf = vec![0u8; READ_BYTES];
    let mut input_open = true;
    let code = loop {
        let deadline = viewer.prefix.deadline();
        let screen_deadline = viewer.screen_deadline();
        tokio::select! {
            biased;
            signal = signals.recv() => match signal {
                Signal::Resize => viewer.send_size(&mut link).await,
                Signal::Quit(n) => {
                    link.send(viewer.frames.detach()).await;
                    break 128 + n;
                }
                Signal::Stop => {
                    if let Some(raw) = &mut viewer.raw {
                        raw.suspend();
                    }
                    viewer.send_size(&mut link).await;
                }
                Signal::Continue => {
                    if let Some(raw) = &mut viewer.raw {
                        let _ = raw.enter();
                    }
                }
            },
            read = input.read(&mut buf), if input_open => match read {
                Ok(0) | Err(_) if input.is_tty() => {
                    link.send(viewer.frames.detach()).await;
                    break 128 + rustix::process::Signal::HUP.as_raw();
                }
                Ok(0) | Err(_) => input_open = false,
                Ok(n) => {
                    if let Some(code) = viewer.keys(&buf[..n], &mut link).await {
                        break code;
                    }
                }
            },
            () = viewer.output.write_pending(), if viewer.output.backlog() > 0 => {}
            frame = link.recv(), if viewer.output.backlog() < READ_BYTES * 4 => match frame {
                None => {
                    viewer.leave_screen();
                    viewer.inject(&feedback::inline("disconnected"));
                    break 0;
                }
                Some(Incoming::Lost) => viewer.lost(),
                Some(Incoming::Frame(frame)) => match parse_update(frame) {
                    Update::Opened(_) => {
                        viewer.opened = true;
                        if let Some(mirror) = &mut viewer.mirror {
                            mirror.reconnected();
                            viewer.notice(None);
                        }
                        viewer.send_size(&mut link).await;
                        viewer.paint_title();
                    }
                    Update::Output(data) => viewer.show(data.as_bytes()),
                    Update::Screen(frame) => {
                        let now = Instant::now();
                        let mirror = viewer.mirror();
                        if let Some(seq) = mirror.apply(frame, now.into_std()) {
                            viewer.paint();
                            link.send(viewer.frames.confirm(seq)).await;
                        }
                    }
                    Update::Lines(lines) => {
                        let size = viewer.output.size();
                        let out = viewer.mirror().fill(lines, size);
                        viewer.show(out.as_bytes());
                    }
                    Update::Caps { can_input } => {
                        viewer.can_input = can_input;
                        if let Some(mirror) = viewer.mirror.as_mut().filter(|_| !can_input) {
                            mirror.forget_guesses();
                            viewer.paint();
                        }
                        viewer.paint_title();
                    }
                    Update::Closed(code) => break code.unwrap_or(0),
                    Update::Ignored => {}
                },
            },
            () = sleep_until(screen_deadline.unwrap_or_else(Instant::now)), if screen_deadline.is_some() => {
                if viewer.notice_until.is_some_and(|at| at <= Instant::now()) {
                    viewer.notice(None);
                }
                let mirror = viewer.mirror.as_mut().filter(|_| viewer.opened);
                if let Some((before, count)) = mirror.and_then(|m| m.ask(Instant::now().into_std())) {
                    link.send(viewer.frames.history(before, count)).await;
                }
            }
            () = sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => {
                let mut out = Vec::new();
                viewer.prefix.expire(&mut out);
                viewer.send_input(&out, &mut link).await;
                viewer.paint_title();
            }
        }
    };
    viewer.leave_screen();
    if viewer.hud && viewer.output.is_tty() {
        viewer.title_dirty = false;
        viewer.output.push(CLEAR_TITLE);
    }
    viewer.output.drain(Duration::from_secs(1)).await;
    drop(viewer.raw.take());
    Ok(code)
}

struct Viewer {
    frames: Frames,
    tag: String,
    label: String,
    hud: bool,
    place: &'static str,
    output: Screen,
    raw: Option<RawMode>,
    scanner: Scanner,
    prefix: PrefixFilter,
    utf8: Utf8Stream,
    opened: bool,
    can_input: bool,
    title_dirty: bool,
    injected: Vec<u8>,
    /// Set once the host sends a synchronized screen.
    mirror: Option<Mirror>,
    notice_until: Option<Instant>,
}

impl Viewer {
    fn mirror(&mut self) -> &mut Mirror {
        if self.mirror.is_none() {
            // Moves what the terminal shows into its scrollback.
            let rows = self.output.size().map_or(0, |s| usize::from(s.rows));
            self.output.push("\n".repeat(rows.max(1) - 1).as_bytes());
        }
        self.mirror
            .get_or_insert_with(|| Mirror::new(Instant::now().into_std()))
    }

    fn paint(&mut self) {
        let size = self.output.size();
        if let Some(mirror) = &mut self.mirror {
            let out = mirror.paint(size);
            self.show(out.as_bytes());
        }
    }

    fn notice(&mut self, text: Option<&str>) {
        self.notice_until = text.map(|_| Instant::now() + NOTICE);
        if let Some(mirror) = &mut self.mirror {
            mirror.notice(text.map(|t| format!(" [wrapper] {t}")));
            self.paint();
        }
    }

    /// A message to the person at this terminal.
    fn tell(&mut self, text: &str) {
        if self.mirror.is_some() {
            self.notice(Some(text));
        } else {
            self.inject(&feedback::inline(text));
        }
    }

    fn lost(&mut self) {
        self.opened = false;
        if let Some(mirror) = &mut self.mirror {
            mirror.forget_guesses();
        }
        self.tell(&format!("reconnecting · {} then d to leave", self.label));
        self.notice_until = None;
        self.paint_title();
    }

    fn leave_screen(&mut self) {
        if let Some(mirror) = self.mirror.take() {
            self.show(mirror.leave().as_bytes());
        }
    }

    fn screen_deadline(&self) -> Option<Instant> {
        let mirror = self.mirror.as_ref().filter(|_| self.opened);
        let ask = mirror.and_then(Mirror::deadline).map(Instant::from_std);
        self.notice_until.into_iter().chain(ask).min()
    }

    fn show(&mut self, bytes: &[u8]) {
        self.output.push(bytes);
        let scan = self.scanner.scan(bytes);
        self.title_dirty |= scan.title && self.hud;
        self.flush_injected();
    }

    /// `Some(exit code)` when the keys end the viewer.
    async fn keys(&mut self, bytes: &[u8], link: &mut impl Link) -> Option<i32> {
        let mut clean = Vec::with_capacity(bytes.len());
        strip_terminal_replies(bytes, &mut clean);
        let was_armed = self.prefix.armed();
        let mut forward = Vec::with_capacity(clean.len());
        let mut commands = Vec::new();
        self.prefix.feed(&clean, &mut forward, &mut commands);
        self.send_input(&forward, link).await;
        let armed = self.prefix.armed();
        if armed != was_armed || !commands.is_empty() {
            self.paint_title();
            if armed && !was_armed && self.hud {
                self.inject(BEL);
            }
        }
        for command in commands {
            match command {
                Command::Detach => {
                    link.send(self.frames.detach()).await;
                    return Some(0);
                }
                Command::Status => {
                    let access = if self.can_input {
                        "can type"
                    } else {
                        "watch only"
                    };
                    let line = format!("viewing {} · {} · {access}", self.tag, self.status());
                    self.tell(&line);
                }
                Command::Share | Command::Unshare | Command::Typing => {
                    self.tell("only the session host can share or allow typing");
                    self.inject(BEL);
                }
            }
        }
        None
    }

    async fn send_input(&mut self, bytes: &[u8], link: &mut impl Link) {
        if bytes.is_empty() || !self.opened || !self.can_input {
            return;
        }
        let mut text = String::new();
        self.utf8.decode(bytes, &mut text);
        for chunk in chunks(&text, FRAME_BYTES) {
            let now = Instant::now().into_std();
            let n = self.mirror.as_mut().map(|m| m.typed(chunk, now));
            link.send(self.frames.input(chunk, n)).await;
        }
        self.paint();
    }

    async fn send_size(&mut self, link: &mut impl Link) {
        if let Some(mirror) = &mut self.mirror {
            mirror.repaint();
            self.paint();
        }
        if !self.opened {
            return;
        }
        if let Some(size) = self.output.size() {
            link.send(self.frames.resize(size)).await;
        }
    }

    fn status(&self) -> &'static str {
        if self.opened {
            self.place
        } else {
            "connecting"
        }
    }

    fn paint_title(&mut self) {
        if self.hud {
            self.title_dirty = true;
            self.flush_injected();
        }
    }

    fn inject(&mut self, bytes: &[u8]) {
        if self.output.is_tty() {
            self.injected.extend_from_slice(bytes);
            self.flush_injected();
        }
    }

    fn flush_injected(&mut self) {
        if !self.output.is_tty() || !self.scanner.at_ground() {
            return;
        }
        if std::mem::take(&mut self.title_dirty) {
            let title = Hud {
                role: Role::Viewer,
                tag: &self.tag,
                status: self.status(),
                access: self
                    .opened
                    .then_some(if self.can_input { "rw" } else { "view" }),
                armed: self.prefix.armed(),
            }
            .title();
            self.output.push(&title);
        }
        if !self.injected.is_empty() {
            let injected = std::mem::take(&mut self.injected);
            self.output.push(&injected);
        }
    }
}
