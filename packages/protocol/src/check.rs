//! Field checks shared by control messages and session frames.

use serde_json::{Map, Value};

use crate::text::utf16_len;

const MAX_SAFE_INTEGER: i64 = (1 << 53) - 1;

/// An integer in `±(2^53 − 1)`. `1.0` counts, as it does for every JSON
/// parser that reads numbers as doubles.
pub(crate) fn safe_int(value: &Value) -> Option<i64> {
    let n = match value.as_i64() {
        Some(n) => n,
        None => {
            let f = value.as_f64()?;
            if f.fract() != 0.0 || f.abs() > MAX_SAFE_INTEGER as f64 {
                return None;
            }
            f as i64
        }
    };
    (-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER)
        .contains(&n)
        .then_some(n)
}

/// A number equal to 1 (`protocolVersion`, `gateway.protocol`).
pub(crate) fn one(value: &Value) -> Option<()> {
    (value.as_f64() == Some(1.0)).then_some(())
}

/// A string whose length in UTF-16 code units is within `min..=max`.
pub(crate) fn string(value: &Value, min: usize, max: usize) -> Option<&str> {
    let s = value.as_str()?;
    (min..=max).contains(&utf16_len(s)).then_some(s)
}

pub(crate) fn one_of<'a>(value: &'a Value, allowed: &[&str]) -> Option<&'a str> {
    value.as_str().filter(|s| allowed.contains(s))
}

/// Runs `check` on `key` when present. Absent is fine; `null` is not.
pub(crate) fn optional<T>(
    object: &Map<String, Value>,
    key: &str,
    check: impl FnOnce(&Value) -> Option<T>,
) -> Option<Option<T>> {
    match object.get(key) {
        None => Some(None),
        Some(value) => check(value).map(Some),
    }
}
