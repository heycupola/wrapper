//! Typing ahead (GATEWAY.md section 5.3): shows a typed character before the
//! program has answered, once this prompt has proven that it echoes.

use crate::screen::Screen;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const WORTH_SHOWING: Duration = Duration::from_millis(100);

struct Guess {
    n: u64,
    col: usize,
    row: usize,
    c: char,
    at: Instant,
}

#[derive(Default)]
pub struct Typing {
    /// Number of the last `input` on this channel.
    sent: u64,
    /// Highest number the program has answered.
    answered: u64,
    held: u64,
    guesses: VecDeque<Guess>,
    trust: bool,
    delay: Duration,
}

fn guessable(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let c = chars.next().filter(|_| chars.next().is_none())?;
    matches!(c, ' '..='~' | '\u{A1}'..='\u{AC}' | '\u{AE}'..='\u{24F}').then_some(c)
}

impl Typing {
    /// Records one `input` and returns its number. `screen` is what the
    /// program shows, or `None` when nothing may be guessed.
    pub fn typed(&mut self, text: &str, screen: Option<&Screen>, now: Instant) -> u64 {
        self.sent += 1;
        let c = guessable(text);
        let place = screen
            .filter(|s| s.cursor_visible() && self.held <= self.answered)
            .map(|s| match self.guesses.back() {
                Some(last) => (last.col + 1, last.row, s),
                None => (s.cursor().0, s.cursor().1, s),
            })
            .filter(|(col, _, s)| col + 1 < usize::from(s.size.cols));
        if let (Some(c), Some((col, row, _))) = (c, place) {
            self.guesses.push_back(Guess {
                n: self.sent,
                col,
                row,
                c,
                at: now,
            });
        } else {
            self.held = self.sent;
            if c.is_none() && text != "\x7f" {
                self.trust = false;
            }
        }
        self.sent
    }

    /// Compares the guesses with a new screen.
    pub fn judge(&mut self, screen: &Screen, input: u64, now: Instant) {
        self.answered = self.answered.max(input);
        let (col, row) = screen.cursor();
        let visible = screen.cursor_visible();
        while let Some(guess) = self.guesses.front() {
            let right = visible
                && (guess.row == row && guess.col < col)
                && screen.char_at(guess.col, guess.row) == Some(guess.c);
            if right {
                self.trust = true;
                self.delay = now.saturating_duration_since(guess.at);
                self.guesses.pop_front();
            } else if guess.n <= input {
                return self.forget();
            } else {
                break;
            }
        }
        if visible && (self.guesses.front()).is_some_and(|g| (g.col, g.row) != (col, row)) {
            self.forget();
        }
    }

    pub fn forget(&mut self) {
        self.guesses.clear();
        self.trust = false;
    }

    /// A new channel counts from 1 again.
    pub fn restart(&mut self) {
        *self = Typing::default();
    }

    pub fn shown(&self) -> impl Iterator<Item = (usize, usize, char)> {
        let show = self.trust && self.delay >= WORTH_SHOWING;
        let guesses = self.guesses.iter().filter(move |_| show);
        guesses.map(|g| (g.col, g.row, g.c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Size, screen::Terminal};
    use serde_json::Value;

    #[test]
    fn fixtures() {
        let path = "../protocol/fixtures/typing-v1.json";
        let fixture: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for case in fixture["cases"].as_array().unwrap() {
            let size = Size {
                cols: case["cols"].as_u64().unwrap() as u16,
                rows: 4,
            };
            let start = Instant::now();
            let mut typing = Typing::default();
            let mut screen = Terminal::new(size).screen(0);
            let mut echo = true;
            for (n, step) in case["steps"].as_array().unwrap().iter().enumerate() {
                let name = format!("{} step {n}", case["name"]);
                let now = start + Duration::from_millis(step["at"].as_u64().unwrap());
                if let Some(text) = step["type"].as_str() {
                    let sent = typing.typed(text, echo.then_some(&screen), now);
                    assert_eq!(sent, step["n"], "{name}");
                } else {
                    let s = &step["screen"];
                    let mut terminal = Terminal::new(size);
                    for (n, row) in s["rows"].as_array().unwrap().iter().enumerate() {
                        let row = row.as_str().unwrap();
                        terminal.feed(format!("\x1b[{}H{row}", n + 1).as_bytes());
                    }
                    let at = |n: usize| s["cursor"][n].as_u64().unwrap() + 1;
                    let mode = if s["cursorVisible"] == true { 'h' } else { 'l' };
                    terminal.feed(format!("\x1b[{};{}H\x1b[?25{mode}", at(1), at(0)).as_bytes());
                    screen = terminal.screen(0);
                    echo = s["echo"] == true;
                    if s["complete"] == true || !echo {
                        typing.forget();
                    }
                    typing.judge(&screen, s["input"].as_u64().unwrap(), now);
                }
                let shown: Vec<Value> = typing
                    .shown()
                    .map(|(col, row, c)| serde_json::json!([col, row, c]))
                    .collect();
                assert_eq!(Value::from(shown), step["show"], "{name}");
            }
        }
    }
}
