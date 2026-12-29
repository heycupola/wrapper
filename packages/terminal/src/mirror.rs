//! The device side of a synchronized screen (GATEWAY.md section 5.2) for a
//! viewer that runs in a terminal: applies the screens in memory, then draws
//! them with guesses, notices and the scrollback the terminal still lacks.

use crate::screen::{self, Screen, Terminal};
use crate::size::Size;
use crate::typing::Typing;
use std::time::{Duration, Instant};

/// Lines fetched when a viewer connects.
const FIRST_LINES: u64 = 1000;
/// Lines asked for at once.
const PAGE: u64 = 500;
/// The scrollback is filled once the program has not scrolled for this long.
const CALM: Duration = Duration::from_millis(400);

/// A `screen` frame.
#[derive(Debug, PartialEq)]
pub(crate) struct Frame {
    pub seq: u64,
    pub base: u64,
    pub size: Size,
    pub top: u64,
    pub scrolled: u64,
    pub first: u64,
    pub echo: bool,
    pub input: u64,
    pub data: String,
    pub last: bool,
}

/// A `screen.lines` frame.
#[derive(Debug, PartialEq)]
pub(crate) struct Lines {
    pub from: u64,
    pub count: u64,
    pub data: String,
    pub last: bool,
}

pub(crate) struct Mirror {
    terminal: Terminal,
    /// The last screen the host sent.
    screen: Option<Screen>,
    /// What this terminal shows, or `None` when nobody knows.
    shown: Option<Screen>,
    parts: String,
    /// Asked for a complete screen; what is still on its way is of no use.
    restarting: bool,
    echo: bool,
    typing: Typing,
    /// The host's line numbers.
    top: u64,
    first: u64,
    /// Lines the last screen scrolled that can go straight to the scrollback.
    scrolled: u64,
    /// This terminal's scrollback is complete up to this line.
    filled: Option<u64>,
    asked: bool,
    lines: Vec<String>,
    lines_from: Option<u64>,
    calm_at: Instant,
    notice: Option<String>,
}

impl Mirror {
    pub fn new(now: Instant) -> Mirror {
        Mirror {
            terminal: Terminal::new(Size::DEFAULT),
            screen: None,
            shown: None,
            parts: String::new(),
            restarting: false,
            echo: false,
            typing: Typing::default(),
            top: 0,
            first: 0,
            scrolled: 0,
            filled: None,
            asked: false,
            lines: Vec::new(),
            lines_from: None,
            calm_at: now,
            notice: None,
        }
    }

    /// Returns the number to confirm, 0 to ask for a complete screen.
    pub fn apply(&mut self, frame: Frame, now: Instant) -> Option<u64> {
        let seq = self.screen.as_ref().map_or(0, |s| s.seq);
        if frame.base != 0 && (self.restarting || frame.base != seq) {
            self.parts.clear();
            return (!std::mem::replace(&mut self.restarting, true)).then_some(0);
        }
        self.parts.push_str(&frame.data);
        if !frame.last {
            return None;
        }
        self.restarting = false;
        if self.screen.as_ref().is_none_or(|s| s.size != frame.size) {
            self.terminal = Terminal::new(frame.size);
            self.shown = None;
        }
        self.terminal
            .feed(std::mem::take(&mut self.parts).as_bytes());
        let screen = self.terminal.screen(frame.seq);
        if frame.top != self.top {
            self.calm_at = now + CALM;
        }
        (self.top, self.first, self.echo) = (frame.top, frame.first, frame.echo);
        let filled = self
            .filled
            .unwrap_or(frame.top.saturating_sub(FIRST_LINES))
            .max(frame.first)
            .min(frame.top);
        self.filled = Some(filled);
        self.scrolled = if filled + frame.scrolled == frame.top {
            frame.scrolled
        } else {
            0
        };
        if frame.base == 0 || !frame.echo {
            self.typing.forget();
        }
        self.typing.judge(&screen, frame.input, now);
        self.screen = Some(screen);
        Some(frame.seq)
    }

    /// Records one `input` and returns its number.
    pub fn typed(&mut self, text: &str, now: Instant) -> u64 {
        let screen = self.screen.as_ref().filter(|_| self.echo);
        self.typing.typed(text, screen, now)
    }

    pub fn forget_guesses(&mut self) {
        self.typing.forget();
    }

    /// A new connection counts `input` from 1 and knows no requests.
    pub fn reconnected(&mut self) {
        self.typing.restart();
        self.parts.clear();
        self.restarting = false;
        self.asked = false;
        self.lines.clear();
        self.lines_from = None;
    }

    /// A line over the first row until it is taken away again.
    pub fn notice(&mut self, text: Option<String>) {
        self.notice = text;
    }

    /// Something else wrote to this terminal, or its size changed.
    pub fn repaint(&mut self) {
        self.shown = None;
    }

    /// Output that makes this terminal, of size `local`, show the screen.
    pub fn paint(&mut self, local: Option<Size>) -> String {
        let Some(screen) = &self.screen else {
            return String::new();
        };
        let size = screen.size;
        if local.is_some_and(|l| l.cols < size.cols || l.rows < size.rows) {
            // The host is about to send one that fits.
            self.scrolled = 0;
            return String::new();
        }
        let mut to = screen.clone();
        for (col, row, c) in self.typing.shown() {
            to.overlay(col, row, c);
        }
        if let Some(text) = &self.notice {
            to.banner(text);
        }
        if let Some(shown) = &mut self.shown {
            shown.top = to.top.saturating_sub(self.scrolled);
        }
        self.scrolled = 0;
        let update = self.terminal.update(self.shown.as_ref(), &to);
        if let Some(filled) = &mut self.filled {
            *filled += update.scrolled;
        }
        self.shown = Some(to);
        if update.data.is_empty() {
            return update.data;
        }
        format!("\x1b[?2026h{}\x1b[?2026l", update.data)
    }

    fn missing(&self) -> Option<u64> {
        let alternate = self.screen.as_ref()?.alternate();
        let filled = self.filled.filter(|&n| n < self.top)?;
        (!alternate && !self.asked).then_some(filled)
    }

    /// When to call `ask`.
    pub fn deadline(&self) -> Option<Instant> {
        self.missing().map(|_| self.calm_at)
    }

    /// `before` and `count` of the next `screen.history`.
    pub fn ask(&mut self, now: Instant) -> Option<(u64, u64)> {
        let filled = self.missing().filter(|_| self.calm_at <= now)?;
        self.asked = true;
        let count = PAGE.min(self.top - filled);
        Some((filled + count, count))
    }

    /// Puts lines the terminal lacks into its scrollback.
    pub fn fill(&mut self, lines: Lines, local: Option<Size>) -> String {
        if !self.asked {
            return String::new();
        }
        let from = *self.lines_from.get_or_insert(lines.from);
        if lines.count > 0 {
            self.lines
                .extend(lines.data.split("\r\n").map(str::to_owned));
        }
        if !lines.last {
            return String::new();
        }
        let page = std::mem::take(&mut self.lines);
        self.lines_from = None;
        self.asked = false;
        let Some(shown) = self.shown.as_mut().filter(|s| !s.alternate()) else {
            return String::new();
        };
        let Some(filled) = self.filled else {
            return String::new();
        };
        if page.is_empty() {
            self.filled = Some(self.top);
            return String::new();
        }
        // The host may have dropped the oldest ones in the meantime.
        let skip = usize::try_from(filled.saturating_sub(from)).unwrap_or(usize::MAX);
        let new: Vec<&str> = page.iter().skip(skip).map(String::as_str).collect();
        self.filled = Some(filled.max(from + page.len() as u64).min(self.top));
        let insert = screen::insert(&new, shown.size);
        shown.wipe();
        let paint = self.paint(local);
        format!("\x1b[?2026h{insert}{paint}")
    }

    /// Output that hands the terminal back to the shell below the session.
    pub fn leave(&self) -> String {
        self.shown.as_ref().map(Screen::leave).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{Update, parse_update};
    use crate::sync::{self, Watcher};

    const SIZE: Size = Size { cols: 40, rows: 8 };

    /// A host with one program, and a viewer in a terminal of its own.
    struct Pair {
        program: Terminal,
        watcher: Watcher,
        seq: u64,
        mirror: Mirror,
        local: Terminal,
        now: Instant,
    }

    impl Pair {
        fn new() -> Pair {
            let now = Instant::now();
            Pair {
                program: Terminal::new(SIZE),
                watcher: Watcher::new(None, now),
                seq: 0,
                mirror: Mirror::new(now),
                local: Terminal::new(SIZE),
                now,
            }
        }

        /// Sends the current screen; returns the drawn bytes.
        fn sync(&mut self) -> String {
            self.now += Duration::from_millis(300);
            self.seq += 1;
            self.watcher.changed(self.now);
            let to = self.program.screen(self.seq);
            let mut out = String::new();
            for frame in self.watcher.send(&self.program, &to, true, "S", self.now) {
                out += &self.receive(&frame);
            }
            out
        }

        fn receive(&mut self, frame: &str) -> String {
            let out = match parse_update(serde_json::from_str(frame).unwrap()) {
                Update::Screen(frame) => {
                    if let Some(seq) = self.mirror.apply(frame, self.now) {
                        self.watcher.confirm(seq, self.now);
                    }
                    self.mirror.paint(Some(SIZE))
                }
                Update::Lines(lines) => self.mirror.fill(lines, Some(SIZE)),
                other => panic!("{other:?}"),
            };
            self.local.feed(out.as_bytes());
            out
        }

        fn fill(&mut self) {
            self.now += CALM;
            while let Some((before, count)) = self.mirror.ask(self.now) {
                for frame in sync::history(&self.program, "S", before, count) {
                    self.receive(&frame);
                }
            }
        }

        fn assert_same(&mut self) {
            let (a, b) = (self.program.screen(0), self.local.screen(0));
            assert_eq!(a.text(), b.text());
            assert_eq!(a.cursor(), b.cursor());
        }

        fn scrollback(&self) -> Vec<&str> {
            self.local.history(u64::MAX, u64::MAX).1.collect()
        }
    }

    fn numbers(from: usize, to: usize) -> String {
        (from..to).map(|n| format!("line {n}\r\n")).collect()
    }

    #[test]
    fn scrollback_has_every_line_once_and_in_order() {
        let mut pair = Pair::new();
        pair.program.feed(numbers(0, 20).as_bytes());
        pair.sync();
        assert_eq!(pair.scrollback().len(), 0);
        pair.fill();
        pair.assert_same();
        assert_eq!(pair.scrollback().len(), 13);
        // Slowly, then more than fits along, then slowly again.
        for to in [22, 25, 900, 903, 910] {
            let from = pair.program.screen(0).top as usize + 7;
            pair.program.feed(numbers(from, to).as_bytes());
            pair.sync();
            pair.assert_same();
        }
        pair.fill();
        pair.assert_same();
        let lines = pair.scrollback();
        let expected: Vec<String> = (0..903).map(|n| format!("line {n}")).collect();
        assert_eq!(lines, expected);
    }

    #[test]
    fn nothing_is_filled_in_under_a_full_screen_program() {
        let mut pair = Pair::new();
        pair.program.feed(numbers(0, 600).as_bytes());
        pair.program.feed(b"\x1b[?1049hmenu");
        pair.sync();
        pair.fill();
        assert_eq!(pair.scrollback().len(), 0);
        pair.program.feed(b"\x1b[?1049l");
        pair.sync();
        pair.fill();
        assert_eq!(pair.scrollback().len(), 593);
        pair.assert_same();
    }

    #[test]
    fn a_missed_screen_asks_once_for_a_complete_one() {
        let mut pair = Pair::new();
        pair.program.feed(b"one");
        pair.sync();
        let frame = |seq, base, last| Frame {
            seq,
            base,
            size: SIZE,
            top: 0,
            scrolled: 0,
            first: 0,
            echo: true,
            input: 0,
            data: "x".into(),
            last,
        };
        assert_eq!(pair.mirror.apply(frame(9, 8, true), pair.now), Some(0));
        assert_eq!(pair.mirror.apply(frame(10, 9, true), pair.now), None);
        assert_eq!(pair.mirror.paint(Some(SIZE)), "");
        assert_eq!(pair.mirror.apply(frame(11, 0, false), pair.now), None);
        assert_eq!(pair.mirror.apply(frame(11, 0, true), pair.now), Some(11));
        assert_eq!(pair.mirror.apply(frame(12, 11, true), pair.now), Some(12));
    }

    #[test]
    fn notices_and_guesses_leave_no_trace() {
        let mut pair = Pair::new();
        pair.program.feed(b"top\r\n$ ");
        pair.sync();
        pair.mirror.notice(Some("gone".into()));
        let out = pair.mirror.paint(Some(SIZE));
        pair.local.feed(out.as_bytes());
        assert_eq!(pair.local.screen(0).text()[0].trim(), "gone");
        assert_eq!(pair.local.screen(0).cursor(), (2, 1));
        pair.mirror.notice(None);
        // The first character earns trust, the second one is shown early.
        assert_eq!(pair.mirror.typed("l", pair.now), 1);
        pair.program.feed(b"l");
        pair.sync();
        pair.mirror.typed("s", pair.now);
        let out = pair.mirror.paint(Some(SIZE));
        pair.local.feed(out.as_bytes());
        assert_eq!(pair.local.screen(0).text()[..2], ["top", "$ ls"]);
        pair.mirror.forget_guesses();
        let out = pair.mirror.paint(Some(SIZE));
        pair.local.feed(out.as_bytes());
        pair.assert_same();
    }

    #[test]
    fn leaving_gives_the_terminal_back() {
        let mut pair = Pair::new();
        pair.program
            .feed(b"a\r\nb\x1b[?25l\x1b[?2004h\x1b[?1h\x1b[1;1H");
        pair.sync();
        pair.local.feed(pair.mirror.leave().as_bytes());
        pair.local.feed(b"$");
        let screen = pair.local.screen(0);
        assert_eq!(screen.text()[..3], ["a", "b", "$"]);
        assert!(screen.cursor_visible());
        let mut plain = Terminal::new(SIZE);
        plain.feed(b"a\r\nb\r\n$");
        assert_eq!(plain.screen(0).modes, screen.modes);
    }
}
