//! The public listener (section 2) and one `/v1/channel` per device
//! (sections 3 to 5). Everything a device sends is untrusted, including
//! traffic that arrives from 127.0.0.1 through a tunnel: nothing here looks at
//! the remote address.

use axum::extract::ws::{self as ax, WebSocketUpgrade};
use axum::extract::{FromRequestParts, Request, State};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::StreamExt;
use futures_util::stream::SplitStream;
use serde_json::{Map, Value, json};
use std::future::{Future, pending};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until};
use tokio_tungstenite::tungstenite as ts;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use wrapper_protocol::{
    CHANNEL_PATH, CLOSE_PROTOCOL_ERROR, CLOSE_SESSION_ENDED, CLOSE_SHUTTING_DOWN, CLOSE_TIMEOUT,
    CLOSE_UNAUTHORIZED, MAX_FRAGMENT, MAX_MESSAGE, Transport, parse_control, respond, valid_frame,
};

use crate::answer::{self, Answer};
use crate::api::Role;
use crate::gateway::{BoxFuture, Cmd, Shared, access};
use crate::outbox::Outbox;
use crate::util::encode_component;

/// Largest binary message a device may send: flags + fragment + tag.
const MAX_WIRE: usize = 1 + MAX_FRAGMENT + 16;
/// Frames from the session host are trusted more, but still bounded.
const MAX_HOST_FRAME: usize = 1 << 20;
const DEVICE_SENDS: [&str; 10] = [
    "pair",
    "auth",
    "sessions.list",
    "sessions.watch",
    "sessions.unwatch",
    "session.open",
    "session.answer",
    "push.set",
    "ping",
    "pong",
];
const HOST_SENDS: [&str; 6] = [
    "session.opened",
    "output",
    "screen",
    "screen.lines",
    "error",
    "session.closed",
];
/// The session host's answer to `?screen=<seq>`.
const SCREEN_HEADER: &str = "x-wrapper-screen";

type Host = WebSocketStream<MaybeTlsStream<TcpStream>>;
/// The connection, and whether the host sends a synchronized screen on it.
type Connecting = BoxFuture<Option<(Host, bool)>>;

pub(crate) async fn public(State(shared): State<Arc<Shared>>, req: Request) -> Response {
    if req.method() != Method::GET {
        return (StatusCode::NOT_FOUND, "Not found").into_response();
    }
    match req.uri().path() {
        "/healthz" => {
            axum::Json(json!({ "ok": true, "service": "wrapper-gateway" })).into_response()
        }
        CHANNEL_PATH => upgrade(shared, req).await,
        _ => (StatusCode::NOT_FOUND, "Not found").into_response(),
    }
}

async fn upgrade(shared: Arc<Shared>, req: Request) -> Response {
    let (mut parts, _) = req.into_parts();
    let Ok(ws) = WebSocketUpgrade::from_request_parts(&mut parts, &shared).await else {
        return (StatusCode::UPGRADE_REQUIRED, "Expected WebSocket upgrade").into_response();
    };
    let Some((id, cmds)) = shared.register_channel() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "Busy").into_response();
    };
    // Unregisters even when the upgrade never completes.
    let guard = Registration { shared, id };
    ws.max_message_size(MAX_WIRE)
        .max_frame_size(MAX_WIRE)
        .on_upgrade(move |socket| run(guard, socket, cmds))
}

struct Registration {
    shared: Arc<Shared>,
    id: u64,
}

impl Drop for Registration {
    fn drop(&mut self) {
        self.shared.unregister_channel(self.id);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    Handshake,
    Opening,
    Ready,
    Attached,
    Closed,
}

struct Channel {
    shared: Arc<Shared>,
    id: u64,
    out: Outbox<ax::Message>,
    transport: Option<Transport>,
    phase: Phase,
    deadline: Instant,
    last_rx: Instant,
    pinged: bool,
    device: Option<(String, Role)>,
    watching: bool,
    /// The one session this channel may carry, once `session.open` succeeded.
    session: Option<String>,
    open_id: Option<u64>,
    can_input: bool,
    session_used: bool,
    host_out: Option<Outbox<ts::Message>>,
    /// An answer on its way to a session host.
    answering: Option<BoxFuture<Answered>>,
}

/// The message it answers, the session, and what became of it.
type Answered = (Option<u64>, String, Answer);

async fn run(reg: Registration, socket: ax::WebSocket, mut cmds: mpsc::UnboundedReceiver<Cmd>) {
    let shared = reg.shared.clone();
    let tuning = &shared.cfg.tuning;
    let (sink, mut stream) = socket.split();
    let now = Instant::now();
    let mut ch = Channel {
        out: Outbox::spawn(sink, tuning.device_buffer),
        shared: shared.clone(),
        id: reg.id,
        transport: None,
        phase: Phase::Handshake,
        deadline: now + tuning.handshake_timeout,
        last_rx: now,
        pinged: false,
        device: None,
        watching: false,
        session: None,
        open_id: None,
        can_input: false,
        session_used: false,
        host_out: None,
        answering: None,
    };
    let mut shutdown = shared.shutdown.subscribe();
    let mut connecting: Option<Connecting> = None;
    let mut host: Option<SplitStream<Host>> = None;
    if *shutdown.borrow_and_update() {
        ch.close(CLOSE_SHUTTING_DOWN);
    }
    while ch.phase != Phase::Closed {
        let timer = ch.timer();
        tokio::select! {
            biased;
            _ = shutdown.changed() => ch.close(CLOSE_SHUTTING_DOWN),
            Some(cmd) = cmds.recv() => ch.command(cmd),
            message = stream.next() => match message {
                Some(Ok(message)) => {
                    ch.last_rx = Instant::now();
                    ch.pinged = false;
                    if let Some(open) = ch.receive(message) {
                        connecting = Some(open);
                    }
                }
                // Oversized or malformed WebSocket traffic.
                Some(Err(_)) => ch.close(CLOSE_PROTOCOL_ERROR),
                None => ch.phase = Phase::Closed,
            },
            connected = poll(&mut connecting) => {
                connecting = None;
                if let Some(stream) = ch.connected(connected) {
                    host = Some(stream);
                }
            }
            (id, session, answer) = poll(&mut ch.answering) => {
                ch.answering = None;
                ch.answered(id, &session, answer);
            }
            frame = next(&mut host) => ch.host_frame(frame),
            _ = ch.out.stopped() => ch.phase = Phase::Closed,
            _ = sleep_until(timer) => ch.timeout(),
        }
    }
    if let Some(out) = ch.host_out.take() {
        out.close(1000);
        out.finish(Duration::from_millis(500)).await;
    }
    drop(host);
    ch.out.finish(Duration::from_secs(2)).await;
    drop(stream);
    drop(reg);
}

async fn poll<F: Future + Unpin>(future: &mut Option<F>) -> F::Output {
    match future {
        Some(f) => f.await,
        None => pending().await,
    }
}

async fn next(host: &mut Option<SplitStream<Host>>) -> Option<Result<ts::Message, ts::Error>> {
    match host {
        Some(stream) => stream.next().await,
        None => pending().await,
    }
}

fn with_id(t: &str, id: Option<u64>, fields: Value) -> Value {
    let mut out = Map::new();
    out.insert("t".into(), t.into());
    if let Some(id) = id {
        out.insert("id".into(), id.into());
    }
    if let Value::Object(fields) = fields {
        out.extend(fields);
    }
    Value::Object(out)
}

/// The `id` of a message, if it is a valid one (an integer from 0 to 2^53 − 1).
fn message_id(value: &Value) -> Option<u64> {
    value["id"].as_u64().filter(|&n| n < 1 << 53)
}

/// One session frame as logical messages within `MAX_MESSAGE`. Only `output`
/// can be too large; it is halved on a character boundary until it fits.
pub(crate) fn split_frame(frame: Value, max: usize) -> Vec<Value> {
    if serde_json::to_vec(&frame).map_or(usize::MAX, |b| b.len()) <= max {
        return vec![frame];
    }
    let data = match (frame["type"].as_str(), frame["data"].as_str()) {
        (Some("output"), Some(data)) if data.chars().nth(1).is_some() => data,
        _ => return Vec::new(),
    };
    let mut mid = data.len() / 2;
    while !data.is_char_boundary(mid) {
        mid += 1;
    }
    let mut parts = Vec::new();
    for half in [&data[..mid], &data[mid..]] {
        let mut part = frame.clone();
        part["data"] = half.into();
        parts.extend(split_frame(part, max));
    }
    parts
}

impl Channel {
    fn timer(&self) -> Instant {
        let t = &self.shared.cfg.tuning;
        match self.phase {
            Phase::Handshake | Phase::Opening => self.deadline,
            _ if self.pinged => self.last_rx + t.dead_after,
            _ => self.last_rx + t.ping_after,
        }
    }

    fn timeout(&mut self) {
        let t = &self.shared.cfg.tuning;
        match self.phase {
            Phase::Handshake => self.close(CLOSE_PROTOCOL_ERROR),
            Phase::Opening => self.close(CLOSE_TIMEOUT),
            _ if Instant::now() >= self.last_rx + t.dead_after => self.close(CLOSE_TIMEOUT),
            _ => {
                self.pinged = true;
                self.push(ax::Message::Ping(Vec::new().into()));
            }
        }
    }

    fn close(&mut self, code: u16) {
        if self.phase != Phase::Closed {
            self.phase = Phase::Closed;
            self.out.close(code);
        }
    }

    /// Too slow: close without waiting for the queue to drain.
    fn abort(&mut self, code: u16) {
        if self.phase != Phase::Closed {
            self.phase = Phase::Closed;
            self.out.abort(code);
        }
    }

    fn push(&mut self, message: ax::Message) {
        if !self.out.push(message) {
            self.abort(CLOSE_TIMEOUT);
        }
    }

    fn send(&mut self, value: &Value) {
        if self.phase == Phase::Closed {
            return;
        }
        let Some(transport) = self.transport.as_mut() else {
            return;
        };
        match transport.encode(value) {
            Ok(fragments) => {
                for fragment in fragments {
                    self.push(ax::Message::Binary(fragment.into()));
                    if self.phase == Phase::Closed {
                        return;
                    }
                }
            }
            Err(_) => self.close(CLOSE_PROTOCOL_ERROR),
        }
    }

    fn send_frame(&mut self, frame: Value) {
        for part in split_frame(frame, MAX_MESSAGE) {
            self.send(&part);
        }
    }

    fn reject(&mut self, code: &str, message: &str, id: Option<u64>) {
        self.send(&with_id(
            "error",
            id,
            json!({ "code": code, "message": message }),
        ));
        if self.phase == Phase::Opening {
            self.close(CLOSE_UNAUTHORIZED);
        }
    }

    fn command(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Close(code) => self.close(code),
            Cmd::Sessions => {
                if self.phase == Phase::Ready && self.watching {
                    self.send_sessions(None);
                }
            }
            Cmd::Addresses(addresses) => {
                if matches!(self.phase, Phase::Ready | Phase::Attached) {
                    self.send(&json!({ "t": "addresses", "addresses": addresses }));
                }
            }
            Cmd::GuestInput(guest) => {
                let Some((_, role)) = self.device else { return };
                let can_input = access(role, guest) == "rw";
                if self.session.is_some() && can_input != self.can_input {
                    self.can_input = can_input;
                    if self.phase == Phase::Attached {
                        self.send_caps();
                    }
                }
            }
        }
    }

    /// Handles one WebSocket message; returns a host connection to await
    /// after a successful `session.open`.
    fn receive(&mut self, message: ax::Message) -> Option<Connecting> {
        match message {
            ax::Message::Binary(bytes) if self.phase == Phase::Handshake => {
                self.handshake(&bytes);
                None
            }
            ax::Message::Binary(bytes) => {
                let transport = self.transport.as_mut()?;
                match transport.receive(&bytes) {
                    Ok(Some(value)) => self.logical(value),
                    Ok(None) => None,
                    Err(_) => {
                        self.close(CLOSE_PROTOCOL_ERROR);
                        None
                    }
                }
            }
            ax::Message::Text(_) => {
                self.close(CLOSE_PROTOCOL_ERROR);
                None
            }
            ax::Message::Close(_) => {
                self.phase = Phase::Closed;
                None
            }
            ax::Message::Ping(_) | ax::Message::Pong(_) => None,
        }
    }

    fn handshake(&mut self, first: &[u8]) {
        match respond(&self.shared.identity.private, first) {
            Ok((transport, reply)) => {
                self.push(ax::Message::Binary(reply.into()));
                self.transport = Some(transport);
                self.phase = Phase::Opening;
                self.deadline = Instant::now() + self.shared.cfg.tuning.opening_timeout;
            }
            Err(_) => self.close(CLOSE_PROTOCOL_ERROR),
        }
    }

    fn logical(&mut self, value: Value) -> Option<Connecting> {
        let control = value.get("t").is_some_and(Value::is_string);
        let frame = value.get("type").is_some_and(Value::is_string);
        match (control, frame) {
            (true, false) => self.control(&value),
            (false, true) => {
                self.device_frame(&value);
                None
            }
            _ => {
                self.close(CLOSE_PROTOCOL_ERROR);
                None
            }
        }
    }

    fn control(&mut self, value: &Value) -> Option<Connecting> {
        let raw_id = message_id(value);
        let parsed = parse_control(value)
            .filter(|m| m["t"].as_str().is_some_and(|t| DEVICE_SENDS.contains(&t)));
        let Some(msg) = parsed else {
            self.reject(
                "bad_request",
                "Malformed or unexpected control message.",
                raw_id,
            );
            return None;
        };
        let id = msg["id"].as_u64();
        let t = msg["t"].as_str().unwrap_or_default();
        match (self.phase, t) {
            (_, "ping") => self.send(&with_id("pong", id, json!({}))),
            (_, "pong") => {}
            (Phase::Opening, "pair") => {
                let result = self.shared.pair(self.id, &msg);
                self.opened(result, id);
            }
            (Phase::Opening, "auth") => {
                let result = self.shared.auth(self.id, &msg);
                self.opened(result, id);
            }
            (Phase::Opening, _) => self.reject("bad_request", "Expected pair or auth.", id),
            (Phase::Attached, _) => {
                self.reject("bad_request", "This channel carries a session.", id);
            }
            (_, "sessions.list") => self.send_sessions(id),
            (_, "sessions.watch") => {
                self.watching = true;
                self.shared.set_watching(self.id, true);
                self.send_sessions(id);
            }
            (_, "sessions.unwatch") => {
                self.watching = false;
                self.shared.set_watching(self.id, false);
            }
            (_, "push.set") => match self.shared.set_push(self.id, msg.get("push")) {
                Ok(()) => self.send(&with_id("push.ok", id, json!({}))),
                Err(refused) => self.reject(refused.0, refused.1, id),
            },
            (_, "session.open") => {
                let session = msg["sessionId"].as_str().unwrap_or_default();
                return self.open(session, msg.get("screen"), id);
            }
            (_, "session.answer") => self.answer(&msg, id),
            _ => self.reject("bad_request", "Already authenticated.", id),
        }
        None
    }

    /// Section 4.6. Only an owner answers, whatever guests may type.
    fn answer(&mut self, msg: &Value, id: Option<u64>) {
        let Some((_, role)) = self.device else { return };
        if role != Role::Owner {
            return self.reject("forbidden", "This device can only watch.", id);
        }
        if self.answering.is_some() {
            return self.reject("bad_request", "Another answer is on its way.", id);
        }
        let session = msg["sessionId"].as_str().unwrap_or_default();
        let Some(record) = self.shared.shared_session(session) else {
            return self.reject("not_found", "Session is not shared.", id);
        };
        let question = msg["question"].as_str().unwrap_or_default().to_owned();
        let choice = msg["choice"].as_u64().unwrap_or(u64::MAX);
        let wait = self.shared.cfg.tuning.host_connect_timeout;
        self.answering = Some(Box::pin(async move {
            let session = record.id.clone();
            let answer = answer::send(record, question, choice, wait).await;
            (id, session, answer)
        }));
    }

    fn answered(&mut self, id: Option<u64>, session: &str, answer: Answer) {
        match answer {
            Answer::Typed => self.send(&with_id(
                "session.answered",
                id,
                json!({ "sessionId": session }),
            )),
            Answer::Stale => self.reject("stale", "The question is gone.", id),
            Answer::Unreachable => self.reject("not_found", "Session is not reachable.", id),
            // No reply would be true. The device learns that it can't know.
            Answer::Unknown => self.close(CLOSE_TIMEOUT),
        }
    }

    fn opened(
        &mut self,
        result: Result<crate::gateway::Opened, crate::gateway::Refused>,
        id: Option<u64>,
    ) {
        match result {
            Ok(opened) => {
                self.device = Some((opened.device_id, opened.role));
                self.phase = Phase::Ready;
                let Value::Object(fields) = opened.reply else {
                    return;
                };
                let t = fields["t"].as_str().unwrap_or_default().to_owned();
                let rest = fields.into_iter().filter(|(k, _)| k != "t").collect();
                self.send(&with_id(&t, id, Value::Object(rest)));
            }
            Err(refused) => {
                self.send(&with_id(
                    "error",
                    id,
                    json!({ "code": refused.0, "message": refused.1 }),
                ));
                self.close(refused.2);
            }
        }
    }

    fn send_sessions(&mut self, id: Option<u64>) {
        let Some((_, role)) = self.device else { return };
        let sessions = self.shared.sessions_for(role);
        self.send(&with_id("sessions", id, json!({ "sessions": sessions })));
    }

    fn open(
        &mut self,
        session_id: &str,
        screen: Option<&Value>,
        id: Option<u64>,
    ) -> Option<Connecting> {
        if self.session_used {
            self.reject("bad_request", "A channel carries at most one session.", id);
            return None;
        }
        let role = self.device.as_ref()?.1;
        let Some(record) = self.shared.open_session(self.id, session_id) else {
            self.reject("not_found", "Session is not shared.", id);
            return None;
        };
        self.session_used = true;
        self.watching = false;
        self.session = Some(record.id.clone());
        self.open_id = id;
        self.can_input = access(role, record.guest_input) == "rw";
        let mut url = format!(
            "ws://127.0.0.1:{}/?token={}",
            record.port,
            encode_component(&record.local_token)
        );
        // Hosts that started before an update ignore this and send `output`.
        if let Some(seq) = screen.and_then(|s| s["seq"].as_u64()) {
            url += &format!("&screen={seq}");
            if let Some(size) = screen.and_then(|s| s.get("size")) {
                url += &format!("&cols={}&rows={}", size["cols"], size["rows"]);
            }
        }
        let wait = self.shared.cfg.tuning.host_connect_timeout;
        let config = ts::protocol::WebSocketConfig::default()
            .max_message_size(Some(MAX_HOST_FRAME))
            .max_frame_size(Some(MAX_HOST_FRAME));
        Some(Box::pin(async move {
            let connect = tokio_tungstenite::connect_async_with_config(url, Some(config), true);
            match tokio::time::timeout(wait, connect).await {
                Ok(Ok((stream, response))) => {
                    let screen = response.headers().contains_key(SCREEN_HEADER);
                    Some((stream, screen))
                }
                _ => None,
            }
        }))
    }

    fn connected(&mut self, host: Option<(Host, bool)>) -> Option<SplitStream<Host>> {
        let (Some((host, screen)), Some(session)) = (host, self.session.clone()) else {
            if self.phase == Phase::Ready {
                // Unreachable host: reported like a missing session; the channel stays usable.
                self.shared.clear_session(self.id);
                self.session = None;
                self.session_used = false;
                self.reject("not_found", "Session is not reachable.", self.open_id);
            }
            return None;
        };
        if self.phase != Phase::Ready {
            return None;
        }
        let (sink, stream) = host.split();
        self.host_out = Some(Outbox::spawn(sink, self.shared.cfg.tuning.host_buffer));
        self.phase = Phase::Attached;
        let access = if self.can_input { "rw" } else { "view" };
        let mut ready = json!({ "sessionId": session, "access": access });
        if screen {
            ready["screen"] = true.into();
        }
        self.send(&with_id("session.ready", self.open_id, ready));
        self.send_caps();
        Some(stream)
    }

    fn send_caps(&mut self) {
        let (Some(session), Some((device, role))) = (self.session.clone(), self.device.clone())
        else {
            return;
        };
        self.send(&json!({
            "protocolVersion": 1,
            "type": "viewer.caps",
            "sessionId": session,
            "peerId": device,
            "canInput": self.can_input,
            "isOwner": role == Role::Owner,
        }));
    }

    fn host_frame(&mut self, frame: Option<Result<ts::Message, ts::Error>>) {
        let bytes = match frame {
            Some(Ok(ts::Message::Text(text))) => text.as_bytes().to_vec(),
            Some(Ok(ts::Message::Binary(bytes))) => bytes.to_vec(),
            Some(Ok(ts::Message::Ping(_) | ts::Message::Pong(_) | ts::Message::Frame(_))) => {
                return;
            }
            _ => return self.close(CLOSE_SESSION_ENDED),
        };
        let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
            return;
        };
        let forward = value["type"]
            .as_str()
            .is_some_and(|t| HOST_SENDS.contains(&t))
            && valid_frame(&value);
        if forward && self.phase == Phase::Attached {
            self.send_frame(value);
        }
    }

    /// Device → host: `input` only with `rw` access, `resize`, `detach`,
    /// `screen.ack` and `screen.history` unchanged, nothing else. `from` is never forwarded.
    fn device_frame(&mut self, frame: &Value) {
        if self.phase != Phase::Attached || !valid_frame(frame) {
            return;
        }
        let Some(session) = self.session.as_deref() else {
            return;
        };
        if frame["sessionId"].as_str() != Some(session) {
            return;
        }
        let mut out = json!({ "protocolVersion": 1, "type": frame["type"], "sessionId": session });
        match frame["type"].as_str() {
            Some("input") if self.can_input => {
                out["data"] = frame["data"].clone();
                if let Some(n) = frame.get("n") {
                    out["n"] = n.clone();
                }
            }
            Some("screen.ack") => out["seq"] = frame["seq"].clone(),
            Some("screen.history") => {
                out["before"] = frame["before"].clone();
                out["count"] = frame["count"].clone();
            }
            Some("resize") => {
                out["size"] =
                    json!({ "cols": frame["size"]["cols"], "rows": frame["size"]["rows"] });
            }
            Some("detach") => {}
            _ => return,
        }
        let queued = self
            .host_out
            .as_ref()
            .is_some_and(|host| host.push(ts::Message::Text(out.to_string().into())));
        if !queued {
            self.abort(CLOSE_TIMEOUT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_output_splits_on_character_boundaries() {
        let data = format!("{}{}", "🙂".repeat(30_000), "\u{0}".repeat(10_000));
        let frame = json!({ "type": "output", "sessionId": "ABCDEFGHJKLM", "data": data });
        let parts = split_frame(frame, 50_000);
        assert!(parts.len() > 1);
        let mut joined = String::new();
        for part in &parts {
            assert!(serde_json::to_vec(part).unwrap().len() <= 50_000);
            joined.push_str(part["data"].as_str().unwrap());
        }
        assert_eq!(joined, data);
        let small = json!({ "type": "output", "sessionId": "A", "data": "hi" });
        assert_eq!(split_frame(small, MAX_MESSAGE).len(), 1);
        let other = json!({ "type": "session.opened", "sessionId": "x".repeat(100) });
        assert!(split_frame(other, 10).is_empty());
    }
}
