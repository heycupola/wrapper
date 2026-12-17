//! The terminal Wrapper itself runs in: raw mode, keyboard, screen, size.
//!
//! A tty is reopened by path so `O_NONBLOCK` lands on a private open file
//! description: the parent shell shares fd 0 and 1 and must never find them
//! non-blocking, even after a crash. Pipes and files are read on a thread and
//! written with ordinary blocking writes, which is natural backpressure.

use crate::size::Size;
use rustix::fs::{Mode, OFlags, open};
use rustix::io::{Errno, dup};
use rustix::process::{Signal as Sig, getpid, kill_process};
use rustix::termios::{OptionalActions, Termios, isatty, tcgetattr, tcgetwinsize, tcsetattr};
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::task::Poll;
use std::time::Duration;
use tokio::io::Interest;
use tokio::io::unix::AsyncFd;
use tokio::signal::unix::{Signal, SignalKind, signal};
use tokio::sync::mpsc;

pub(crate) const READ_BYTES: usize = 64 * 1024;

pub(crate) struct Console {
    pub input: Keyboard,
    pub output: Screen,
    pub raw: Option<RawMode>,
}

impl Console {
    pub fn stdio() -> io::Result<Console> {
        // SAFETY: fds 0 and 1 stay open for the life of the process.
        let (stdin, stdout) = unsafe { (BorrowedFd::borrow_raw(0), BorrowedFd::borrow_raw(1)) };
        Console::new(stdin, stdout)
    }

    pub fn new(input: BorrowedFd<'_>, output: BorrowedFd<'_>) -> io::Result<Console> {
        let raw = isatty(input).then(|| RawMode::new(input)).transpose()?;
        Ok(Console {
            input: Keyboard::new(input)?,
            output: Screen::new(output, input)?,
            raw,
        })
    }
}

/// Restores the saved settings on drop, including on panic or cancellation.
pub(crate) struct RawMode {
    fd: OwnedFd,
    saved: Termios,
    active: bool,
}

impl RawMode {
    fn new(fd: BorrowedFd<'_>) -> io::Result<Self> {
        Ok(Self {
            saved: tcgetattr(fd)?,
            fd: dup(fd)?,
            active: false,
        })
    }

    /// The cooked settings, to start the inner PTY like this terminal.
    pub fn saved(&self) -> &Termios {
        &self.saved
    }

    pub fn enter(&mut self) -> io::Result<()> {
        let mut raw = self.saved.clone();
        raw.make_raw();
        tcsetattr(&self.fd, OptionalActions::Now, &raw)?;
        self.active = true;
        Ok(())
    }

    pub fn leave(&mut self) {
        if std::mem::take(&mut self.active) {
            let _ = tcsetattr(&self.fd, OptionalActions::Now, &self.saved);
        }
    }

    /// Job control for Wrapper itself (`kill -TSTP`): cooked mode while
    /// stopped, raw again once continued.
    pub fn suspend(&mut self) {
        let was = self.active;
        self.leave();
        let _ = kill_process(getpid(), Sig::STOP);
        if was {
            let _ = self.enter();
        }
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        self.leave();
    }
}

pub(crate) enum Keyboard {
    Tty(AsyncFd<OwnedFd>),
    /// Pipes and files, or a tty that could not be reopened.
    Thread {
        rx: mpsc::Receiver<Vec<u8>>,
        rest: Vec<u8>,
    },
}

impl Keyboard {
    fn new(fd: BorrowedFd<'_>) -> io::Result<Keyboard> {
        if let Some(tty) = reopen(fd, OFlags::RDONLY)
            && let Ok(fd) = reactor(tty, Interest::READABLE)
        {
            return Ok(Keyboard::Tty(fd));
        }
        let fd = dup(fd)?;
        let (tx, rx) = mpsc::channel(4);
        std::thread::Builder::new()
            .name("wrapper-stdin".into())
            .spawn(move || {
                let mut buf = vec![0u8; READ_BYTES];
                loop {
                    match rustix::io::read(&fd, &mut buf[..]) {
                        Ok(0) => break,
                        Ok(n) if tx.blocking_send(buf[..n].to_vec()).is_ok() => {}
                        Err(Errno::INTR) => {}
                        _ => break,
                    }
                }
            })?;
        Ok(Keyboard::Thread {
            rx,
            rest: Vec::new(),
        })
    }

    /// `Ok(0)` at end of input.
    pub async fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Keyboard::Tty(fd) => loop {
                let mut guard = fd.readable().await?;
                let result = guard.try_io(|fd| match rustix::io::read(fd.get_ref(), &mut *buf) {
                    Err(Errno::AGAIN) => Err(io::ErrorKind::WouldBlock.into()),
                    Err(Errno::IO) => Ok(0),
                    other => Ok(other?),
                });
                if let Ok(result) = result {
                    return result;
                }
            },
            Keyboard::Thread { rx, rest } => {
                if rest.is_empty() {
                    match rx.recv().await {
                        Some(chunk) => *rest = chunk,
                        None => return Ok(0),
                    }
                }
                let n = rest.len().min(buf.len());
                buf[..n].copy_from_slice(&rest[..n]);
                rest.drain(..n);
                Ok(n)
            }
        }
    }

    pub fn is_tty(&self) -> bool {
        matches!(self, Keyboard::Tty(_))
    }
}

enum Sink {
    Tty(AsyncFd<OwnedFd>),
    Blocking(OwnedFd),
    Closed,
}

/// Output to this terminal. Bytes that do not fit wait in `pending`; callers
/// stop reading the PTY while it is large, so memory stays bounded.
pub(crate) struct Screen {
    sink: Sink,
    pending: Vec<u8>,
    tty: bool,
    /// Where the window size comes from: the output tty, else the input tty.
    size_fd: Option<OwnedFd>,
}

impl Screen {
    fn new(fd: BorrowedFd<'_>, input: BorrowedFd<'_>) -> io::Result<Screen> {
        let tty = isatty(fd);
        let sink = match reopen(fd, OFlags::WRONLY)
            .and_then(|tty| reactor(tty, Interest::WRITABLE).ok())
        {
            Some(fd) => Sink::Tty(fd),
            None => Sink::Blocking(dup(fd)?),
        };
        let size_fd = [fd, input]
            .into_iter()
            .find(|fd| isatty(fd))
            .map(dup)
            .transpose()?;
        Ok(Screen {
            sink,
            pending: Vec::new(),
            tty,
            size_fd,
        })
    }

    /// Hints, titles and bells are only for a person looking at a terminal;
    /// redirected output must stay exactly what the program wrote.
    pub fn is_tty(&self) -> bool {
        self.tty && !matches!(self.sink, Sink::Closed)
    }

    pub fn size(&self) -> Option<Size> {
        let ws = tcgetwinsize(self.size_fd.as_ref()?).ok()?;
        Some(Size::from_winsize(&ws))
    }

    pub fn backlog(&self) -> usize {
        self.pending.len()
    }

    pub fn push(&mut self, mut bytes: &[u8]) {
        match &self.sink {
            Sink::Closed => {}
            Sink::Blocking(fd) => {
                if write_blocking(fd, bytes).is_err() {
                    self.sink = Sink::Closed;
                }
            }
            Sink::Tty(fd) => {
                if self.pending.is_empty() {
                    match try_write(fd.get_ref(), bytes) {
                        Ok(n) => bytes = &bytes[n..],
                        Err(_) => return self.close(),
                    }
                }
                self.pending.extend_from_slice(bytes);
            }
        }
    }

    /// Waits until the terminal accepts more, then writes what it can.
    pub async fn write_pending(&mut self) {
        let Sink::Tty(fd) = &self.sink else {
            return self.pending.clear();
        };
        let result = loop {
            let Ok(mut guard) = fd.writable().await else {
                break Err(());
            };
            match guard.try_io(|fd| match try_write(fd.get_ref(), &self.pending) {
                Ok(0) => Err(io::ErrorKind::WouldBlock.into()),
                other => other,
            }) {
                Ok(Ok(n)) => break Ok(n),
                Ok(Err(_)) => break Err(()),
                Err(_would_block) => continue,
            }
        };
        match result {
            Ok(n) => drop(self.pending.drain(..n)),
            Err(()) => self.close(),
        }
    }

    /// Best effort at exit; a stuck terminal must not keep Wrapper alive.
    pub async fn drain(&mut self, limit: Duration) {
        let _ = tokio::time::timeout(limit, async {
            while self.backlog() > 0 {
                self.write_pending().await;
            }
        })
        .await;
    }

    fn close(&mut self) {
        self.sink = Sink::Closed;
        self.pending = Vec::new();
    }
}

/// Registers a non-blocking fd with the runtime's reactor.
pub(crate) fn reactor(fd: OwnedFd, interest: Interest) -> io::Result<AsyncFd<OwnedFd>> {
    // SAFETY: the `AsyncFd` owns `fd`, which is open and never replaced or
    // closed while registered.
    Ok(unsafe { AsyncFd::register_with_interest(fd, interest)? })
}

fn reopen(fd: BorrowedFd<'_>, access: OFlags) -> Option<OwnedFd> {
    if !isatty(fd) {
        return None;
    }
    let path = rustix::termios::ttyname(fd, Vec::new()).ok()?;
    open(
        path.as_c_str(),
        access | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .ok()
}

fn try_write(fd: impl AsFd, bytes: &[u8]) -> io::Result<usize> {
    loop {
        match rustix::io::write(&fd, bytes) {
            Err(Errno::AGAIN) => return Ok(0),
            Err(Errno::INTR) => continue,
            other => return Ok(other?),
        }
    }
}

fn write_blocking(fd: impl AsFd, mut bytes: &[u8]) -> io::Result<()> {
    while !bytes.is_empty() {
        match rustix::io::write(&fd, bytes) {
            Ok(n) => bytes = &bytes[n..],
            Err(Errno::INTR) => {}
            // Someone else made this description non-blocking.
            Err(Errno::AGAIN) => std::thread::sleep(Duration::from_millis(1)),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    Resize,
    /// Terminate with this signal number.
    Quit(i32),
    Stop,
    Continue,
}

/// Window changes always; termination and job control only for the real
/// process, never inside tests that share one.
pub(crate) struct Signals {
    winch: Signal,
    process: Option<[(Signal, Event); 5]>,
}

impl Signals {
    pub fn new(process: bool) -> io::Result<Self> {
        let raw = |n: i32| signal(SignalKind::from_raw(n));
        Ok(Self {
            winch: signal(SignalKind::window_change())?,
            process: if process {
                Some([
                    (
                        signal(SignalKind::interrupt())?,
                        Event::Quit(Sig::INT.as_raw()),
                    ),
                    (
                        signal(SignalKind::terminate())?,
                        Event::Quit(Sig::TERM.as_raw()),
                    ),
                    (
                        signal(SignalKind::hangup())?,
                        Event::Quit(Sig::HUP.as_raw()),
                    ),
                    (raw(Sig::TSTP.as_raw())?, Event::Stop),
                    (raw(Sig::CONT.as_raw())?, Event::Continue),
                ])
            } else {
                None
            },
        })
    }

    pub async fn recv(&mut self) -> Event {
        std::future::poll_fn(|cx| {
            if self.winch.poll_recv(cx).is_ready() {
                return Poll::Ready(Event::Resize);
            }
            for (signal, event) in self.process.iter_mut().flatten() {
                if signal.poll_recv(cx).is_ready() {
                    return Poll::Ready(*event);
                }
            }
            Poll::Pending
        })
        .await
    }
}
