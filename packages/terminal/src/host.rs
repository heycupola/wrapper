//! The session host: one PTY, the owner's terminal wired straight to it, and
//! a loopback WebSocket for everyone else.

use crate::agent::{self, Agent};
use crate::answer::{self, Verdict};
use crate::console::{Console, Event as Signal, Keyboard, READ_BYTES, RawMode, Screen, Signals};
use crate::feedback::{self, BEL, CLEAR_TITLE, Hud, Notifier, Role};
use crate::frame::{Frames, Request};
use crate::input::{Command, PrefixFilter, prefix_label, strip_terminal_replies};
use crate::pty::{Pty, Spawn};
use crate::replay::{REPLAY_BYTES, Replay};
use crate::screen::{Screen as Picture, Terminal};
use crate::server::{self, CLOSE_NORMAL, CLOSE_SESSION_ENDED, Event};
use crate::size::{Consensus, Participant, Size};
use crate::sync::{self, Kept, Watcher};
use crate::text::{FRAME_BYTES, Utf8Stream, chunks};
use crate::vt::Scanner;
use crate::waiting::{self, Change, Waiting};
use crate::{GatewayHooks, HostOptions};
use anyhow::{Context, Result};
use rustix::process::Pid;
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::net::Ipv4Addr;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::sync::mpsc::error::TrySendError;
use tokio::time::{Instant, sleep_until, timeout};
use tokio_tungstenite::tungstenite::Message;
use wrapper_state::{SessionRecord, now, register, set_share, unregister};

/// Owner keystrokes wait for the program below this; above it the keyboard
/// is not read, which pushes back on a paste into a busy program.
const INPUT_HIGH: usize = 64 * 1024;
/// Viewer input beyond this is dropped rather than buffered without bound.
const INPUT_CAP: usize = 1024 * 1024;
/// The PTY is not read while this much output waits for the terminal.
const OUTPUT_HIGH: usize = 256 * 1024;
/// Output drained after the program exits, in case something keeps writing.
const DRAIN_CAP: usize = 4 * 1024 * 1024;

/// Output taken in before an answer is checked. A program that has even more
/// to say is not waiting.
const ANSWER_CAP: usize = 256 * 1024;

const NOTE_POLL: Duration = Duration::from_millis(250);
const NOTE_QUIET: Duration = Duration::from_millis(150);
const OWNER_INPUT_GRACE: Duration = Duration::from_secs(5);
const DOORBELL_DEBOUNCE: Duration = Duration::from_secs(30);
const EXIT_GRACE: Duration = Duration::from_secs(2);

const INTERACTIVE_SHELLS: [&str; 6] = ["zsh", "bash", "fish", "sh", "dash", "ksh"];

/// Process-wide resources `host` takes from the real process; tests inject
/// their own terminal and keep signal dispositions untouched.
pub(crate) struct Env {
    pub console: Console,
    pub process_signals: bool,
    pub child_env: Vec<(OsString, OsString)>,
    pub notifier: Notifier,
}

pub(crate) async fn run(options: HostOptions, hooks: impl GatewayHooks, env: Env) -> Result<i32> {
    let Console { input, output, raw } = env.console;
    let signals = Signals::new(env.process_signals)?;
    let id = session_id();
    let token = local_token();
    let owner_size = output.size();
    let size = owner_size.unwrap_or(Size::DEFAULT);

    let argv = if options.command.is_empty() {
        shell_argv(&options.shell)
    } else {
        options.command.clone()
    };
    let mut child_env: Vec<(OsString, OsString)> = vec![
        ("WRAPPER_WRAPPED".into(), "1".into()),
        ("WRAPPER_NESTING_GUARD".into(), "1".into()),
        // For `wrapper notify --state`.
        ("WRAPPER_SESSION_ID".into(), id.clone().into()),
    ];
    if std::env::var_os("TERM").is_none_or(|t| t.is_empty()) {
        child_env.push(("TERM".into(), "xterm-256color".into()));
    }
    child_env.extend(env.child_env);
    let (pty, child) = Pty::spawn(Spawn {
        argv: &argv,
        env: &child_env,
        size,
        termios: raw.as_ref().map(RawMode::saved),
    })?;

    let started = async {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, options.port))
            .await
            .with_context(|| format!("binding 127.0.0.1:{}", options.port))?;
        let port = listener.local_addr()?.port();
        register(
            &options.state_dir,
            SessionRecord {
                id: id.clone(),
                pid: std::process::id(),
                port,
                cwd: std::env::current_dir()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                shell: if options.command.is_empty() {
                    options.shell.to_string_lossy().into_owned()
                } else {
                    display(&argv)
                },
                label: None,
                created_at: now(),
                shared: options.shared,
                guest_input: options.shared && options.writable,
                waiting: false,
                wait: None,
                local_token: token.clone(),
            },
        )?;
        anyhow::Ok(listener)
    }
    .await;
    let listener = match started {
        Ok(listener) => listener,
        Err(e) => {
            pty.hangup();
            return Err(e);
        }
    };
    let registered = Registered {
        state_dir: options.state_dir.clone(),
        id: id.clone(),
    };

    let frames = Arc::new(Frames::new(&id));
    let (events_tx, events) = mpsc::channel(64);
    let server = AbortOnDrop(tokio::spawn(server::serve(
        listener,
        token,
        frames.clone(),
        events_tx,
    )));
    let (hooks_tx, hook_results) = mpsc::unbounded_channel();

    let mut sizes = Consensus::default();
    if let Some(s) = owner_size {
        sizes.set(Participant::Owner, s);
    }
    let mut host = Host {
        tag: id[..6].to_owned(),
        label: prefix_label(options.prefix),
        share: Share {
            shared: options.shared,
            guest: options.shared && options.writable,
        },
        prefix: PrefixFilter::new(options.prefix),
        options,
        hooks: Arc::new(hooks),
        hooks_tx,
        frames,
        pty,
        pty_size: size,
        output,
        raw,
        pty_in: Vec::new(),
        scanner: Scanner::default(),
        utf8: Utf8Stream::default(),
        text: String::new(),
        replay: Replay::new(REPLAY_BYTES),
        terminal: Terminal::new(size),
        seq: 0,
        kept: Kept::default(),
        registry: None,
        waiting: Waiting::default(),
        clients: Vec::new(),
        sizes,
        sharing: false,
        share_epoch: 0,
        notes: Vec::new(),
        note_due: None,
        injected: Vec::new(),
        title_dirty: false,
        notifier: env.notifier,
        last_typed: None,
        last_owner_input: None,
        last_doorbell: None,
        last_output: Instant::now(),
        server,
        _registered: registered,
    };
    if let Some(raw) = &mut host.raw {
        raw.enter()?;
    }
    host.start();
    Ok(host
        .serve(input, child, events, hook_results, signals)
        .await)
}

/// The accept loop ends with the host, however the host ends.
struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

struct Registered {
    state_dir: PathBuf,
    id: String,
}

impl Drop for Registered {
    fn drop(&mut self) {
        let _ = unregister(&self.state_dir, &self.id);
    }
}

#[derive(Clone, Copy)]
struct Share {
    shared: bool,
    guest: bool,
}

impl Share {
    fn describe(self) -> &'static str {
        match (self.shared, self.guest) {
            (false, _) => "not shared",
            (true, true) => "shared with paired devices, guest typing on",
            (true, false) => "shared with paired devices, guests watch only",
        }
    }
}

enum HookResult {
    Share(u64, Result<String>),
    Status(Result<String>),
    /// The agent that a process in the foreground is, if it is one.
    Program(Pid, Option<&'static Agent>),
}

struct Client {
    id: u64,
    tx: mpsc::Sender<Message>,
    /// Set for a synchronized screen; the others get the raw stream.
    watcher: Option<Watcher>,
}

/// One hot PTY can fill the entire bounded queue before Tokio schedules the
/// socket writers on this thread. Give them one turn, shared across viewers.
/// Never wait on an individual viewer or grow its queue.
async fn queue_frame(clients: impl Iterator<Item = &Client>, message: Message) -> Vec<u64> {
    let mut slow = Vec::new();
    let mut yielded = false;
    for client in clients {
        match client.tx.try_send(message.clone()) {
            Ok(()) => continue,
            Err(TrySendError::Full(frame)) => {
                if !yielded {
                    tokio::task::yield_now().await;
                    yielded = true;
                }
                if client.tx.try_send(frame).is_ok() {
                    continue;
                }
            }
            Err(TrySendError::Closed(_)) => {}
        }
        slow.push(client.id);
    }
    slow
}

/// A message held until the shell sits at a prompt.
struct Note {
    text: String,
    until: Instant,
    notify_on_give_up: bool,
}

struct Host<H> {
    options: HostOptions,
    hooks: Arc<H>,
    hooks_tx: mpsc::UnboundedSender<HookResult>,
    tag: String,
    label: String,
    frames: Arc<Frames>,
    pty: Pty,
    pty_size: Size,
    output: Screen,
    raw: Option<RawMode>,
    prefix: PrefixFilter,
    /// Bytes for the program that did not fit in the PTY yet.
    pty_in: Vec<u8>,
    scanner: Scanner,
    utf8: Utf8Stream,
    text: String,
    replay: Replay,
    /// What the program shows, for synchronized screens.
    terminal: Terminal,
    /// Number of the last screen.
    seq: u64,
    kept: Kept,
    /// The registry as it was when a key last looked for a waiting program.
    registry: Option<wrapper_state::Stamp>,
    waiting: Waiting,
    clients: Vec<Client>,
    sizes: Consensus,
    share: Share,
    sharing: bool,
    share_epoch: u64,
    notes: Vec<Note>,
    note_due: Option<Instant>,
    /// Wrapper's own bytes for the owner's screen, held while program output
    /// is inside an escape sequence or a character.
    injected: Vec<u8>,
    title_dirty: bool,
    notifier: Notifier,
    /// When anyone last typed, on this keyboard or on a device.
    last_typed: Option<Instant>,
    last_owner_input: Option<Instant>,
    last_doorbell: Option<Instant>,
    last_output: Instant,
    server: AbortOnDrop,
    _registered: Registered,
}

enum End {
    Exited(ExitStatus),
    Signal(i32),
    Failed,
}

impl<H: GatewayHooks> Host<H> {
    fn start(&mut self) {
        self.paint_title();
        if self.output.is_tty() {
            let hint = feedback::controls_hint(Role::Host, &self.label);
            self.note(hint, Duration::from_secs(5), false);
            if self.share.shared {
                let message = self.share_message();
                self.note(message, Duration::from_secs(30), self.options.hud);
            }
        }
    }

    async fn serve(
        &mut self,
        mut input: Keyboard,
        mut child: tokio::process::Child,
        mut events: mpsc::Receiver<Event>,
        mut hook_results: mpsc::UnboundedReceiver<HookResult>,
        mut signals: Signals,
    ) -> i32 {
        let mut in_buf = vec![0u8; READ_BYTES];
        let mut out_buf = vec![0u8; READ_BYTES];
        let mut input_open = true;
        let mut pty_open = true;
        let end = loop {
            let prefix_deadline = self.prefix.deadline();
            let note_check = self.note_due;
            let screen_due = self.screen_due();
            let look = self.waiting.due();
            tokio::select! {
                biased;
                signal = signals.recv() => match signal {
                    Signal::Resize => self.owner_resized(),
                    Signal::Quit(n) => break End::Signal(n),
                    Signal::Stop => {
                        if let Some(raw) = &mut self.raw {
                            raw.suspend();
                        }
                        self.owner_resized();
                        self.pty.redraw();
                    }
                    Signal::Continue => {
                        if let Some(raw) = &mut self.raw {
                            let _ = raw.enter();
                        }
                    }
                },
                read = input.read(&mut in_buf), if input_open && self.pty_in.len() < INPUT_HIGH => match read {
                    Ok(0) | Err(_) if input.is_tty() => break End::Signal(rustix::process::Signal::HUP.as_raw()),
                    Ok(0) | Err(_) => {
                        // End of piped input is end of file for the program.
                        input_open = false;
                        self.send_pty(b"\x04", INPUT_CAP);
                    }
                    Ok(n) => self.owner_input(&in_buf[..n]),
                },
                read = self.pty.read(&mut out_buf), if pty_open && self.output.backlog() < OUTPUT_HIGH => match read {
                    Ok(n) if n > 0 => self.program_output(&out_buf[..n]).await,
                    _ => pty_open = false,
                },
                () = self.output.write_pending(), if self.output.backlog() > 0 => {}
                written = self.pty.write(&self.pty_in), if !self.pty_in.is_empty() => match written {
                    Ok(n) => drop(self.pty_in.drain(..n)),
                    Err(_) => self.pty_in.clear(),
                },
                Some(event) = events.recv() => self.event(event).await,
                Some(result) = hook_results.recv() => self.hook_done(result),
                () = sleep_until(prefix_deadline.unwrap_or_else(Instant::now)), if prefix_deadline.is_some() => {
                    let mut out = Vec::new();
                    self.prefix.expire(&mut out);
                    self.send_pty(&out, INPUT_CAP);
                    self.paint_title();
                }
                () = sleep_until(note_check.unwrap_or_else(Instant::now)), if note_check.is_some() => self.show_notes(),
                () = sleep_until(screen_due.unwrap_or_else(Instant::now)), if screen_due.is_some() => self.send_screens(false),
                () = sleep_until(look.unwrap_or_else(Instant::now)), if look.is_some() => self.look(),
                status = child.wait() => break status.map_or(End::Failed, End::Exited),
            }
        };
        self.finish(end, child, &mut events).await
    }

    async fn finish(
        &mut self,
        end: End,
        mut child: tokio::process::Child,
        events: &mut mpsc::Receiver<Event>,
    ) -> i32 {
        let (code, exit_code) = match end {
            End::Exited(status) => {
                self.drain_pty().await;
                let code = status
                    .code()
                    .unwrap_or_else(|| 128 + status.signal().unwrap_or(0));
                (code, status.code())
            }
            End::Signal(n) => (128 + n, None),
            End::Failed => (1, None),
        };
        let mut tail = String::new();
        self.utf8.finish(&mut tail);
        self.broadcast_text(&tail).await;
        self.send_screens(true);
        if self.options.hud && self.output.is_tty() {
            self.output.push(CLEAR_TITLE);
        }
        self.output.drain(EXIT_GRACE).await;
        if let Some(mut raw) = self.raw.take() {
            raw.leave();
        }

        self.server.0.abort();
        let closed = Message::text(self.frames.closed(exit_code));
        self.broadcast(closed).await;
        self.broadcast(server::close(CLOSE_SESSION_ENDED, "session ended"))
            .await;
        let mut open: HashSet<_> = self.clients.drain(..).map(|client| client.id).collect();

        if !matches!(end, End::Exited(_)) {
            self.pty.hangup();
            if timeout(EXIT_GRACE, self.pty.reap(&mut child))
                .await
                .is_err()
            {
                let pid = self.pty.pid();
                let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
                let _ = timeout(EXIT_GRACE, self.pty.reap(&mut child)).await;
            }
        }

        // Let viewers receive `session.closed` before the process goes away.
        let _ = timeout(Duration::from_millis(500), async {
            while !open.is_empty() {
                match events.recv().await {
                    Some(Event::Left { client }) => drop(open.remove(&client)),
                    Some(Event::Joined { tx, .. }) => {
                        let _ = tx.try_send(server::close(CLOSE_SESSION_ENDED, "session ended"));
                    }
                    Some(Event::Request { .. } | Event::Answer { .. } | Event::Question { .. }) => {
                    }
                    None => break,
                }
            }
        })
        .await;
        code
    }

    async fn drain_pty(&mut self) {
        let mut buf = vec![0u8; READ_BYTES];
        let mut total = 0;
        while total < DRAIN_CAP {
            match self.pty.try_read(&mut buf) {
                Ok(Some(n)) if n > 0 => {
                    total += n;
                    self.program_output(&buf[..n]).await;
                }
                _ => break,
            }
        }
    }

    async fn program_output(&mut self, bytes: &[u8]) {
        self.output.push(bytes);
        let scan = self.scanner.scan(bytes);
        self.title_dirty |= scan.title && self.options.hud;
        if scan.bell {
            self.doorbell();
        }
        self.replay.push(bytes);
        self.terminal.feed(bytes);
        self.screen_changed();
        self.waiting.changed(Instant::now());
        if self.clients.iter().all(|c| c.watcher.is_some()) {
            self.utf8.skip(bytes);
        } else {
            let mut text = std::mem::take(&mut self.text);
            text.clear();
            self.utf8.decode(bytes, &mut text);
            self.broadcast_text(&text).await;
            self.text = text;
        }
        self.last_output = Instant::now();
        self.flush_injected();
    }

    async fn broadcast_text(&mut self, text: &str) {
        for chunk in chunks(text, FRAME_BYTES) {
            let message = Message::text(self.frames.output(chunk));
            let raw = self.clients.iter().filter(|c| c.watcher.is_none());
            for id in queue_frame(raw, message).await {
                self.remove_client(id);
            }
        }
    }

    async fn broadcast(&mut self, message: Message) {
        for id in queue_frame(self.clients.iter(), message).await {
            self.remove_client(id);
        }
    }

    fn remove_client(&mut self, id: u64) {
        if let Some(at) = self.clients.iter().position(|c| c.id == id)
            && let Some(watcher) = self.clients.remove(at).watcher
        {
            self.kept.keep(watcher);
        }
        self.sizes.remove(Participant::Client(id));
        self.apply_size();
    }

    fn watchers(&mut self) -> impl Iterator<Item = &mut Watcher> {
        self.clients.iter_mut().filter_map(|c| c.watcher.as_mut())
    }

    fn screen_changed(&mut self) {
        let now = Instant::now().into_std();
        self.watchers().for_each(|w| w.changed(now));
    }

    fn screen_due(&self) -> Option<Instant> {
        let mut watchers = self.clients.iter().filter_map(|c| c.watcher.as_ref());
        watchers.clone().next()?;
        let due = watchers.clone().filter_map(Watcher::due).min();
        // A picture the program began and never finished.
        let stuck = self
            .terminal
            .deadline()
            .filter(|_| watchers.next().is_some());
        due.into_iter().chain(stuck).min().map(Instant::from_std)
    }

    /// Sends the current screen to every device it is time for, or to all of
    /// them at the end of the session.
    fn send_screens(&mut self, all: bool) {
        let now = Instant::now().into_std();
        if self.terminal.deadline().is_some_and(|at| at <= now) {
            self.terminal.expire(now);
            self.screen_changed();
        }
        let echo = !self.pty.hides_input();
        let mut picture: Option<Picture> = None;
        let mut slow = Vec::new();
        for client in &mut self.clients {
            let Some(watcher) = &mut client.watcher else {
                continue;
            };
            if !all && watcher.due().is_none_or(|at| at > now) {
                continue;
            }
            let to = picture.get_or_insert_with(|| {
                self.seq += 1;
                self.terminal.screen(self.seq)
            });
            let frames = watcher.send(&self.terminal, to, echo, self.frames.id(), now);
            // The queue has room for far more than a device may have on its way.
            if frames
                .into_iter()
                .any(|frame| client.tx.try_send(Message::text(frame)).is_err())
            {
                slow.push(client.id);
            }
        }
        for id in slow {
            self.remove_client(id);
        }
    }

    fn watcher(&mut self, client: u64) -> Option<&mut Watcher> {
        let client = self.clients.iter_mut().find(|c| c.id == client)?;
        client.watcher.as_mut()
    }

    /// Reads from the screen what a coding agent does.
    fn look(&mut self) {
        let now = Instant::now();
        let foreground = self.pty.foreground();
        if let Some(process) = self.waiting.identify(foreground, now) {
            let tx = self.hooks_tx.clone();
            tokio::task::spawn_blocking(move || {
                let _ = tx.send(HookResult::Program(process, waiting::program(process)));
            });
        }
        // What is asked at a password prompt is no one else's business.
        let agent = self.waiting.agent().filter(|_| !self.pty.hides_input());
        let activity = agent.and_then(|agent| {
            let screen = self.terminal.screen(self.seq);
            agent::activity(agent, screen.title(), &screen.text())
        });
        let wait = match self.waiting.look(activity, now) {
            Some(Change::Waits(wait)) => Some(wait),
            Some(Change::Over) => None,
            None => return,
        };
        let _ = wrapper_state::set_wait(&self.options.state_dir, self.frames.id(), wait);
    }

    /// Someone typed `bytes`. What a terminal sends by itself is no answer.
    fn typed(&mut self, bytes: &[u8]) {
        let mut keys = Vec::with_capacity(bytes.len());
        strip_terminal_replies(bytes, &mut keys);
        if !keys.is_empty() {
            self.last_typed = Some(Instant::now());
            self.waiting.typed(Instant::now());
            self.stop_waiting();
        }
    }

    /// Someone answers: the program no longer waits.
    fn stop_waiting(&mut self) {
        let stamp = wrapper_state::stamp(&self.options.state_dir);
        if stamp != self.registry {
            let _ = wrapper_state::set_waiting(&self.options.state_dir, self.frames.id(), false);
            self.registry = wrapper_state::stamp(&self.options.state_dir);
        }
    }

    async fn event(&mut self, event: Event) {
        match event {
            Event::Joined { client, tx, screen } => {
                if let Some((_, Some(size))) = screen {
                    self.sizes.set(Participant::Client(client), size);
                    self.apply_size();
                }
                let _ = tx.try_send(Message::text(self.frames.opened(self.pty_size)));
                if let Some((seq, _)) = screen {
                    let watchers = self.clients.iter().filter_map(|c| c.watcher.as_ref());
                    let base = self.kept.find(seq, watchers);
                    let watcher = Some(Watcher::new(base, Instant::now().into_std()));
                    self.clients.push(Client {
                        id: client,
                        tx,
                        watcher,
                    });
                    return;
                }
                let replay = self.replay.snapshot(self.utf8.pending());
                for chunk in chunks(&replay, FRAME_BYTES) {
                    let _ = tx.try_send(Message::text(self.frames.output(chunk)));
                }
                self.clients.push(Client {
                    id: client,
                    tx,
                    watcher: None,
                });
                // A prompt is already in the replay; a full-screen program
                // has to repaint for the new viewer.
                if !self.pty.idle() {
                    self.pty.redraw();
                }
            }
            Event::Request { client, request } => match request {
                Request::Input(data, n) => {
                    self.typed(data.as_bytes());
                    self.send_pty(data.as_bytes(), INPUT_CAP);
                    if let Some(watcher) = self.watcher(client) {
                        watcher.typed(n, Instant::now().into_std());
                    }
                }
                Request::Confirm(seq) => {
                    if let Some(watcher) = self.watcher(client) {
                        watcher.confirm(seq, Instant::now().into_std());
                    }
                }
                Request::History { before, count } => {
                    let frames = sync::history(&self.terminal, self.frames.id(), before, count);
                    let known = self.clients.iter().find(|c| c.id == client);
                    let full = known.is_some_and(|c| {
                        let mut frames = frames.into_iter().map(Message::text);
                        frames.any(|frame| c.tx.try_send(frame).is_err())
                    });
                    if full {
                        self.remove_client(client);
                    }
                }
                Request::Resize(size) => {
                    if self.clients.iter().any(|c| c.id == client) {
                        self.sizes.set(Participant::Client(client), size);
                        self.apply_size();
                    }
                }
                Request::Detach => {
                    if let Some(c) = self.clients.iter().find(|c| c.id == client) {
                        let _ = c.tx.try_send(server::close(CLOSE_NORMAL, "detached"));
                    }
                    self.remove_client(client);
                }
                Request::Ignored => {}
            },
            Event::Left { client } => self.remove_client(client),
            Event::Answer {
                question,
                choice,
                reply,
            } => {
                let _ = reply.send(self.answer(&question, choice).await);
            }
            Event::Question { reply } => {
                let _ = reply.send(self.question());
            }
        }
    }

    /// Types the answer to a question, if that question is on the screen now.
    /// Nothing else can type or draw between the check and the keys: this
    /// task owns the terminal, and only reads the program's output itself.
    async fn answer(&mut self, id: &str, choice: usize) -> Verdict {
        if !self.take_in_output().await || !self.pty_in.is_empty() {
            return Verdict::Stale;
        }
        if self
            .last_typed
            .is_some_and(|at| at.elapsed() < answer::QUIET)
        {
            return Verdict::Stale;
        }
        // What an update that is still open will show is not known yet.
        self.terminal.expire(Instant::now().into_std());
        if self.terminal.deadline().is_some() {
            return Verdict::Drawing;
        }
        // Nobody answers a password prompt, whatever is above it.
        let agent = self.waiting.agent().filter(|_| !self.pty.hides_input());
        let screen = self.terminal.screen(self.seq).text();
        let screen = agent.and_then(|agent| agent::question(agent, &screen));
        let keys = answer::keys(self.waiting.question(), screen.as_ref(), id, choice);
        let Some(keys) = keys.map(str::to_owned) else {
            return Verdict::Stale;
        };
        self.send_pty(keys.as_bytes(), INPUT_CAP);
        self.typed(keys.as_bytes());
        Verdict::Typed
    }

    /// Everything the program has written so far is on the screen, or false.
    async fn take_in_output(&mut self) -> bool {
        let mut buf = vec![0u8; READ_BYTES];
        let mut total = 0;
        while total < ANSWER_CAP {
            match self.pty.try_read(&mut buf) {
                Ok(Some(n)) if n > 0 => {
                    total += n;
                    self.program_output(&buf[..n]).await;
                }
                Ok(None) => return true,
                _ => return false,
            }
        }
        false
    }

    /// What the program asks, for `?question=1` (GATEWAY.md section 4.2).
    fn question(&self) -> serde_json::Value {
        let Some((id, question)) = self.waiting.question() else {
            return serde_json::json!({});
        };
        let choices = question.choices.iter().map(|choice| {
            let mut value =
                serde_json::json!({ "label": choice.label, "role": choice.role.as_str() });
            if choice.keys.is_empty() {
                value["terminal"] = true.into();
            }
            value
        });
        let mut value = serde_json::json!({
            "id": id,
            "text": question.text,
            "complete": question.complete,
            "choices": choices.collect::<Vec<_>>(),
        });
        if let Some(command) = &question.command {
            value["command"] = command.as_str().into();
        }
        value
    }

    fn owner_resized(&mut self) {
        if let Some(size) = self.output.size() {
            self.sizes.set(Participant::Owner, size);
            self.apply_size();
        }
    }

    fn apply_size(&mut self) {
        if let Some(size) = self.sizes.size().filter(|s| *s != self.pty_size) {
            self.pty.resize(size);
            self.pty_size = size;
            self.terminal.resize(size);
            self.screen_changed();
        }
    }

    /// Writes now what the PTY takes; the rest waits for writability.
    fn send_pty(&mut self, mut bytes: &[u8], cap: usize) {
        if self.pty_in.is_empty() {
            match self.pty.try_write(bytes) {
                Ok(n) => bytes = &bytes[n..],
                Err(_) => return,
            }
        }
        if !bytes.is_empty() && self.pty_in.len() + bytes.len() <= cap {
            self.pty_in.extend_from_slice(bytes);
        }
    }

    fn owner_input(&mut self, bytes: &[u8]) {
        let was_armed = self.prefix.armed();
        let mut forward = Vec::with_capacity(bytes.len());
        let mut commands = Vec::new();
        self.prefix.feed(bytes, &mut forward, &mut commands);
        if !forward.is_empty() {
            self.last_owner_input = Some(Instant::now());
            self.typed(&forward);
            self.send_pty(&forward, usize::MAX);
        }
        let armed = self.prefix.armed();
        if armed != was_armed || !commands.is_empty() {
            self.paint_title();
            if armed && !was_armed && self.options.hud {
                self.inject(BEL);
            }
        }
        for command in commands {
            self.command(command);
        }
    }

    fn command(&mut self, command: Command) {
        let dir = self.options.state_dir.clone();
        let id = self.frames.id().to_owned();
        // Unshare wins even if starting the daemon is still in flight.
        if matches!(command, Command::Unshare) && self.sharing {
            self.share_epoch += 1;
            self.sharing = false;
            if !self.share.shared {
                self.announce("sharing canceled".into());
                return;
            }
        }
        match command {
            Command::Share if self.sharing => self.announce("sharing…".into()),
            Command::Share => {
                self.sharing = true;
                let epoch = self.share_epoch;
                let (hooks, tx) = (self.hooks.clone(), self.hooks_tx.clone());
                tokio::spawn(async move {
                    let _ = tx.send(HookResult::Share(epoch, hooks.ensure().await));
                });
            }
            Command::Unshare if !self.share.shared => self.announce("not currently shared".into()),
            Command::Unshare => {
                let message = match set_share(&dir, &id, false, false) {
                    Ok(()) => {
                        self.share = Share {
                            shared: false,
                            guest: false,
                        };
                        "session unshared".to_owned()
                    }
                    Err(e) => format!("could not unshare: {e:#}"),
                };
                self.announce(message);
            }
            Command::Typing if !self.share.shared => {
                self.announce("share first, then allow typing".into())
            }
            Command::Typing => {
                let guest = !self.share.guest;
                let message = match set_share(&dir, &id, true, guest) {
                    Ok(()) => {
                        self.share.guest = guest;
                        self.typing_hint()
                    }
                    Err(e) => format!("could not change guest typing: {e:#}"),
                };
                self.announce(message);
            }
            Command::Status => {
                self.refresh_share();
                let (hooks, tx) = (self.hooks.clone(), self.hooks_tx.clone());
                tokio::spawn(async move {
                    let _ = tx.send(HookResult::Status(hooks.status().await));
                });
            }
            Command::Detach => {
                self.announce("this terminal owns the session — type `exit` to end it".into())
            }
        }
    }

    fn hook_done(&mut self, result: HookResult) {
        match result {
            HookResult::Program(process, agent) => {
                self.waiting.identified(process, agent, Instant::now());
            }
            HookResult::Share(epoch, _) if epoch != self.share_epoch => {}
            HookResult::Share(_, result) => {
                self.sharing = false;
                // Sharing again restarts a stopped gateway without resetting
                // the host's current choice about guest input.
                let writable = if self.share.shared {
                    self.share.guest
                } else {
                    self.options.writable
                };
                let shared = result.and_then(|advice| {
                    set_share(&self.options.state_dir, self.frames.id(), true, writable)?;
                    Ok(advice)
                });
                let message = match shared {
                    Ok(advice) => {
                        self.share = Share {
                            shared: true,
                            guest: writable,
                        };
                        match feedback::one_line(&advice, 200) {
                            advice if advice.trim().is_empty() => self.share_message(),
                            advice => advice,
                        }
                    }
                    Err(e) => format!("could not share: {e:#}"),
                };
                self.announce(message);
            }
            HookResult::Status(result) => {
                let gateway = match result {
                    Ok(line) => line,
                    Err(e) => format!("gateway: {e:#}"),
                };
                let message = format!(
                    "session {} · {} · {gateway}",
                    self.tag,
                    self.share.describe()
                );
                self.announce(message);
            }
        }
    }

    fn refresh_share(&mut self) {
        let Ok(sessions) = wrapper_state::list_sessions(&self.options.state_dir) else {
            return;
        };
        if let Some(record) = sessions.iter().find(|s| s.id == self.frames.id()) {
            self.share = Share {
                shared: record.shared,
                guest: record.shared && record.guest_input,
            };
            self.paint_title();
        }
    }

    fn typing_hint(&self) -> String {
        if self.share.guest {
            format!("view-only devices can type · {} then w to stop", self.label)
        } else {
            format!(
                "view-only devices watch only · {} then w to allow typing",
                self.label
            )
        }
    }

    fn share_message(&self) -> String {
        format!(
            "session shared with paired devices · {}",
            self.typing_hint()
        )
    }

    /// Inline at an idle prompt, otherwise as a desktop notification: never
    /// drawn over a full-screen program.
    fn announce(&mut self, text: String) {
        self.paint_title();
        if !self.output.is_tty() {
            return;
        }
        if self.pty.idle() && self.scanner.at_ground() {
            self.inject(&feedback::inline(&text));
        } else if self.options.hud {
            self.notifier.send(&text);
        }
    }

    fn note(&mut self, text: String, wait: Duration, notify_on_give_up: bool) {
        let now = Instant::now();
        self.notes.push(Note {
            text,
            until: now + wait,
            notify_on_give_up,
        });
        self.note_due.get_or_insert(now + NOTE_POLL);
    }

    fn show_notes(&mut self) {
        let now = Instant::now();
        let ready = self.pty.idle()
            && self.scanner.at_ground()
            && now.duration_since(self.last_output) >= NOTE_QUIET;
        if ready {
            for note in std::mem::take(&mut self.notes) {
                self.inject(&feedback::inline(&note.text));
            }
            self.paint_title();
        } else {
            let (expired, waiting) = std::mem::take(&mut self.notes)
                .into_iter()
                .partition(|n: &Note| n.until <= now);
            self.notes = waiting;
            for note in expired.into_iter().filter(|n| n.notify_on_give_up) {
                self.notifier.send(&note.text);
            }
        }
        self.note_due = (!self.notes.is_empty()).then_some(now + NOTE_POLL);
    }

    fn doorbell(&mut self) {
        if !self.options.notify {
            return;
        }
        let now = Instant::now();
        let recent =
            |at: Option<Instant>, within| at.is_some_and(|at| now.duration_since(at) < within);
        if recent(self.last_owner_input, OWNER_INPUT_GRACE)
            || recent(self.last_doorbell, DOORBELL_DEBOUNCE)
        {
            return;
        }
        self.last_doorbell = Some(now);
        self.notifier
            .send(&format!("Session {} needs you.", self.tag));
    }

    fn paint_title(&mut self) {
        if self.options.hud {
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
            let status = if self.share.shared { "shared" } else { "local" };
            let access = self
                .share
                .shared
                .then_some(if self.share.guest { "rw" } else { "view" });
            let title = Hud {
                role: Role::Host,
                tag: &self.tag,
                status,
                access,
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

fn shell_argv(shell: &OsStr) -> Vec<OsString> {
    let base = Path::new(shell)
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or_default();
    let mut argv = vec![shell.to_owned()];
    if INTERACTIVE_SHELLS.contains(&base) {
        argv.push("-i".into());
    }
    argv
}

fn display(argv: &[OsString]) -> String {
    argv.iter()
        .map(|a| a.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ")
}

/// 12 characters of Crockford base32: survives dictation and phone screens.
pub(crate) fn session_id() -> String {
    rand::random::<[u8; 12]>()
        .iter()
        .map(|b| char::from(wrapper_protocol::CODE_ALPHABET[usize::from(b & 31)]))
        .collect()
}

/// 256-bit secret for `?token=` on the loopback server.
pub(crate) fn local_token() -> String {
    rand::random::<[u8; 32]>()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client(id: u64, tx: mpsc::Sender<Message>) -> Client {
        Client {
            id,
            tx,
            watcher: None,
        }
    }

    #[tokio::test]
    async fn burst_only_evicts_the_viewer_that_stays_full() {
        let (active, mut active_rx) = mpsc::channel(1);
        let (stalled, mut stalled_rx) = mpsc::channel(1);
        let (ready, mut ready_rx) = mpsc::channel(2);
        let clients = [client(1, ready), client(2, stalled), client(3, active)];
        assert!(
            queue_frame(clients.iter(), Message::text("a"))
                .await
                .is_empty()
        );
        let mut next = std::pin::pin!(queue_frame(clients.iter(), Message::text("b")));
        // Simulate one writer running while the host yields. No timers or
        // assumptions about how Tokio orders spawned tasks.
        assert!(futures_util::poll!(&mut next).is_pending());
        assert_eq!(active_rx.try_recv().unwrap(), Message::text("a"));
        assert_eq!(next.await, [2]);
        assert_eq!(active_rx.try_recv().unwrap(), Message::text("b"));
        assert_eq!(stalled_rx.try_recv().unwrap(), Message::text("a"));
        assert_eq!(ready_rx.try_recv().unwrap(), Message::text("a"));
        assert_eq!(ready_rx.try_recv().unwrap(), Message::text("b"));
        assert!(ready_rx.try_recv().is_err());
    }
}
