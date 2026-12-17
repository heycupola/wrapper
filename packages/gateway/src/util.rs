use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use std::fmt::Write;
use std::time::SystemTime;
use subtle::ConstantTimeEq;
use time::OffsetDateTime;

pub(crate) fn level() -> u8 {
    use std::{env, sync::OnceLock};
    static LEVEL: OnceLock<u8> = OnceLock::new();
    *LEVEL.get_or_init(|| match env::var("WRAPPER_LOG").as_deref() {
        Ok("off") => 0,
        Ok("error") => 1,
        Ok("warn") => 2,
        Ok("info") => 3,
        Ok("debug") => 4,
        _ if matches!(
            env::var("WRAPPER_ENV").as_deref(),
            Ok("development" | "test")
        ) =>
        {
            3
        }
        _ => 2,
    })
}

macro_rules! log {
    ($level:literal; $($arg:tt)*) => {{
        if $crate::util::level() >= $level {
            eprintln!("wrapper-gateway: {}", format_args!($($arg)*));
        }
    }};
    ($($arg:tt)*) => { $crate::util::log!(2; $($arg)*) };
}
pub(crate) use log;

pub(crate) fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub(crate) fn b64_32(text: &str) -> Option<[u8; 32]> {
    let bytes = URL_SAFE_NO_PAD.decode(text).ok()?;
    bytes.try_into().ok()
}

pub(crate) fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    rand::fill(&mut bytes);
    bytes
}

/// `<prefix>` plus 12 base64url characters (9 random bytes).
pub(crate) fn random_id(prefix: &str) -> String {
    format!("{prefix}{}", b64(&random::<9>()))
}

pub(crate) fn prefixed_id(text: &str, prefix: &str) -> bool {
    text.strip_prefix(prefix).is_some_and(|rest| {
        rest.len() == 12
            && rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    })
}

pub(crate) fn sha256_hex(text: &str) -> String {
    let mut out = String::with_capacity(64);
    for byte in Sha256::digest(text.as_bytes()) {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub(crate) fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.ct_eq(b).into()
}

/// `2026-12-17T19:23:11.000Z`, the form JavaScript's `toISOString` writes.
pub(crate) fn iso(at: SystemTime) -> String {
    let t = OffsetDateTime::from(at);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second(),
        t.millisecond()
    )
}

/// At most `max` UTF-16 code units, never splitting a character.
pub(crate) fn clip_utf16(text: &str, max: usize) -> String {
    let mut units = 0;
    let mut end = 0;
    for (index, c) in text.char_indices() {
        units += c.len_utf16();
        if units > max {
            break;
        }
        end = index + c.len_utf8();
    }
    text[..end].to_owned()
}

/// `encodeURIComponent`.
pub(crate) fn encode_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for &b in value.as_bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(clip_utf16("a🙂b", 2), "a");
        assert_eq!(clip_utf16("a🙂b", 3), "a🙂");
        assert_eq!(encode_component("a b/+"), "a%20b%2F%2B");
        assert!(prefixed_id(&random_id("dev_"), "dev_"));
        assert!(!prefixed_id("dev_short", "dev_"));
        assert_eq!(
            iso(SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(1_500)),
            "1970-01-01T00:00:01.500Z"
        );
        assert_eq!(sha256_hex("abc").len(), 64);
    }
}
