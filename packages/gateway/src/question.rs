//! What a program asks (GATEWAY.md section 4.2). The registry on disk holds
//! only an id. The question itself is in the memory of the session's host.

use futures_util::StreamExt;
use serde_json::{Value, json};
use std::time::Duration;
use tokio_tungstenite::tungstenite::{Message, protocol::WebSocketConfig};
use wrapper_protocol::{MAX_CHOICE_LABEL, MAX_CHOICES, MAX_QUESTION_TEXT};
use wrapper_state::SessionRecord;

use crate::util::{clip_utf16, encode_component};

const TIMEOUT: Duration = Duration::from_secs(1);
const MAX_FRAME: usize = 256 * 1024;

/// Asks the host. `None` when the question is no longer `id`, or when the
/// host does not answer in time.
pub async fn fetch(record: &SessionRecord, id: &str) -> Option<Value> {
    let url = format!(
        "ws://127.0.0.1:{}/?token={}&question=1",
        record.port,
        encode_component(&record.local_token)
    );
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME))
        .max_frame_size(Some(MAX_FRAME));
    let answer = tokio::time::timeout(TIMEOUT, async {
        let connect = tokio_tungstenite::connect_async_with_config(url, Some(config), true);
        let (mut host, _) = connect.await.ok()?;
        match host.next().await?.ok()? {
            Message::Text(text) => serde_json::from_str::<Value>(&text).ok(),
            _ => None,
        }
    });
    checked(&answer.await.ok()??).filter(|question| question["id"] == id)
}

/// The fields that devices know, no longer than they have to expect.
fn checked(answer: &Value) -> Option<Value> {
    let full = answer["text"].as_str()?;
    let text = clip_utf16(full, MAX_QUESTION_TEXT);
    let mut complete = answer["complete"] == true && text == full;
    let choices = answer["choices"].as_array()?;
    let known = choices.iter().take(MAX_CHOICES).map(|choice| {
        let mut known = json!({
            "label": clip_utf16(choice["label"].as_str()?, MAX_CHOICE_LABEL),
            "role": choice["role"].as_str()?,
        });
        if choice["terminal"] == true {
            known["terminal"] = true.into();
        }
        Some(known)
    });
    let mut question = json!({
        "id": clip_utf16(answer["id"].as_str()?, 64),
        "text": text,
        "choices": known.collect::<Option<Vec<_>>>()?,
    });
    if let Some(full) = answer["command"].as_str() {
        let command = clip_utf16(full, MAX_QUESTION_TEXT);
        complete &= command == full;
        question["command"] = command.into();
    }
    question["complete"] = complete.into();
    Some(question)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_command_is_not_complete() {
        let mut answer = json!({
            "id": "Q1", "text": "Do you want to proceed?", "command": "npm test", "complete": true,
            "choices": [{ "label": "Yes", "role": "allow" }], "more": 1,
        });
        let question = checked(&answer).unwrap();
        assert_eq!(question["complete"], true);
        assert!(question.get("more").is_none());
        answer["command"] = "x".repeat(MAX_QUESTION_TEXT + 1).into();
        let question = checked(&answer).unwrap();
        assert_eq!(question["complete"], false);
        assert_eq!(
            question["command"].as_str().unwrap().len(),
            MAX_QUESTION_TEXT
        );
        assert_eq!(checked(&json!({})), None);
    }
}
