//! Minimal VT state tracking over PTY output. Wrapper never rewrites program
//! output; it only needs to know when it may inject its own bytes (titles,
//! hints, bells) without landing inside an escape sequence or a character,
//! whether a real bell rang, and whether the program set the window title.

const BEL: u8 = 0x07;
const ESC: u8 = 0x1B;
const CAN: u8 = 0x18;
const SUB: u8 = 0x1A;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum State {
    #[default]
    Ground,
    Esc,
    Csi,
    /// OSC; the value is the numeric command parsed so far, `None` once the
    /// command is not a title.
    Osc(Option<u16>),
    OscBody(bool),
    OscEsc(bool),
    /// DCS, SOS, PM and APC bodies, terminated like OSC.
    Str,
    StrEsc,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) struct Scan {
    /// A BEL that rings, as opposed to one terminating an OSC.
    pub bell: bool,
    /// An OSC 0, 1 or 2 completed.
    pub title: bool,
}

#[derive(Default)]
pub(crate) struct Scanner {
    state: State,
    utf8_left: u8,
}

impl Scanner {
    pub fn scan(&mut self, bytes: &[u8]) -> Scan {
        let mut scan = Scan::default();
        for &b in bytes {
            self.step(b, &mut scan);
        }
        scan
    }

    /// Wrapper may write here without corrupting the program's output.
    pub fn at_ground(&self) -> bool {
        self.state == State::Ground && self.utf8_left == 0
    }

    fn step(&mut self, b: u8, scan: &mut Scan) {
        use State::*;
        if matches!(b, CAN | SUB) && self.state != Ground {
            self.state = Ground;
            return;
        }
        self.state = match self.state {
            Ground => {
                self.utf8_left = match b {
                    0x80..=0xBF => self.utf8_left.saturating_sub(1),
                    0xC2..=0xDF => 1,
                    0xE0..=0xEF => 2,
                    0xF0..=0xF4 => 3,
                    _ => 0,
                };
                match b {
                    ESC => Esc,
                    BEL => {
                        scan.bell = true;
                        Ground
                    }
                    _ => Ground,
                }
            }
            Esc => match b {
                b'[' => Csi,
                b']' => Osc(Some(0)),
                b'P' | b'X' | b'^' | b'_' => Str,
                ESC => Esc,
                // Intermediates keep the sequence open (`ESC ( B`, `ESC # 8`).
                0x20..=0x2F => Esc,
                _ => Ground,
            },
            Csi => match b {
                0x40..=0x7E => Ground,
                ESC => Esc,
                _ => Csi,
            },
            Osc(n) => match b {
                b'0'..=b'9' => {
                    Osc(n.and_then(|n| n.checked_mul(10)?.checked_add((b - b'0').into())))
                }
                b';' => OscBody(matches!(n, Some(0..=2))),
                BEL => Ground,
                ESC => OscEsc(false),
                _ => OscBody(false),
            },
            OscBody(title) => match b {
                BEL => {
                    scan.title |= title;
                    Ground
                }
                ESC => OscEsc(title),
                _ => OscBody(title),
            },
            OscEsc(title) => match b {
                b'\\' => {
                    scan.title |= title;
                    Ground
                }
                b'[' => Csi,
                b']' => Osc(Some(0)),
                _ => Ground,
            },
            Str => match b {
                ESC => StrEsc,
                _ => Str,
            },
            StrEsc => match b {
                b'\\' => Ground,
                ESC => StrEsc,
                _ => Str,
            },
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(chunks: &[&[u8]]) -> (Scan, bool) {
        let mut s = Scanner::default();
        let mut total = Scan::default();
        for c in chunks {
            let r = s.scan(c);
            total.bell |= r.bell;
            total.title |= r.title;
        }
        (total, s.at_ground())
    }

    #[test]
    fn title_terminators_are_not_doorbells() {
        let (r, ground) = scan(&[b"\x1b]0;my title\x07"]);
        assert_eq!(
            r,
            Scan {
                bell: false,
                title: true
            }
        );
        assert!(ground);
        let (r, _) = scan(&[b"\x1b]2;t\x1b\\"]);
        assert!(r.title && !r.bell);
        let (r, _) = scan(&[b"\x1b]7;file://x\x07"]);
        assert!(!r.title && !r.bell);
        let (r, _) = scan(&[b"done\x07"]);
        assert!(r.bell && !r.title);
    }

    #[test]
    fn sequences_split_across_chunks() {
        let (r, ground) = scan(&[b"\x1b]", b"0;ti", b"tle", b"\x07"]);
        assert!(r.title && !r.bell && ground);
        let (_, ground) = scan(&[b"text \x1b[3"]);
        assert!(!ground);
        let (_, ground) = scan(&[b"\x1b[31", b"m"]);
        assert!(ground);
        let (_, ground) = scan(&[b"\x1bP1$r", b"q\x1b\\"]);
        assert!(ground);
    }

    #[test]
    fn utf8_continuations_are_not_ground() {
        let euro = "€".as_bytes();
        let (_, ground) = scan(&[&euro[..1]]);
        assert!(!ground);
        let (_, ground) = scan(&[&euro[..2], &euro[2..]]);
        assert!(ground);
    }

    #[test]
    fn cancel_returns_to_ground() {
        let (r, ground) = scan(&[b"\x1b]0;abc\x18\x07"]);
        assert!(ground && r.bell && !r.title);
    }
}
