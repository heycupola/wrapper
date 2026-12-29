//! Decides when a device gets which screen (GATEWAY.md section 5.2): one that
//! keeps up sees every change, one that does not skips to the current one.

use crate::screen::{Screen, Terminal};
use serde_json::Value;
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use wrapper_protocol::{MAX_MESSAGE, MAX_TERMINAL_DATA};

/// Programs draw one picture with several writes. Waits for the rest.
const SETTLE: Duration = Duration::from_millis(8);
const FASTEST: Duration = Duration::from_millis(20);
const SLOWEST: Duration = Duration::from_millis(250);
/// Unconfirmed screens on their way, by number and by bytes.
const IN_FLIGHT: usize = 4;
const BYTES_IN_FLIGHT: usize = 64 * 1024;
/// How long a program has to answer a key before `input` counts it.
const ANSWER: Duration = Duration::from_millis(50);
/// Screens kept for devices that lost their connection.
const KEPT: usize = 16;

struct Sent {
    screen: Screen,
    at: Instant,
    bytes: usize,
}

/// One device that shows a synchronized screen.
pub struct Watcher {
    /// What the device will show once everything on its way has arrived.
    base: Option<Screen>,
    confirmed: Option<Screen>,
    sent: VecDeque<Sent>,
    round_trip: Option<Duration>,
    last: Option<Instant>,
    /// Since when there is something new to show.
    dirty: Option<Instant>,
    inputs: VecDeque<(u64, Instant)>,
    /// `echo` and `input` as the device knows them.
    echo: Option<bool>,
    input: u64,
}

impl Watcher {
    pub fn new(base: Option<Screen>, now: Instant) -> Watcher {
        Watcher {
            confirmed: base.clone(),
            base,
            sent: VecDeque::new(),
            round_trip: None,
            last: None,
            dirty: now.checked_sub(SETTLE).or(Some(now)),
            inputs: VecDeque::new(),
            echo: None,
            input: 0,
        }
    }

    pub fn changed(&mut self, now: Instant) {
        self.dirty.get_or_insert(now);
    }

    pub fn typed(&mut self, n: Option<u64>, now: Instant) {
        if let Some(n) = n {
            self.inputs.push_back((n, now + ANSWER));
        }
    }

    /// `false` when the device asks to start over.
    pub fn confirm(&mut self, seq: u64, now: Instant) -> bool {
        if seq == 0 {
            self.base = None;
            self.confirmed = None;
            self.sent.clear();
            self.dirty = now.checked_sub(SETTLE).or(Some(now));
            return false;
        }
        while self.sent.front().is_some_and(|s| s.screen.seq <= seq) {
            let sent = self.sent.pop_front().expect("front");
            if sent.screen.seq == seq {
                let sample = now.saturating_duration_since(sent.at);
                self.round_trip = Some(self.round_trip.map_or(sample, |t| (t * 7 + sample) / 8));
            }
            self.confirmed = Some(sent.screen);
        }
        true
    }

    fn interval(&self) -> Duration {
        self.round_trip
            .map_or(FASTEST, |t| (t / 2).clamp(FASTEST, SLOWEST))
    }

    /// When the next screen may go out. `None` waits for the program, a key
    /// or a confirmation.
    pub fn due(&self) -> Option<Instant> {
        let bytes: usize = self.sent.iter().map(|s| s.bytes).sum();
        if self.sent.len() >= IN_FLIGHT || bytes >= BYTES_IN_FLIGHT {
            return None;
        }
        let answered = self.inputs.front().map(|(_, at)| *at);
        let next = match (self.dirty.map(|at| at + SETTLE), answered) {
            (Some(a), Some(b)) => a.min(b),
            (a, b) => a.or(b)?,
        };
        Some(self.last.map_or(next, |at| next.max(at + self.interval())))
    }

    /// The `screen` frames that bring the device to `to`, or none when it
    /// shows that already.
    pub fn send(
        &mut self,
        terminal: &Terminal,
        to: &Screen,
        echo: bool,
        session: &str,
        now: Instant,
    ) -> Vec<String> {
        self.dirty = None;
        let mut input = self.input;
        while let Some(&(n, _)) = self.inputs.front().filter(|(_, at)| *at <= now) {
            self.inputs.pop_front();
            input = input.max(n);
        }
        if self.echo == Some(echo)
            && input == self.input
            && self.base.as_ref().is_some_and(|b| b.same(to))
        {
            return Vec::new();
        }
        let update = terminal.update(self.base.as_ref(), to);
        let base = match &self.base {
            Some(base) if !update.complete => base.seq,
            _ => 0,
        };
        let head = format!(
            r#"{{"type":"screen","sessionId":{},"seq":{},"base":{base},"size":{},"top":{},"scrolled":{},"first":{},"echo":{echo},"input":{input}"#,
            Value::from(session),
            to.seq,
            to.size.to_json(),
            to.top,
            update.scrolled,
            terminal.first(),
        );
        let parts = split(&update.data);
        let last = parts.len() - 1;
        let frames: Vec<String> = parts
            .iter()
            .enumerate()
            .map(|(n, data)| {
                let data = Value::from(*data);
                format!(
                    r#"{head},"data":{data},"last":{},"protocolVersion":1}}"#,
                    n == last
                )
            })
            .collect();
        (self.echo, self.input) = (Some(echo), input);
        self.base = Some(to.clone());
        self.last = Some(now);
        self.sent.push_back(Sent {
            screen: to.clone(),
            at: now,
            bytes: frames.iter().map(String::len).sum(),
        });
        frames
    }

    fn find(&self, seq: u64) -> Option<&Screen> {
        let sent = self.sent.iter().map(|s| &s.screen);
        sent.chain(&self.confirmed).find(|s| s.seq == seq)
    }
}

/// Screens a device may still show although its connection is gone.
#[derive(Default)]
pub struct Kept(VecDeque<Screen>);

impl Kept {
    pub fn keep(&mut self, watcher: Watcher) {
        let sent = watcher.sent.into_iter().map(|s| s.screen);
        self.0.extend(watcher.confirmed.into_iter().chain(sent));
        while self.0.len() > KEPT {
            self.0.pop_front();
        }
    }

    /// The old connection may not have noticed yet that it is gone, so the
    /// screen can also be with a device that still counts as connected.
    pub fn find<'a>(
        &self,
        seq: u64,
        mut watchers: impl Iterator<Item = &'a Watcher>,
    ) -> Option<Screen> {
        let kept = self.0.iter().find(|s| s.seq == seq);
        kept.or_else(|| watchers.find_map(|w| w.find(seq))).cloned()
    }
}

/// The reply to `screen.history`, whole lines in every frame.
pub fn history(terminal: &Terminal, session: &str, before: u64, count: u64) -> Vec<String> {
    let (mut from, lines) = terminal.history(before, count);
    let mut parts = vec![(from, 0u64, String::new())];
    let mut size = 0;
    for line in lines {
        // A line too long for one frame keeps its number and loses its text.
        let line = if encoded(line) > PART { "" } else { line };
        let (_, count, data) = parts.last_mut().expect("one part");
        if size + encoded(line) + 8 > PART {
            parts.push((from, 1, line.to_owned()));
            size = encoded(line);
        } else {
            if *count > 0 {
                data.push_str("\r\n");
            }
            data.push_str(line);
            *count += 1;
            size += encoded(line) + 8;
        }
        from += 1;
    }
    let last = parts.len() - 1;
    parts
        .into_iter()
        .enumerate()
        .map(|(n, (from, count, data))| {
            serde_json::json!({
                "type": "screen.lines", "sessionId": session, "from": from, "count": count,
                "data": data, "last": n == last, "protocolVersion": 1,
            })
            .to_string()
        })
        .collect()
}

/// JSON bytes of `data` in one frame. Far below both limits of the protocol.
const PART: usize = 60 * 1024;
const _: () = assert!(PART <= MAX_TERMINAL_DATA && PART + 1024 <= MAX_MESSAGE);

fn cost(c: char) -> usize {
    match c {
        '"' | '\\' | '\n' | '\r' | '\t' | '\x08' | '\x0c' => 2,
        c if c < ' ' => 6,
        c => c.len_utf8(),
    }
}

fn encoded(text: &str) -> usize {
    text.chars().map(cost).sum()
}

fn split(data: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut start, mut size) = (0, 0);
    for (at, c) in data.char_indices() {
        if size + cost(c) > PART {
            parts.push(&data[start..at]);
            (start, size) = (at, 0);
        }
        size += cost(c);
    }
    parts.push(&data[start..]);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Size;
    use wrapper_protocol::valid_frame;

    const SIZE: Size = Size { cols: 80, rows: 24 };
    const MS: Duration = Duration::from_millis(1);

    fn parse(frames: &[String]) -> Vec<Value> {
        let frames: Vec<Value> = frames
            .iter()
            .map(|f| serde_json::from_str(f).unwrap())
            .collect();
        assert!(frames.iter().all(valid_frame));
        frames
    }

    #[test]
    fn a_slow_device_skips_to_the_current_screen() {
        let start = Instant::now();
        let mut terminal = Terminal::new(SIZE);
        let mut watcher = Watcher::new(None, start);
        let mut at = start;
        for seq in 1..=4 {
            terminal.feed(format!("frame {seq}\r").as_bytes());
            watcher.changed(at);
            at = watcher.due().unwrap();
            let to = terminal.screen(seq);
            let frame = &parse(&watcher.send(&terminal, &to, true, "S", at))[0];
            assert_eq!(frame["base"], seq - 1);
        }
        // Nothing more goes out, however much is drawn.
        terminal.feed(b"frame 500\r");
        watcher.changed(at);
        assert_eq!(watcher.due(), None);
        assert!(watcher.confirm(2, at + 600 * MS));
        let due = watcher.due().unwrap();
        // Half of the round trip after the last one.
        assert!(
            due > at + 200 * MS && due <= at + 250 * MS,
            "{:?}",
            due - at
        );
        let frame = &parse(&watcher.send(
            &terminal,
            &terminal_screen(&mut Terminal::new(SIZE), 9),
            true,
            "S",
            due,
        ))[0];
        assert_eq!(frame["base"], 4);
    }

    fn terminal_screen(terminal: &mut Terminal, seq: u64) -> Screen {
        terminal.screen(seq)
    }

    #[test]
    fn a_dropped_device_continues_from_what_it_shows() {
        let now = Instant::now();
        let mut terminal = Terminal::new(SIZE);
        let mut watcher = Watcher::new(None, now);
        for seq in 1..=3 {
            terminal.feed(b"x");
            let to = terminal.screen(seq);
            watcher.send(&terminal, &to, true, "S", now);
        }
        watcher.confirm(1, now);
        let mut kept = Kept::default();
        // Still counted as connected, then gone.
        assert_eq!(kept.find(2, [&watcher].into_iter()).unwrap().seq, 2);
        kept.keep(watcher);
        for seq in 1..=3 {
            assert_eq!(kept.find(seq, std::iter::empty()).unwrap().seq, seq);
        }
        assert!(kept.find(4, std::iter::empty()).is_none());
        terminal.feed(b"y");
        let mut back = Watcher::new(kept.find(2, std::iter::empty()), now);
        assert!(back.due().unwrap() <= now);
        let to = terminal.screen(4);
        let frames = parse(&back.send(&terminal, &to, true, "S", now));
        assert_eq!((frames.len(), &frames[0]["base"]), (1, &Value::from(2)));
    }

    #[test]
    fn keys_are_answered_even_when_nothing_changed() {
        let now = Instant::now();
        let mut terminal = Terminal::new(SIZE);
        let mut watcher = Watcher::new(None, now);
        let to = terminal.screen(1);
        watcher.send(&terminal, &to, true, "S", now);
        watcher.confirm(1, now);
        assert_eq!(watcher.due(), None);
        watcher.typed(Some(1), now);
        assert_eq!(watcher.due(), Some(now + ANSWER));
        assert!(
            watcher
                .send(&terminal, &to, true, "S", now + 10 * MS)
                .is_empty()
        );
        let to = terminal.screen(2);
        let frames = parse(&watcher.send(&terminal, &to, true, "S", now + ANSWER));
        assert_eq!(frames[0]["input"], 1);
        assert_eq!(frames[0]["data"], "");
        // A password prompt reaches the device as well.
        let to = terminal.screen(3);
        let frames = parse(&watcher.send(&terminal, &to, false, "S", now + ANSWER));
        assert_eq!(frames[0]["echo"], false);
    }

    #[test]
    fn large_screens_and_long_histories_are_split() {
        let now = Instant::now();
        let size = Size {
            cols: 300,
            rows: 100,
        };
        let mut terminal = Terminal::new(size);
        for n in 0..60_000u32 {
            let color = n % 256;
            terminal.feed(format!("\x1b[38;2;{color};{color};{color}mx").as_bytes());
        }
        let to = terminal.screen(1);
        let frames = parse(&Watcher::new(None, now).send(&terminal, &to, true, "S", now));
        assert!(frames.len() > 1);
        assert!(frames.iter().all(|f| f.to_string().len() < MAX_MESSAGE));
        let (last, first) = frames.split_last().unwrap();
        assert!(first.iter().all(|f| f["last"] == false) && last["last"] == true);
        let data: String = frames.iter().map(|f| f["data"].as_str().unwrap()).collect();
        let mut device = Terminal::new(size);
        device.feed(data.as_bytes());
        assert_eq!(device.screen(0).text(), to.text());

        let lines = parse(&history(&terminal, "S", to.top, 1000));
        assert!(lines.len() > 1);
        let mut next = to.top - 100;
        for frame in &lines {
            let count = frame["count"].as_u64().unwrap();
            assert_eq!(frame["from"], next);
            assert_eq!(
                frame["data"].as_str().unwrap().split("\r\n").count() as u64,
                count
            );
            next += count;
        }
        assert_eq!(next, to.top);
        let none = parse(&history(&terminal, "S", 0, 10));
        assert_eq!((none.len(), &none[0]["count"]), (1, &Value::from(0)));
    }
}
