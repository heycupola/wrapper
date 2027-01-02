//! An answer on its way to the session host (section 4.6). The host checks it
//! against the screen; the gateway only decides who may send one.

use futures_util::StreamExt;
use serde_json::Value;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_tungstenite::{WebSocketStream, tungstenite as ts};
use wrapper_state::SessionRecord;

use crate::util::encode_component;

/// The session host's answer to `?answer=<question>`.
const ANSWER_HEADER: &str = "x-wrapper-answer";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    /// The keys went to the program.
    Typed,
    /// The question is gone. Nothing was typed.
    Stale,
    /// The host was never asked. Nothing was typed.
    Unreachable,
    /// The host was asked and did not say what it did.
    Unknown,
}

pub(crate) async fn send(
    record: SessionRecord,
    question: String,
    choice: u64,
    wait: Duration,
) -> Answer {
    let url = format!(
        "ws://127.0.0.1:{}/?token={}&answer={}&choice={choice}",
        record.port,
        encode_component(&record.local_token),
        encode_component(&question),
    );
    // Once the request has left, silence no longer means that nothing happened.
    let connect = TcpStream::connect(("127.0.0.1", record.port));
    let Ok(Ok(stream)) = tokio::time::timeout(wait, connect).await else {
        return Answer::Unreachable;
    };
    let asked = async {
        let (mut ws, response) = match tokio_tungstenite::client_async(url, stream).await {
            Ok(connected) => connected,
            Err(ts::Error::Http(_)) => return Answer::Unreachable,
            Err(_) => return Answer::Unknown,
        };
        if !response.headers().contains_key(ANSWER_HEADER) {
            // A host from before answers took this for a viewer.
            return Answer::Unreachable;
        }
        verdict(&mut ws).await
    };
    tokio::time::timeout(wait, asked)
        .await
        .unwrap_or(Answer::Unknown)
}

async fn verdict(ws: &mut WebSocketStream<TcpStream>) -> Answer {
    while let Some(Ok(message)) = ws.next().await {
        let ts::Message::Text(text) = message else {
            continue;
        };
        let value: Value = serde_json::from_str(&text).unwrap_or_default();
        return match value["answered"].as_bool() {
            Some(true) => Answer::Typed,
            Some(false) => Answer::Stale,
            None => Answer::Unknown,
        };
    }
    Answer::Unknown
}
