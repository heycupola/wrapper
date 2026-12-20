//! Session frames (GATEWAY.md section 5.1) as the host sends and receives them.

use crate::size::Size;
use serde_json::{Value, json};
use wrapper_protocol::valid_frame;

/// Frames for one session. Output is the hot path, so its JSON is written
/// directly around a pre-encoded session id.
pub(crate) struct Frames {
    id: String,
    id_json: String,
}

impl Frames {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            id_json: Value::from(id).to_string(),
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn output(&self, data: &str) -> String {
        let data = serde_json::to_string(data).unwrap_or_default();
        let mut out = String::with_capacity(data.len() + self.id_json.len() + 64);
        out.push_str(r#"{"type":"output","sessionId":"#);
        out.push_str(&self.id_json);
        out.push_str(r#","data":"#);
        out.push_str(&data);
        out.push_str(r#","protocolVersion":1}"#);
        out
    }

    pub fn opened(&self, size: Size) -> String {
        self.frame(
            json!({ "type": "session.opened", "sessionId": self.id, "size": size.to_json() }),
        )
    }

    pub fn closed(&self, exit_code: Option<i32>) -> String {
        self.frame(json!({ "type": "session.closed", "sessionId": self.id, "exitCode": exit_code }))
    }

    pub fn error(&self, code: &str, message: &str) -> String {
        self.frame(
            json!({ "type": "error", "sessionId": self.id, "code": code, "message": message }),
        )
    }

    pub fn input(&self, data: &str) -> Value {
        self.value(json!({ "type": "input", "sessionId": self.id, "data": data }))
    }

    pub fn resize(&self, size: Size) -> Value {
        self.value(json!({ "type": "resize", "sessionId": self.id, "size": size.to_json() }))
    }

    pub fn detach(&self) -> Value {
        self.value(json!({ "type": "detach", "sessionId": self.id }))
    }

    fn value(&self, mut frame: Value) -> Value {
        frame["protocolVersion"] = 1.into();
        frame
    }

    fn frame(&self, frame: Value) -> String {
        self.value(frame).to_string()
    }
}

/// What a viewer may ask of the host.
#[derive(Debug, PartialEq)]
pub(crate) enum Request {
    Input(String),
    Resize(Size),
    Detach,
    /// Valid frames a viewer has no business sending.
    Ignored,
}

/// `Err((code, message))` is answered with an `error` frame.
pub(crate) fn parse_request(
    text: &str,
    session_id: &str,
) -> Result<Request, (&'static str, String)> {
    let bad = || {
        (
            "bad_message",
            "payload is not a valid wrapper message".to_owned(),
        )
    };
    let value: Value = serde_json::from_str(text).map_err(|_| bad())?;
    if !valid_frame(&value) {
        return Err(bad());
    }
    let Some(id) = value.get("sessionId").and_then(Value::as_str) else {
        return Ok(Request::Ignored);
    };
    if id != session_id {
        return Err(("wrong_session", format!("expected sessionId {session_id}")));
    }
    Ok(match value["type"].as_str() {
        Some("input") => Request::Input(value["data"].as_str().unwrap_or_default().to_owned()),
        Some("resize") => Size::from_json(&value["size"]).map_or(Request::Ignored, Request::Resize),
        Some("detach") => Request::Detach,
        _ => Request::Ignored,
    })
}

/// What a viewer acts on.
#[derive(Debug, PartialEq)]
pub(crate) enum Update {
    Opened(Size),
    Output(String),
    Closed(Option<i32>),
    Caps { can_input: bool },
    Ignored,
}

pub(crate) fn parse_update(mut value: Value) -> Update {
    if !valid_frame(&value) {
        return Update::Ignored;
    }
    match value["type"].as_str() {
        Some("session.opened") => {
            Size::from_json(&value["size"]).map_or(Update::Ignored, Update::Opened)
        }
        Some("output") => match value["data"].take() {
            Value::String(data) => Update::Output(data),
            _ => Update::Ignored,
        },
        Some("session.closed") => Update::Closed(
            value["exitCode"]
                .as_i64()
                .map(|n| i32::try_from(n).unwrap_or(1)),
        ),
        Some("viewer.caps") => Update::Caps {
            can_input: value["canInput"].as_bool().unwrap_or(false),
        },
        _ => Update::Ignored,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_frames_are_valid() {
        let f = Frames::new("4J8K2PQ7XYZA");
        let size = Size { cols: 80, rows: 24 };
        for text in [
            f.output("é\u{1b}[0m\"\\\n"),
            f.opened(size),
            f.closed(Some(3)),
            f.closed(None),
            f.error("internal", "x"),
        ] {
            let value: Value = serde_json::from_str(&text).unwrap();
            assert!(valid_frame(&value), "{text}");
            assert_eq!(value["protocolVersion"], 1);
        }
        for value in [f.input("ls\r"), f.resize(size), f.detach()] {
            assert!(valid_frame(&value), "{value}");
        }
        let out: Value = serde_json::from_str(&f.output("é\u{1b}")).unwrap();
        assert_eq!(parse_update(out), Update::Output("é\u{1b}".into()));
    }

    #[test]
    fn requests() {
        let id = "S1";
        assert_eq!(
            parse_request(r#"{"type":"input","sessionId":"S1","data":"ls"}"#, id),
            Ok(Request::Input("ls".into()))
        );
        assert_eq!(
            parse_request(
                r#"{"type":"resize","sessionId":"S1","size":{"cols":90,"rows":30},"protocolVersion":1}"#,
                id
            ),
            Ok(Request::Resize(Size { cols: 90, rows: 30 }))
        );
        assert_eq!(
            parse_request(r#"{"type":"detach","sessionId":"S1"}"#, id),
            Ok(Request::Detach)
        );
        assert_eq!(
            parse_request(r#"{"type":"output","sessionId":"S1","data":"x"}"#, id),
            Ok(Request::Ignored)
        );
        assert_eq!(parse_request("nope", id).unwrap_err().0, "bad_message");
        assert_eq!(
            parse_request(
                r#"{"type":"resize","sessionId":"S1","size":{"cols":0,"rows":3}}"#,
                id
            )
            .unwrap_err()
            .0,
            "bad_message"
        );
        assert_eq!(
            parse_request(
                r#"{"type":"input","sessionId":"S1","data":"x","protocolVersion":2}"#,
                id
            )
            .unwrap_err()
            .0,
            "bad_message"
        );
        assert_eq!(
            parse_request(r#"{"type":"input","sessionId":"S2","data":"x"}"#, id)
                .unwrap_err()
                .0,
            "wrong_session"
        );
    }

    #[test]
    fn updates() {
        assert_eq!(
            parse_update(json!({"type":"session.closed","sessionId":"S","exitCode":null})),
            Update::Closed(None)
        );
        assert_eq!(
            parse_update(
                json!({"type":"viewer.caps","sessionId":"S","peerId":"dev_x","canInput":true})
            ),
            Update::Caps { can_input: true }
        );
        assert_eq!(
            parse_update(
                json!({"type":"session.opened","sessionId":"S","size":{"cols":10,"rows":5}})
            ),
            Update::Opened(Size { cols: 10, rows: 5 })
        );
        assert_eq!(parse_update(json!({"type":"output"})), Update::Ignored);
    }
}
