use super::*;

const SIZE: Size = Size { cols: 80, rows: 24 };

/// The host's terminal, a device's terminal, and what the device was sent.
struct Pair {
    host: Terminal,
    device: Terminal,
    sent: Option<Screen>,
    seq: u64,
}

impl Pair {
    fn new(size: Size) -> Pair {
        Pair {
            host: Terminal::new(size),
            device: Terminal::new(size),
            sent: None,
            seq: 0,
        }
    }

    fn sync(&mut self) -> Update {
        self.seq += 1;
        let to = self.host.screen(self.seq);
        let update = self.host.update(self.sent.as_ref(), &to);
        self.device.feed(update.data.as_bytes());
        self.check(&to);
        self.sent = Some(to);
        update
    }

    fn check(&mut self, to: &Screen) {
        let got = self.device.screen(0);
        assert_eq!(got.text(), to.text(), "text of screen {}", self.seq);
        for (n, (got, want)) in got.rows.iter().zip(&to.rows).enumerate() {
            assert_eq!(got, want, "row {n} of screen {}", self.seq);
        }
        assert_eq!(got.cursor, to.cursor);
        assert_eq!(got.cursor_visible, to.cursor_visible);
        assert_eq!(got.modes, to.modes, "modes of screen {}", self.seq);
        assert_eq!(got.shape, to.shape);
        assert_eq!(
            got.title.unwrap_or_default(),
            to.title.clone().unwrap_or_default()
        );
    }

    fn step(&mut self, output: &str) -> Update {
        self.host.feed(output.as_bytes());
        self.sync()
    }

    fn device_history(&self) -> Vec<&str> {
        self.device.history(u64::MAX, 100_000).1.collect()
    }
}

fn recording(name: &str) -> (Size, Vec<(f64, String)>) {
    let path = format!(
        "{}/../../tools/recordings/{name}.cast",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap();
    let mut lines = text
        .lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap());
    let head = lines.next().unwrap();
    let size = Size {
        cols: head["width"].as_u64().unwrap() as u16,
        rows: head["height"].as_u64().unwrap() as u16,
    };
    let events = lines.map(|e| (e[0].as_f64().unwrap(), e[2].as_str().unwrap().to_owned()));
    (size, events.collect())
}

/// The acceptance test: whatever screens are skipped, the device ends with
/// the picture the raw stream would have given it.
#[test]
fn recordings_end_with_the_same_screen_at_every_pace() {
    for name in ["claude", "codex", "vim", "htop", "text"] {
        let (size, events) = recording(name);
        for every in [1, 7, 60, usize::MAX] {
            let mut pair = Pair::new(size);
            for (n, (_, output)) in events.iter().enumerate() {
                pair.host.feed(output.as_bytes());
                if n % every == 0 {
                    pair.sync();
                }
            }
            pair.host
                .expire(Instant::now() + std::time::Duration::from_secs(1));
            pair.sync();
        }
    }
}

fn numbered(from: usize, count: usize) -> String {
    (from..from + count)
        .map(|n| format!("\x1b[3{}mline {n}\x1b[m\r\n", n % 8))
        .collect()
}

#[test]
fn lines_reach_the_scrollback_once_and_in_order() {
    let mut pair = Pair::new(SIZE);
    pair.sync();
    let mut next = 1;
    for burst in [1, 5, 30, 3, 90, 24, 23, 25] {
        let top = pair.host.top;
        let update = pair.step(&numbered(next, burst));
        assert_eq!(update.scrolled, pair.host.top - top);
        next += burst;
    }
    let host: Vec<&str> = pair.host.history(u64::MAX, 100_000).1.collect();
    assert_eq!(pair.device_history(), host);
    assert_eq!(host.len(), next - 1 - 23);
    assert_eq!(host[0], "\x1b[0;31mline 1\x1b[m");
}

#[test]
fn a_flood_is_skipped_and_kept_for_later() {
    let mut pair = Pair::new(SIZE);
    pair.step("start\r\n");
    let update = pair.step(&numbered(1, 20_000));
    assert_eq!(update.scrolled, 0);
    assert!(update.data.len() < 1000, "{}", update.data.len());
    assert_eq!(pair.host.top, 20_001 - 23);
    assert_eq!(pair.host.top - pair.host.first(), HISTORY_LINES as u64);
    let (from, lines) = pair.host.history(pair.host.top - 10, 3);
    assert_eq!(from, pair.host.top - 13);
    let lines: Vec<&str> = lines.collect();
    assert_eq!(lines.len(), 3);
    assert!(
        lines[2].contains(&format!("line {}\x1b", from + 2)),
        "{lines:?}"
    );
    let (from, lines) = pair.host.history(5, 100);
    assert_eq!((from, lines.count()), (pair.host.first(), 0));
}

#[test]
fn full_screen_programs_come_and_go() {
    let mut pair = Pair::new(SIZE);
    pair.sync();
    pair.step(&numbered(1, 30));
    // Lines and the switch in one read: the lines belong to the old screen.
    let update =
        pair.step(&(numbered(31, 4) + "\x1b[?1049h\x1b[2J\x1b[Heditor\x1b[?1h\x1b[?2004h"));
    assert_eq!(update.scrolled, 4);
    pair.step("\x1b[5;5H\x1b[7mstatus\x1b[m\x1b[?25l");
    pair.step("\x1b[?1049l\x1b[?1l\x1b[?25hback\r\n");
    // In and out between two screens, with output on both sides.
    pair.step(&(numbered(40, 3) + "\x1b[?1049hflash\x1b[?1049l" + &numbered(43, 3)));
    let host: Vec<&str> = pair.host.history(u64::MAX, 1000).1.collect();
    assert_eq!(pair.device_history(), host);
}

#[test]
fn a_cleared_scrollback_is_cleared_there_too() {
    let mut pair = Pair::new(SIZE);
    pair.sync();
    pair.step(&numbered(1, 60));
    assert!(!pair.device_history().is_empty());
    let redraw = format!(
        "\x1b[?2026h\x1b[2J\x1b[3J\x1b[H{}\x1b[?2026l",
        numbered(100, 50)
    );
    let update = pair.step(&redraw);
    assert!(update.data.contains("\x1b[3J"));
    let host: Vec<&str> = pair.host.history(u64::MAX, 1000).1.collect();
    assert_eq!(host.len(), 27);
    assert_eq!(pair.device_history(), host);
    pair.step("\x1bcfresh");
    assert_eq!(pair.host.first(), pair.host.top);
}

#[test]
fn a_synchronized_update_shows_nothing_halfway() {
    let mut pair = Pair::new(SIZE);
    pair.step("before");
    pair.step("\x1b[?2026h\x1b[2J\x1b[Hhalf");
    assert_eq!(pair.device.screen(0).text()[0], "before");
    assert!(pair.host.deadline().is_some());
    pair.host.expire(Instant::now());
    pair.sync();
    assert_eq!(pair.device.screen(0).text()[0], "before");
    pair.host
        .expire(Instant::now() + std::time::Duration::from_secs(1));
    pair.sync();
    assert_eq!(pair.device.screen(0).text()[0], "half");
}

#[test]
fn bells_titles_and_copies_travel_once() {
    let mut pair = Pair::new(SIZE);
    pair.sync();
    let update = pair.step("\x07\x07\x1b]2;tests\x07\x1b]52;c;aGF6xLFy\x07");
    assert_eq!(update.data.matches('\x07').count(), 1);
    assert!(update.data.contains("\x1b]2;tests\x1b\\"));
    assert!(update.data.contains("\x1b]52;c;aGF6xLFy\x1b\\"));
    assert_eq!(pair.step("").data, "");
    // A device that starts later gets the title, but no old bell or copy.
    let to = pair.host.screen(99);
    let update = pair.host.update(None, &to);
    assert!(update.complete && update.data.contains("tests"));
    assert!(!update.data.contains('\x07') && !update.data.contains("]52;"));
}

#[test]
fn joined_emoji_arrive_in_one_piece() {
    let mut pair = Pair::new(SIZE);
    pair.step("xxxxxxxxxxxxxxxx");
    let update = pair.step("\r👩\u{200D}💻 👍🏽 🇹🇷 ❤\u{FE0F}|e\u{301}|مرحبا|日本");
    for whole in ["👩\u{200D}💻", "👍🏽", "🇹🇷", "❤\u{FE0F}", "e\u{301}", "مرحبا"]
    {
        assert!(update.data.contains(whole), "{whole}");
    }
    pair.step("\x1b[3G界\x1b[2Gb");
}

#[test]
fn styles_and_links_survive() {
    let mut pair = Pair::new(SIZE);
    pair.step("\x1b[1;2;3;4;7;8;9;38;5;200;48;2;1;2;3mall\x1b[0;4:3;58:2::9:8:7mcurl\x1b[0;95;103mbright\x1b[m");
    pair.step("\x1b]8;;https://wrapper.sh\x1b\\link\x1b]8;;\x1b\\ \x1b]8;id=a;https://cupo.la\x1b\\more\x1b]8;;\x1b\\");
    pair.step("\r\n\x1b[41m\x1b[K\x1b[m\x1b[5 q\x1b[>5u\x1b=");
    pair.step("\x1b[2;3H\x1b[41m\x1b[K\x1b[m\x1b[<u\x1b>\x1b[0 q");
}

#[test]
fn a_new_size_sends_a_complete_screen() {
    let mut pair = Pair::new(SIZE);
    pair.step(&numbered(1, 40));
    let small = Size { cols: 40, rows: 12 };
    pair.host.resize(small);
    pair.device = Terminal::new(small);
    assert!(pair.sync().complete);
}

/// Sequences may be cut anywhere, also those the splitter looks for.
#[test]
fn reads_may_end_anywhere() {
    let output = numbered(1, 30) + "\x1b[?1049hé🚀\x1b[?1049l\x1b[2J\x1b[3J" + &numbered(50, 30);
    let mut whole = Terminal::new(SIZE);
    whole.feed(output.as_bytes());
    let want = whole.screen(0);
    for step in [1, 2, 3, 5] {
        let mut parts = Terminal::new(SIZE);
        output.as_bytes().chunks(step).for_each(|c| parts.feed(c));
        assert!(parts.screen(0).same(&want), "in steps of {step}");
        assert!(
            parts
                .history(u64::MAX, 1000)
                .1
                .eq(whole.history(u64::MAX, 1000).1)
        );
    }
}

/// Random output, screens at random moments: the two never drift apart.
#[test]
fn random_output_keeps_both_ends_equal() {
    use rand::{Rng, SeedableRng, rngs::StdRng};
    for seed in 0..300 {
        let mut rng = StdRng::seed_from_u64(seed);
        let size = Size {
            cols: rng.random_range(2..30),
            rows: rng.random_range(1..10),
        };
        let mut pair = Pair::new(size);
        for _ in 0..40 {
            for _ in 0..rng.random_range(1..12) {
                let (a, b) = (rng.random_range(0..12), rng.random_range(0..32));
                let piece = match rng.random_range(0..24) {
                    0 => format!("\x1b[{a};{b}H"),
                    1 => format!("\x1b[{};4{}m", 30 + a % 8, b % 8),
                    2 => format!("\x1b[{}m", [0, 1, 2, 3, 4, 7, 9][a % 7]),
                    3 => format!("\x1b[{}K", a % 3),
                    4 => format!("\x1b[{}J", a % 4),
                    5 => format!("\x1b[{a}L"),
                    6 => format!("\x1b[{a}M"),
                    7 => format!("\x1b[{a}@"),
                    8 => format!("\x1b[{a}P"),
                    9 => format!("\x1b[{a}X"),
                    10 => format!("\x1b[{a};{b}r"),
                    11 => format!("\x1b[{a}S"),
                    12 => format!("\x1b[{a}T"),
                    13 => ["\x1b[?1049h", "\x1b[?1049l", "\x1b[?25l", "\x1b[?25h"][a % 4].into(),
                    14 => ["\x1b[?1h", "\x1b[?1002h", "\x1b[?1006h", "\x1b[?2004l"][a % 4].into(),
                    15 => ["\t", "\x08", "\x1bM", "\x1b7", "\x1b8", "\x07"][a % 6].into(),
                    16 => ["界", "🚀", "👩\u{200D}💻", "🇹🇷", "e\u{301}", "ş", "م"][a % 7].into(),
                    17..=19 => "\r\n".repeat(a % 5),
                    _ => "abc def ghi"[..a % 11].into(),
                };
                pair.host.feed(piece.as_bytes());
            }
            pair.sync();
        }
    }
}

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../protocol/fixtures/screen-v1.json"
);

/// Writes `screen-v1.json` from the recordings:
/// `cargo test -p wrapper-terminal write_the_screen_fixture -- --ignored`
#[test]
#[ignore = "changes a checked-in file"]
fn write_the_screen_fixture() {
    use serde_json::json;
    let mut cases = Vec::new();
    for name in ["claude", "codex", "vim", "htop", "text"] {
        let (size, events) = recording(name);
        let mut host = Terminal::new(size);
        let mut sent: Option<Screen> = None;
        let mut steps = Vec::new();
        let every = events.len().div_ceil(6);
        for (n, chunk) in events.chunks(every).enumerate() {
            for (_, output) in chunk {
                host.feed(output.as_bytes());
            }
            host.expire(Instant::now() + std::time::Duration::from_secs(1));
            let to = host.screen(n as u64 + 1);
            // The fourth step is what follows a drop that took too long.
            let base = sent.as_ref().filter(|_| n != 3);
            let update = host.update(base, &to);
            let mut text = to.text();
            while text.last().is_some_and(String::is_empty) {
                text.pop();
            }
            steps.push(json!({
                "seq": to.seq,
                "base": base.map_or(0, |b| b.seq),
                "top": to.top,
                "scrolled": update.scrolled,
                "data": update.data,
                "text": text,
                "cursor": [to.cursor.0, to.cursor.1],
                "cursorVisible": to.cursor_visible,
            }));
            sent = Some(to);
        }
        cases.push(json!({ "name": name, "cols": size.cols, "rows": size.rows, "steps": steps }));
    }
    let fixture = json!({
        "about": "GATEWAY.md section 5.2. Feed `data` of every step to one terminal of the given \
                  size. It must then show `text`, one string per row without spaces at the end, \
                  empty rows at the bottom left out, and the cursor at column, row, from 0.",
        "cases": cases,
    });
    let text = serde_json::to_string_pretty(&fixture).unwrap() + "\n";
    std::fs::write(FIXTURE, text).unwrap();
}

#[test]
fn the_screen_fixture_holds() {
    let text = std::fs::read_to_string(FIXTURE).unwrap();
    let fixture: serde_json::Value = serde_json::from_str(&text).unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 5);
    for case in cases {
        let number = |key: &str| case[key].as_u64().unwrap();
        let mut device = Terminal::new(Size::clamped(number("cols"), number("rows")));
        for step in case["steps"].as_array().unwrap() {
            device.feed(step["data"].as_str().unwrap().as_bytes());
            let screen = device.screen(0);
            let mut text = screen.text();
            while text.last().is_some_and(String::is_empty) {
                text.pop();
            }
            let name = format!("{} {}", case["name"], step["seq"]);
            assert_eq!(serde_json::json!(text), step["text"], "{name}");
            let cursor = serde_json::json!([screen.cursor.0, screen.cursor.1]);
            assert_eq!(cursor, step["cursor"], "{name}");
            assert_eq!(screen.cursor_visible, step["cursorVisible"], "{name}");
        }
    }
}
