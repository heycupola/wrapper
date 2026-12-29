use serde_json::{Map, Value};

use crate::check::{one, one_of, optional, safe_int, string};
use crate::{MAX_HISTORY_LINES, MAX_TERMINAL_DATA};

const MAX_ERROR_MESSAGE: usize = 1024;

/// Whether `value` is a session frame (section 5.1): the session host's
/// loopback protocol, also carried inside gateway channels. Unknown fields are
/// allowed. `attach` and `signal` are legacy frames from the relay era; they
/// are accepted so old peers parse, and nothing here implements WebRTC.
pub fn valid_frame(value: &Value) -> bool {
    check(value).is_some()
}

fn check(value: &Value) -> Option<()> {
    let frame = value.as_object()?;
    optional(frame, "protocolVersion", one)?;
    let field = |key: &str| frame.get(key);
    let kind = frame.get("type")?.as_str()?;
    if kind == "error" {
        optional(frame, "sessionId", session_id)?;
        one_of(
            field("code")?,
            &["bad_message", "wrong_session", "internal"],
        )?;
        string(field("message")?, 0, MAX_ERROR_MESSAGE)?;
        return Some(());
    }
    session_id(field("sessionId")?)?;
    match kind {
        "attach" => {}
        "detach" => peer(frame, "from")?,
        "input" => {
            data(field("data")?)?;
            peer(frame, "from")?;
            optional(frame, "n", positive)?;
        }
        "resize" => {
            size(field("size")?)?;
            peer(frame, "from")?;
        }
        "session.opened" => size(field("size")?)?,
        "session.closed" => {
            let code = field("exitCode")?;
            if !code.is_null() {
                safe_int(code)?;
            }
        }
        "output" => {
            data(field("data")?)?;
            peer(frame, "to")?;
        }
        "signal" => {
            string(field("to")?, 1, 128)?;
            string(field("from")?, 1, 128)?;
            one_of(field("kind")?, &["offer", "answer", "ice", "bye"])?;
            data(field("data")?)?;
        }
        "viewer.caps" => {
            string(field("peerId")?, 1, 128)?;
            field("canInput")?.as_bool()?;
            optional(frame, "isOwner", Value::as_bool)?;
        }
        "screen" => {
            positive(field("seq")?)?;
            for key in ["base", "top", "scrolled", "first", "input"] {
                count(field(key)?)?;
            }
            size(field("size")?)?;
            field("echo")?.as_bool()?;
            field("last")?.as_bool()?;
            data(field("data")?)?;
        }
        "screen.ack" => count(field("seq")?).map(drop)?,
        "screen.history" => {
            count(field("before")?)?;
            count(field("count")?).filter(|n| (1..=MAX_HISTORY_LINES).contains(n))?;
        }
        "screen.lines" => {
            count(field("from")?)?;
            count(field("count")?)?;
            data(field("data")?)?;
            field("last")?.as_bool()?;
        }
        _ => return None,
    }
    Some(())
}

fn count(value: &Value) -> Option<u64> {
    safe_int(value).and_then(|n| u64::try_from(n).ok())
}

fn positive(value: &Value) -> Option<u64> {
    count(value).filter(|&n| n > 0)
}

fn session_id(value: &Value) -> Option<()> {
    string(value, 1, 64).map(drop)
}

fn data(value: &Value) -> Option<()> {
    string(value, 0, MAX_TERMINAL_DATA).map(drop)
}

fn peer(frame: &Map<String, Value>, key: &str) -> Option<()> {
    optional(frame, key, |v| string(v, 1, 128).map(drop)).map(drop)
}

fn size(value: &Value) -> Option<()> {
    let size = value.as_object()?;
    for key in ["cols", "rows"] {
        safe_int(size.get(key)?).filter(|&n| n > 0)?;
    }
    Some(())
}
