//! String rules shared by names, pairing URIs and control messages. Lengths
//! other than names count UTF-16 code units and whitespace follows ECMAScript,
//! because the v1 fixtures and the Swift viewer were written against those
//! definitions.

use crate::MAX_NAME_CHARS;

/// ECMAScript `WhiteSpace` and `LineTerminator` (what `\s` and `trim` use).
pub(crate) fn js_space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

pub(crate) fn js_trim(s: &str) -> &str {
    s.trim_matches(js_space)
}

pub(crate) fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

pub(crate) fn base64url_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
}

/// Names travel to other machines and are printed in terminals, so control
/// characters (C0, DEL, C1) and bidi overrides or isolates are refused rather
/// than stripped.
fn forbidden(c: char) -> bool {
    matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// `device.name`, `gateway.name` and the pairing URI `n`: 1 to 64 code points,
/// not blank, no control or bidi override characters.
pub fn valid_name(name: &str) -> bool {
    !js_trim(name).is_empty()
        && name.chars().count() <= MAX_NAME_CHARS
        && !name.chars().any(forbidden)
}
