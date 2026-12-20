//! Loopback WebSocket for other processes (`wrapper attach`, the gateway):
//! `ws://127.0.0.1:<port>/?token=<localToken>`. The owner's terminal never
//! goes through here.

use crate::frame::{Frames, Request, parse_request};
use futures_util::{SinkExt, StreamExt};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{
    ErrorResponse, Request as Upgrade, Response,
};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::protocol::frame::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::{WebSocketConfig, frame::coding::CloseCode};

/// Frames queued for one viewer. A viewer that falls this far behind is
/// closed with 4008 and gets a fresh replay when it reconnects.
pub(crate) const CLIENT_QUEUE: usize = 128;
/// An `input` of 65536 UTF-16 units, JSON-escaped, with room to spare.
const MAX_INBOUND: usize = 512 * 1024;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) const CLOSE_NORMAL: u16 = 1000;
pub(crate) const CLOSE_SESSION_ENDED: u16 = wrapper_protocol::CLOSE_SESSION_ENDED;
const CLOSE_TOO_SLOW: u16 = wrapper_protocol::CLOSE_TIMEOUT;

pub(crate) enum Event {
    Joined {
        client: u64,
        tx: mpsc::Sender<Message>,
    },
    Request {
        client: u64,
        request: Request,
    },
    Left {
        client: u64,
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
    let check = |req: &Upgrade, resp: Response| -> Result<Response, ErrorResponse> {
        if authorized(req.uri().query(), &token) {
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
    let (tx, mut rx) = mpsc::channel(CLIENT_QUEUE);
    if events.send(Event::Joined { client, tx }).await.is_err() {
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

fn authorized(query: Option<&str>, token: &str) -> bool {
    query
        .unwrap_or_default()
        .split('&')
        .filter_map(|pair| pair.strip_prefix("token="))
        .any(|presented| constant_time_eq(presented.as_bytes(), token.as_bytes()))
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
