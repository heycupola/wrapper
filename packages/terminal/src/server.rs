//! Loopback WebSocket for other processes (`wrapper attach`, the gateway):
//! `ws://127.0.0.1:<port>/?token=<localToken>`. The owner's terminal never
//! goes through here.

use crate::answer::Verdict;
use crate::frame::{Frames, Request, parse_request};
use crate::size::Size;
use futures_util::{SinkExt, StreamExt};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{
    ErrorResponse, Request as Upgrade, Response,
};
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode};
use tokio_tungstenite::tungstenite::protocol::frame::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::{WebSocketConfig, frame::coding::CloseCode};

/// Frames queued for one viewer. A viewer that falls this far behind is
/// closed with 4008 and gets a fresh replay when it reconnects.
pub(crate) const CLIENT_QUEUE: usize = 128;
/// An `input` of 65536 UTF-16 units, JSON-escaped, with room to spare.
const MAX_INBOUND: usize = 512 * 1024;
/// Answers `?screen=<seq>`: older hosts ignore the question.
pub const SCREEN_HEADER: &str = "x-wrapper-screen";
/// Answers `?answer=<question>&choice=<index>`.
pub const ANSWER_HEADER: &str = "x-wrapper-answer";
/// How often an answer is tried again while the program draws, and how long
/// it waits in between. A program may hold a drawing back for 150 ms.
const DRAWING_TRIES: usize = 12;
const DRAWING_WAIT: Duration = Duration::from_millis(25);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) const CLOSE_NORMAL: u16 = 1000;
pub(crate) const CLOSE_SESSION_ENDED: u16 = wrapper_protocol::CLOSE_SESSION_ENDED;
const CLOSE_TOO_SLOW: u16 = wrapper_protocol::CLOSE_TIMEOUT;

pub(crate) enum Event {
    Joined {
        client: u64,
        tx: mpsc::Sender<Message>,
        /// The screen it shows already (0 for none), when it asks for a
        /// synchronized screen instead of the raw stream.
        screen: Option<(u64, Option<Size>)>,
    },
    Request {
        client: u64,
        request: Request,
    },
    Left {
        client: u64,
    },
    /// A device answers a question (GATEWAY.md section 4.6).
    Answer {
        question: String,
        choice: usize,
        reply: oneshot::Sender<Verdict>,
    },
    /// `?question=1` asks what the program asks, and gets one message.
    Question {
        reply: oneshot::Sender<serde_json::Value>,
    },
}

pub(crate) fn config() -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(MAX_INBOUND))
        .max_frame_size(Some(MAX_INBOUND))
}

pub(crate) fn close(code: u16, reason: &'static str) -> Message {
    Message::Close(Some(CloseFrame {
        code: CloseCode::from(code),
        reason: reason.into(),
    }))
}

pub(crate) async fn serve(
    listener: TcpListener,
    token: String,
    frames: Arc<Frames>,
    events: mpsc::Sender<Event>,
) {
    let token: Arc<str> = token.into();
    let mut next = 0u64;
    while let Ok((stream, _)) = listener.accept().await {
        let _ = stream.set_nodelay(true);
        next += 1;
        tokio::spawn(client(
            stream,
            next,
            token.clone(),
            frames.clone(),
            events.clone(),
        ));
    }
}

async fn client(
    stream: TcpStream,
    client: u64,
    token: Arc<str>,
    frames: Arc<Frames>,
    events: mpsc::Sender<Event>,
) {
    let mut screen = None;
    let mut answer = None;
    let mut question = false;
    let check = |req: &Upgrade, mut resp: Response| -> Result<Response, ErrorResponse> {
        if authorized(req.uri().query(), &token) {
            if let Some(question) = parameter(req.uri().query(), "answer") {
                let choice = parameter(req.uri().query(), "choice");
                let choice = choice.and_then(|c| c.parse().ok()).unwrap_or(usize::MAX);
                answer = Some((question.to_owned(), choice));
                resp.headers_mut()
                    .insert(ANSWER_HEADER, HeaderValue::from_static("1"));
                return Ok(resp);
            }
            question = parameter(req.uri().query(), "question") == Some("1");
            let number = |key| parameter(req.uri().query(), key)?.parse::<u64>().ok();
            let size = number("cols").zip(number("rows"));
            let size = size.map(|(cols, rows)| Size::clamped(cols, rows));
            screen = number("screen").map(|seq| (seq, size));
            if screen.is_some() {
                resp.headers_mut()
                    .insert(SCREEN_HEADER, HeaderValue::from_static("1"));
            }
            return Ok(resp);
        }
        let mut denied = ErrorResponse::new(Some("Unauthorized".into()));
        *denied.status_mut() = StatusCode::UNAUTHORIZED;
        Err(denied)
    };
    let upgrade = tokio_tungstenite::accept_hdr_async_with_config(stream, check, Some(config()));
    let Ok(Ok(ws)) = tokio::time::timeout(HANDSHAKE_TIMEOUT, upgrade).await else {
        return;
    };
    if let Some((question, choice)) = answer {
        return answered(ws, question, choice, &events).await;
    }
    if question {
        return tell_question(ws, events).await;
    }
    let (tx, mut rx) = mpsc::channel(CLIENT_QUEUE);
    if events
        .send(Event::Joined { client, tx, screen })
        .await
        .is_err()
    {
        return;
    }
    let (mut sink, mut incoming) = ws.split();
    loop {
        tokio::select! {
            out = rx.recv() => {
                let message = out.unwrap_or_else(|| close(CLOSE_TOO_SLOW, "viewer too slow"));
                let last = matches!(message, Message::Close(_));
                if sink.send(message).await.is_err() || last {
                    break;
                }
            }
            msg = incoming.next() => {
                let text = match msg {
                    Some(Ok(Message::Text(text))) => text.to_string(),
                    Some(Ok(Message::Binary(bytes))) => {
                        String::from_utf8(bytes.into()).unwrap_or_default()
                    }
                    Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_))) => continue,
                    Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                };
                match parse_request(&text, frames.id()) {
                    Ok(Request::Ignored) => {}
                    Ok(request) => {
                        if events.send(Event::Request { client, request }).await.is_err() {
                            break;
                        }
                    }
                    Err((code, message)) => {
                        if sink.send(Message::text(frames.error(code, &message))).await.is_err() {
                            break;
                        }
                    }
                }
            }
        }
    }
    let _ = sink.close().await;
    let _ = events.send(Event::Left { client }).await;
}

async fn answered(
    mut ws: WebSocketStream<TcpStream>,
    question: String,
    choice: usize,
    events: &mpsc::Sender<Event>,
) {
    let mut verdict = Verdict::Drawing;
    for _ in 0..DRAWING_TRIES {
        let (reply, answer) = oneshot::channel();
        let event = Event::Answer {
            question: question.clone(),
            choice,
            reply,
        };
        if events.send(event).await.is_err() {
            return;
        }
        match answer.await {
            Ok(answer) => verdict = answer,
            Err(_) => return,
        }
        if verdict != Verdict::Drawing {
            break;
        }
        tokio::time::sleep(DRAWING_WAIT).await;
    }
    let message = format!(r#"{{"answered":{}}}"#, verdict == Verdict::Typed);
    let _ = ws.send(Message::text(message)).await;
    let _ = ws.close(None).await;
}

async fn tell_question(mut ws: WebSocketStream<TcpStream>, events: mpsc::Sender<Event>) {
    let (reply, question) = oneshot::channel();
    if events.send(Event::Question { reply }).await.is_ok()
        && let Ok(question) = question.await
    {
        let _ = ws.send(Message::text(question.to_string())).await;
        let _ = ws.close(None).await;
    }
}

fn parameter<'a>(query: Option<&'a str>, key: &str) -> Option<&'a str> {
    let mut pairs = query?.split('&').filter_map(|pair| pair.split_once('='));
    pairs.find(|(k, _)| *k == key).map(|(_, value)| value)
}

fn authorized(query: Option<&str>, token: &str) -> bool {
    parameter(query, "token")
        .is_some_and(|presented| constant_time_eq(presented.as_bytes(), token.as_bytes()))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_must_match_exactly() {
        assert!(authorized(Some("token=abc"), "abc"));
        assert!(authorized(Some("x=1&token=abc"), "abc"));
        assert!(!authorized(Some("token=abd"), "abc"));
        assert!(!authorized(Some("token=ab"), "abc"));
        assert!(!authorized(Some("token="), "abc"));
        assert!(!authorized(None, "abc"));
    }
}
