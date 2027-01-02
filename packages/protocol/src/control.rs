use serde_json::{Map, Value};

use crate::check::{one, one_of, optional, safe_int, string};
use crate::text::{base64url_char, valid_name};
use crate::{
    ERROR_CODES, MAX_ADDRESSES, MAX_CHOICE_LABEL, MAX_CHOICES, MAX_PUSH_TOKEN, MAX_QUESTION_TEXT,
    PROTOCOL_VERSION, PUSH_SERVICES, canonical_address,
};

type Object = Map<String, Value>;

const ROLES: &[&str] = &["owner", "viewer"];
const ACCESS: &[&str] = &["rw", "view"];
const MAX_SESSIONS: usize = 1024;
const MAX_ERROR_MESSAGE: usize = 1024;

/// Validates a control message (section 4) in either direction and returns it
/// with unknown fields removed and addresses in canonical form. `None` means
/// the message is not a valid control message: answer `bad_request` when it
/// has a string `t` and no string `type`, otherwise it is a protocol error.
///
/// Direction is the caller's concern: a gateway refuses `t` values that only
/// a gateway sends, and a device the reverse.
pub fn parse_control(value: &Value) -> Option<Value> {
    let input = value.as_object()?;
    let t = input.get("t")?.as_str()?;
    if input.get("type").is_some_and(Value::is_string) {
        return None;
    }
    let mut message = Fields::new(input);
    message.out.insert("t".to_owned(), t.into());
    message.optional("id", |v| message_id(v).map(Value::from))?;
    match t {
        "pair" => {
            message.required("code", |v| text(v, 1, 32))?;
            message.required("device", device)?;
        }
        "auth" => {
            message.required("deviceId", device_id)?;
            message.required("token", token)?;
        }
        "sessions.list" | "sessions.watch" | "sessions.unwatch" | "ping" | "pong" => {}
        "session.open" => {
            message.required("sessionId", session_id)?;
            message.optional("screen", screen)?;
        }
        "session.answer" => {
            message.required("sessionId", session_id)?;
            message.required("question", session_id)?;
            message.required("choice", choice_index)?;
        }
        "session.answered" => message.required("sessionId", session_id)?,
        "paired" => {
            message.required("deviceId", device_id)?;
            message.required("token", token)?;
            message.required("role", |v| one_of(v, ROLES).map(Value::from))?;
            message.required("gateway", gateway)?;
            message.required("addresses", addresses)?;
        }
        "ready" => {
            message.required("role", |v| one_of(v, ROLES).map(Value::from))?;
            message.required("gateway", gateway)?;
            message.required("addresses", addresses)?;
        }
        "sessions" => message.required("sessions", sessions)?,
        "session.ready" => {
            message.required("sessionId", session_id)?;
            message.required("access", access)?;
            message.optional("screen", |v| v.as_bool().map(Value::from))?;
        }
        "addresses" => message.required("addresses", addresses)?,
        "push.set" => message.optional("push", push)?,
        "push.ok" => {}
        "error" => {
            message.required("code", |v| one_of(v, &ERROR_CODES).map(Value::from))?;
            message.required("message", |v| text(v, 0, MAX_ERROR_MESSAGE))?;
        }
        _ => return None,
    }
    Some(Value::Object(message.out))
}

/// Copies checked fields, in schema order, into a fresh object.
struct Fields<'a> {
    input: &'a Object,
    out: Object,
}

impl<'a> Fields<'a> {
    fn new(input: &'a Object) -> Self {
        Fields {
            input,
            out: Object::new(),
        }
    }

    fn of(value: &'a Value) -> Option<Self> {
        value.as_object().map(Fields::new)
    }

    fn required(&mut self, key: &str, check: impl FnOnce(&Value) -> Option<Value>) -> Option<()> {
        let value = check(self.input.get(key)?)?;
        self.out.insert(key.to_owned(), value);
        Some(())
    }

    fn optional(&mut self, key: &str, check: impl FnOnce(&Value) -> Option<Value>) -> Option<()> {
        if let Some(value) = optional(self.input, key, check)? {
            self.out.insert(key.to_owned(), value);
        }
        Some(())
    }

    fn done(self) -> Option<Value> {
        Some(Value::Object(self.out))
    }
}

/// An integer from 0 to 2^53 − 1, echoed by direct replies.
fn message_id(value: &Value) -> Option<u64> {
    safe_int(value).and_then(|n| u64::try_from(n).ok())
}

fn text(value: &Value, min: usize, max: usize) -> Option<Value> {
    string(value, min, max).map(Value::from)
}

fn matching(value: &Value, rule: fn(&str) -> bool) -> Option<Value> {
    value.as_str().filter(|s| rule(s)).map(Value::from)
}

fn prefixed_id(s: &str, prefix: &str) -> bool {
    s.strip_prefix(prefix)
        .is_some_and(|rest| rest.len() == 12 && rest.bytes().all(base64url_char))
}

fn device_id(value: &Value) -> Option<Value> {
    matching(value, |s| prefixed_id(s, "dev_"))
}

/// 32 bytes as canonical base64url: the last of 43 characters carries 2 zero bits.
fn token(value: &Value) -> Option<Value> {
    matching(value, |s| {
        let bytes = s.as_bytes();
        bytes.len() == 43
            && bytes[..42].iter().all(|&b| base64url_char(b))
            && b"AEIMQUYcgkosw048".contains(&bytes[42])
    })
}

fn platform(s: &str) -> bool {
    let bytes = s.as_bytes();
    (1..=16).contains(&bytes.len())
        && bytes[0].is_ascii_lowercase()
        && bytes[1..]
            .iter()
            .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn name(value: &Value) -> Option<Value> {
    matching(value, valid_name)
}

fn session_id(value: &Value) -> Option<Value> {
    text(value, 1, 64)
}

fn choice_index(value: &Value) -> Option<Value> {
    message_id(value)
        .filter(|&n| n < MAX_CHOICES as u64)
        .map(Value::from)
}

fn access(value: &Value) -> Option<Value> {
    one_of(value, ACCESS).map(Value::from)
}

fn size(value: &Value) -> Option<Value> {
    let mut size = Fields::of(value)?;
    for key in ["cols", "rows"] {
        size.required(key, |v| message_id(v).filter(|&n| n > 0).map(Value::from))?;
    }
    size.done()
}

fn screen(value: &Value) -> Option<Value> {
    let mut screen = Fields::of(value)?;
    screen.required("seq", |v| message_id(v).map(Value::from))?;
    screen.optional("size", size)?;
    screen.done()
}

/// Where a device wants its notifications (section 4.5). The token is the
/// notification service's own, so only its length and alphabet are checked.
fn push(value: &Value) -> Option<Value> {
    let mut push = Fields::of(value)?;
    push.required("service", |v| one_of(v, &PUSH_SERVICES).map(Value::from))?;
    push.required("token", |v| {
        matching(v, |s| {
            (1..=MAX_PUSH_TOKEN).contains(&s.len())
                && s.bytes()
                    .all(|b| base64url_char(b) || b == b':' || b == b'.')
        })
    })?;
    push.required("key", token)?;
    push.optional("sandbox", |v| v.as_bool().map(Value::from))?;
    push.done()
}

fn device(value: &Value) -> Option<Value> {
    let mut device = Fields::of(value)?;
    device.required("name", name)?;
    device.required("platform", |v| matching(v, platform))?;
    device.optional("app", |v| text(v, 1, 32))?;
    device.done()
}

fn gateway(value: &Value) -> Option<Value> {
    let mut gateway = Fields::of(value)?;
    gateway.required("id", |v| matching(v, |s| prefixed_id(s, "gw_")))?;
    gateway.required("name", name)?;
    gateway.required("version", |v| text(v, 1, 32))?;
    gateway.required("protocol", |v| one(v).map(|()| PROTOCOL_VERSION.into()))?;
    gateway.done()
}

/// Up to six canonicalized addresses. Only pairing URIs remove duplicates.
fn addresses(value: &Value) -> Option<Value> {
    let list = value
        .as_array()
        .filter(|list| list.len() <= MAX_ADDRESSES)?;
    list.iter()
        .map(|v| canonical_address(v.as_str()?).ok().map(Value::from))
        .collect()
}

fn sessions(value: &Value) -> Option<Value> {
    let list = value.as_array().filter(|list| list.len() <= MAX_SESSIONS)?;
    list.iter().map(session).collect()
}

fn session(value: &Value) -> Option<Value> {
    let mut session = Fields::of(value)?;
    session.required("id", session_id)?;
    session.required("title", |v| text(v, 0, 256))?;
    session.required("shell", |v| text(v, 0, 1024))?;
    session.required("cwd", |v| text(v, 0, 4096))?;
    session.required("createdAt", |v| text(v, 0, 64))?;
    session.required("access", access)?;
    session.optional("waiting", |v| v.as_bool().map(Value::from))?;
    session.optional("wait", wait)?;
    session.done()
}

/// What a session waits for. Later versions may know more kinds and roles.
fn wait(value: &Value) -> Option<Value> {
    let mut wait = Fields::of(value)?;
    wait.required("since", |v| text(v, 1, 64))?;
    wait.optional("kind", |v| text(v, 1, 32))?;
    wait.optional("agent", |v| text(v, 1, 64))?;
    wait.optional("question", question)?;
    wait.done()
}

fn question(value: &Value) -> Option<Value> {
    let mut question = Fields::of(value)?;
    question.optional("id", session_id)?;
    question.required("text", |v| text(v, 0, MAX_QUESTION_TEXT))?;
    question.optional("command", |v| text(v, 0, MAX_QUESTION_TEXT))?;
    question.required("complete", |v| v.as_bool().map(Value::from))?;
    question.optional("choices", |v| {
        let list = v.as_array().filter(|list| list.len() <= MAX_CHOICES)?;
        list.iter().map(choice).collect()
    })?;
    question.done()
}

fn choice(value: &Value) -> Option<Value> {
    let mut choice = Fields::of(value)?;
    choice.required("label", |v| text(v, 0, MAX_CHOICE_LABEL))?;
    choice.required("role", |v| text(v, 1, 32))?;
    choice.optional("terminal", |v| v.as_bool().map(Value::from))?;
    choice.done()
}
