//! Bytes to protocol text. Frames carry JSON strings, so a UTF-8 character
//! split across two reads must be held back rather than replaced.

/// UTF-8 bytes per `output` frame. JSON escapes at most 6 bytes per input byte
/// (`\u001b`), so a frame stays under `MAX_MESSAGE`, and its UTF-16 length is
/// at most its byte length, well under `MAX_TERMINAL_DATA`.
pub(crate) const FRAME_BYTES: usize = 16 * 1024;

const _: () = assert!(FRAME_BYTES * 6 + 256 <= wrapper_protocol::MAX_MESSAGE);
const _: () = assert!(FRAME_BYTES <= wrapper_protocol::MAX_TERMINAL_DATA);

/// Incremental lossy decoder: invalid bytes become U+FFFD, an incomplete
/// trailing character waits for the next chunk.
#[derive(Default)]
pub(crate) struct Utf8Stream {
    carry: Vec<u8>,
}

impl Utf8Stream {
    pub fn decode(&mut self, bytes: &[u8], out: &mut String) {
        self.feed(bytes, Some(out));
    }

    /// Keeps the character boundary state without producing text, for when
    /// nobody is listening.
    pub fn skip(&mut self, bytes: &[u8]) {
        self.feed(bytes, None);
    }

    fn feed(&mut self, bytes: &[u8], out: Option<&mut String>) {
        if self.carry.is_empty() {
            self.decode_from(bytes, out);
        } else {
            let mut joined = std::mem::take(&mut self.carry);
            joined.extend_from_slice(bytes);
            self.decode_from(&joined, out);
        }
    }

    fn decode_from(&mut self, mut bytes: &[u8], mut out: Option<&mut String>) {
        loop {
            match std::str::from_utf8(bytes) {
                Ok(text) => {
                    if let Some(out) = out {
                        out.push_str(text);
                    }
                    return;
                }
                Err(e) => {
                    let (valid, rest) = bytes.split_at(e.valid_up_to());
                    if let Some(out) = out.as_deref_mut() {
                        out.push_str(std::str::from_utf8(valid).unwrap_or_default());
                    }
                    match e.error_len() {
                        Some(n) => {
                            if let Some(out) = out.as_deref_mut() {
                                out.push(char::REPLACEMENT_CHARACTER);
                            }
                            bytes = &rest[n..];
                        }
                        None => {
                            self.carry.extend_from_slice(rest);
                            return;
                        }
                    }
                }
            }
        }
    }

    /// Bytes of an unfinished character, not yet part of any decoded text.
    pub fn pending(&self) -> usize {
        self.carry.len()
    }

    /// At end of stream an unfinished character is invalid.
    pub fn finish(&mut self, out: &mut String) {
        if !self.carry.is_empty() {
            self.carry.clear();
            out.push(char::REPLACEMENT_CHARACTER);
        }
    }
}

/// Splits `text` into pieces of at most `max` bytes, never inside a character.
pub(crate) fn chunks(text: &str, max: usize) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let mut end = rest.len().min(max.max(4));
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        let (head, tail) = rest.split_at(end);
        rest = tail;
        Some(head)
    })
}

/// Decodes a buffer whose start may have been cut by a ring buffer: leading
/// continuation bytes are skipped instead of shown as U+FFFD.
pub(crate) fn decode_tail(bytes: &[u8]) -> String {
    let skip = bytes
        .iter()
        .take(3)
        .take_while(|&&b| b & 0xC0 == 0x80)
        .count();
    String::from_utf8_lossy(&bytes[skip..]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_all(parts: &[&[u8]]) -> Vec<String> {
        let mut stream = Utf8Stream::default();
        parts
            .iter()
            .map(|p| {
                let mut out = String::new();
                stream.decode(p, &mut out);
                out
            })
            .collect()
    }

    #[test]
    fn holds_back_split_characters() {
        let bytes = "aé€😀".as_bytes();
        for split in 0..=bytes.len() {
            let (a, b) = bytes.split_at(split);
            let joined: String = decode_all(&[a, b]).concat();
            assert_eq!(joined, "aé€😀", "split at {split}");
        }
        // Byte by byte: nothing is emitted until a character completes.
        let parts: Vec<&[u8]> = "😀".as_bytes().chunks(1).collect();
        assert_eq!(decode_all(&parts), ["", "", "", "😀"]);
    }

    #[test]
    fn invalid_bytes_become_replacement_characters() {
        assert_eq!(decode_all(&[b"a\xffb"]).concat(), "a\u{FFFD}b");
        assert_eq!(decode_all(&[b"\xe2\x82", b"x"]).concat(), "\u{FFFD}x");
        let mut stream = Utf8Stream::default();
        let mut out = String::new();
        stream.decode(b"\xf0\x9f", &mut out);
        assert_eq!(stream.pending(), 2);
        stream.finish(&mut out);
        assert_eq!(out, "\u{FFFD}");
    }

    #[test]
    fn skipping_keeps_the_boundary() {
        let mut stream = Utf8Stream::default();
        let bytes = "a😀".as_bytes();
        stream.skip(&bytes[..3]);
        assert_eq!(stream.pending(), 2);
        let mut out = String::new();
        stream.decode(&bytes[3..], &mut out);
        assert_eq!(out, "😀");
    }

    #[test]
    fn chunks_respect_char_boundaries_and_limits() {
        let text = "é".repeat(10_000) + "abc";
        let parts: Vec<&str> = chunks(&text, FRAME_BYTES).collect();
        assert_eq!(parts.concat(), text);
        assert!(parts.iter().all(|p| p.len() <= FRAME_BYTES));
        assert!(parts.len() > 1);
        let emoji: Vec<&str> = chunks("😀😀", 5).collect();
        assert_eq!(emoji, ["😀", "😀"]);
        assert_eq!(chunks("", 8).count(), 0);
    }

    #[test]
    fn decode_tail_skips_a_cut_character() {
        let bytes = "€x".as_bytes();
        assert_eq!(decode_tail(&bytes[1..]), "x");
        assert_eq!(decode_tail(b"plain"), "plain");
    }
}
