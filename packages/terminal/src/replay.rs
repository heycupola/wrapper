//! Bounded tail of PTY output so a late viewer sees a recent screen.

use std::collections::VecDeque;

pub(crate) const REPLAY_BYTES: usize = 256 * 1024;

pub(crate) struct Replay {
    bytes: VecDeque<u8>,
    cap: usize,
}

impl Replay {
    pub fn new(cap: usize) -> Self {
        Self {
            bytes: VecDeque::with_capacity(cap.min(64 * 1024)),
            cap,
        }
    }

    pub fn push(&mut self, chunk: &[u8]) {
        let chunk = &chunk[chunk.len().saturating_sub(self.cap)..];
        let overflow = (self.bytes.len() + chunk.len()).saturating_sub(self.cap);
        self.bytes.drain(..overflow);
        self.bytes.extend(chunk);
    }

    /// Everything but the last `held` bytes, which belong to a character the
    /// live stream has not emitted yet.
    pub fn snapshot(&mut self, held: usize) -> String {
        let end = self.bytes.len().saturating_sub(held);
        let bytes = &self.bytes.make_contiguous()[..end];
        crate::text::decode_tail(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_newest_bytes() {
        let mut r = Replay::new(8);
        r.push(b"hello ");
        r.push(b"world");
        assert_eq!(r.snapshot(0), "lo world");
        r.push(b"0123456789abc");
        assert_eq!(r.snapshot(0), "56789abc");
    }

    #[test]
    fn snapshot_never_starts_or_ends_inside_a_character() {
        let mut r = Replay::new(4);
        r.push("a€".as_bytes()); // 4 bytes
        r.push("é".as_bytes()); // pushes out "a" and the first byte of "€"
        assert_eq!(r.snapshot(0), "é");
        r.push(&"😀".as_bytes()[..2]);
        assert_eq!(r.snapshot(2), "é");
    }
}
