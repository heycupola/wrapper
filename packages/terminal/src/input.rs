//! Keyboard input filters: the Wrapper prefix key and terminal replies.

use std::time::Duration;
use tokio::time::Instant;

/// A stray prefix (in a paste, say) must never leave the filter armed and
/// swallowing Ctrl+C; it is passed through after this long.
pub(crate) const ARMED_TIMEOUT: Duration = Duration::from_millis(1500);

const ESC: u8 = 0x1B;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Share,
    Unshare,
    Typing,
    Status,
    Detach,
}

/// `<prefix> <letter>` runs a command, `<prefix> <prefix>` sends the prefix
/// byte itself, `<prefix> Esc` cancels. Anything else is forwarded together
/// with the prefix: no keystroke the user typed is ever dropped.
pub(crate) struct PrefixFilter {
    prefix: u8,
    armed_until: Option<Instant>,
}

impl PrefixFilter {
    pub fn new(prefix: u8) -> Self {
        Self {
            prefix,
            armed_until: None,
        }
    }

    pub fn armed(&self) -> bool {
        self.armed_until.is_some()
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.armed_until
    }

    /// Appends the bytes the program should receive to `out`.
    pub fn feed(&mut self, input: &[u8], out: &mut Vec<u8>, commands: &mut Vec<Command>) {
        for &b in input {
            if self.armed_until.take().is_none() {
                if b == self.prefix {
                    self.armed_until = Some(Instant::now() + ARMED_TIMEOUT);
                } else {
                    out.push(b);
                }
                continue;
            }
            let command = match b {
                b's' => Command::Share,
                b'u' => Command::Unshare,
                b'w' => Command::Typing,
                b'?' => Command::Status,
                b'd' => Command::Detach,
                ESC => continue,
                b if b == self.prefix => {
                    out.push(b);
                    continue;
                }
                b => {
                    out.extend_from_slice(&[self.prefix, b]);
                    continue;
                }
            };
            commands.push(command);
        }
    }

    /// The armed deadline passed: release the prefix byte to the program.
    pub fn expire(&mut self, out: &mut Vec<u8>) {
        if self.armed_until.take().is_some() {
            out.push(self.prefix);
        }
    }
}

/// `Ctrl+\` for 0x1C, `Ctrl+A` for 0x01, the character itself otherwise.
pub(crate) fn prefix_label(prefix: u8) -> String {
    match prefix {
        0x00..=0x1F => format!("Ctrl+{}", char::from(prefix ^ 0x40)),
        0x7F => "Ctrl+?".into(),
        b if b.is_ascii_graphic() => char::from(b).to_string(),
        b => format!("0x{b:02X}"),
    }
}

/// Removes replies a terminal sends unprompted by the user: cursor position
/// and device status/attribute reports, focus events, and OSC answers. A
/// viewer's terminal answers queries meant for the owner's; forwarding those
/// would feed the program duplicate replies. Incomplete sequences are kept.
pub(crate) fn strip_terminal_replies(input: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < input.len() {
        match reply_len(&input[i..]) {
            Some(n) => i += n,
            None => {
                out.push(input[i]);
                i += 1;
            }
        }
    }
}

fn reply_len(s: &[u8]) -> Option<usize> {
    if s.first() != Some(&ESC) {
        return None;
    }
    match s.get(1)? {
        b'[' => {
            let body = &s[2..];
            let params = body
                .iter()
                .take_while(|b| (0x30..=0x3F).contains(*b))
                .count();
            let inter = body[params..]
                .iter()
                .take_while(|b| (0x20..=0x2F).contains(*b))
                .count();
            let fin = *body.get(params + inter)?;
            matches!(fin, b'R' | b'c' | b'n' | b'I' | b'O').then_some(2 + params + inter + 1)
        }
        b']' => {
            let body = &s[2..];
            body.iter().enumerate().find_map(|(j, &b)| match b {
                0x07 => Some(2 + j + 1),
                ESC if body.get(j + 1) == Some(&b'\\') => Some(2 + j + 2),
                _ => None,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(f: &mut PrefixFilter, input: &[u8]) -> (Vec<u8>, Vec<Command>) {
        let (mut out, mut cmds) = (Vec::new(), Vec::new());
        f.feed(input, &mut out, &mut cmds);
        (out, cmds)
    }

    #[test]
    fn commands_and_pass_through() {
        let mut f = PrefixFilter::new(0x1C);
        assert_eq!(run(&mut f, b"ls\r"), (b"ls\r".to_vec(), vec![]));
        assert_eq!(run(&mut f, b"\x1cs"), (vec![], vec![Command::Share]));
        assert_eq!(
            run(&mut f, b"a\x1c?b\x1cw\x1cu\x1cd"),
            (
                b"ab".to_vec(),
                vec![
                    Command::Status,
                    Command::Typing,
                    Command::Unshare,
                    Command::Detach
                ]
            )
        );
        assert!(!f.armed());
    }

    #[test]
    fn never_drops_user_bytes() {
        let mut f = PrefixFilter::new(0x1C);
        assert_eq!(run(&mut f, b"\x1c\x1c"), (vec![0x1C], vec![]));
        assert_eq!(run(&mut f, b"\x1cx"), (vec![0x1C, b'x'], vec![]));
        assert_eq!(run(&mut f, b"\x1c\x03"), (vec![0x1C, 0x03], vec![]));
        assert_eq!(run(&mut f, b"\x1c\x1b"), (vec![], vec![]));
        // Armed across reads, then a timeout releases the prefix.
        assert_eq!(run(&mut f, b"\x1c"), (vec![], vec![]));
        assert!(f.armed() && f.deadline().is_some());
        assert_eq!(run(&mut f, b"s"), (vec![], vec![Command::Share]));
        run(&mut f, b"\x1c");
        let mut out = Vec::new();
        f.expire(&mut out);
        assert_eq!(out, [0x1C]);
        assert!(!f.armed());
        f.expire(&mut out);
        assert_eq!(out, [0x1C]);
    }

    #[test]
    fn labels() {
        assert_eq!(prefix_label(0x1C), "Ctrl+\\");
        assert_eq!(prefix_label(0x01), "Ctrl+A");
        assert_eq!(prefix_label(0x00), "Ctrl+@");
        assert_eq!(prefix_label(b'`'), "`");
    }

    #[test]
    fn strips_only_complete_replies() {
        let strip = |s: &[u8]| {
            let mut out = Vec::new();
            strip_terminal_replies(s, &mut out);
            out
        };
        assert_eq!(strip(b"a\x1b[12;40Rb"), b"ab");
        assert_eq!(strip(b"\x1b[?62;22c\x1b[>1;10;0c"), b"");
        assert_eq!(strip(b"\x1b[I\x1b[O"), b"");
        assert_eq!(strip(b"\x1b]11;rgb:0000/0000/0000\x1b\\x"), b"x");
        assert_eq!(strip(b"\x1b]10;rgb:ffff/ffff/ffff\x07"), b"");
        // Keys: arrows, function keys, a bare Esc, and an unfinished reply.
        for keep in [
            &b"\x1b[A"[..],
            b"\x1b[15~",
            b"\x1b",
            b"\x1b[12;4",
            b"\x1b]11;rgb",
        ] {
            assert_eq!(strip(keep), keep);
        }
    }
}
