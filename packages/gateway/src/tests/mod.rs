//! Gateway tests over real local sockets: a Noise device client, a fake
//! session host that checks its loopback token, and a raw HTTP/1.1 client for
//! the control API. Every gateway gets its own temp dirs and ephemeral ports.

mod answer;
mod channel;
mod control;
mod fixtures;
mod lifecycle;
mod push;
mod tunnel;

use anyhow::Result;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::{Message, http};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use wrapper_protocol::{Transport, initiate};
use wrapper_state::{SessionRecord, read_private};

use crate::gateway::Tuning;
use crate::util::{b64, b64_32, random};
use crate::{GatewayOptions, GatewayState};

pub(crate) const WAIT: Duration = Duration::from_secs(5);
pub(crate) const HOST: &str = "ws://localhost:9727";

pub(crate) fn tuning() -> Tuning {
    Tuning {
        interfaces: Vec::new,
        registry_active: Duration::from_millis(30),
        registry_idle: Duration::from_millis(100),
        registry_reload: Duration::from_millis(500),
        push_after_question: Duration::ZERO,
        push_after_finish: Duration::ZERO,
        ..Tuning::default()
    }
}

pub(crate) fn options(dir: &Path) -> GatewayOptions {
    GatewayOptions {
        state_dir: dir.join("state"),
        data_dir: dir.join("data"),
        bind: "127.0.0.1:0".parse().unwrap(),
        name: "Test Gateway".into(),
        hosts: vec![HOST.into()],
        tunnel_enabled: false,
        cloudflared: |_| Ok(None),
        idle_timeout: Duration::from_secs(3600),
        push_relay: None,
    }
}

pub(crate) fn private_dir(path: &Path) {
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
        .unwrap();
}

/// Polls `check` until it returns `Some`, for up to `WAIT`.
pub(crate) async fn eventually<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let end = tokio::time::Instant::now() + WAIT;
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(
            tokio::time::Instant::now() < end,
            "timed out waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

pub(crate) struct Gateway {
    pub dir: TempDir,
    pub state_dir: PathBuf,
    pub data_dir: PathBuf,
    pub state: GatewayState,
    pub task: Option<JoinHandle<Result<()>>>,
}

impl Gateway {
    pub async fn start() -> Gateway {
        Gateway::start_with(|_, _| {}).await
    }

    pub async fn start_with(configure: impl FnOnce(&mut GatewayOptions, &mut Tuning)) -> Gateway {
        let dir = tempfile::tempdir().unwrap();
        let mut opts = options(dir.path());
        let mut t = tuning();
        configure(&mut opts, &mut t);
        Gateway::launch(dir, opts, t).await
    }

    pub async fn launch(dir: TempDir, opts: GatewayOptions, tuning: Tuning) -> Gateway {
        let state_dir = opts.state_dir.clone();
        let data_dir = opts.data_dir.clone();
        let path = state_dir.join("gateway.json");
        let task = tokio::spawn(crate::daemon::run_with(opts, tuning));
        let mut task = Some(task);
        let state = eventually("gateway.json", || {
            if task.as_ref().is_some_and(|t| t.is_finished()) {
                let task = task.take().unwrap();
                let result = futures_util::FutureExt::now_or_never(task);
                panic!("gateway exited early: {result:?}");
            }
            read_private::<GatewayState>(&path).ok().flatten()
        })
        .await;
        Gateway {
            dir,
            state_dir,
            data_dir,
            state,
            task,
        }
    }

    pub fn url(&self) -> String {
        format!("ws://127.0.0.1:{}/v1/channel", self.state.port)
    }

    pub fn public_key(&self) -> [u8; 32] {
        let status = std::fs::read(self.data_dir.join("identity.json")).unwrap();
        let status: Value = serde_json::from_slice(&status).unwrap();
        b64_32(status["publicKey"].as_str().unwrap()).unwrap()
    }

    pub async fn control(&self, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let auth = format!("Bearer {}", self.state.control_token);
        let host = format!("127.0.0.1:{}", self.state.control_port);
        let body = body.map(|b| b.to_string());
        let mut headers = vec![("Host", host.as_str()), ("Authorization", auth.as_str())];
        if body.is_some() {
            headers.push(("Content-Type", "application/json"));
        }
        http(
            self.state.control_port,
            method,
            path,
            &headers,
            body.as_deref(),
        )
        .await
    }

    pub async fn status(&self) -> Value {
        let (code, body) = self.control("GET", "/v1/status", None).await;
        assert_eq!(code, 200, "{body}");
        body
    }

    pub async fn open_pairing(&self, role: &str) -> Value {
        let (code, ticket) = self
            .control("POST", "/v1/pairing", Some(json!({ "role": role })))
            .await;
        assert_eq!(code, 200, "{ticket}");
        ticket
    }

    /// Pairs a new device; returns its open channel, id and token.
    pub async fn pair(&self, role: &str) -> (Device, String, String) {
        let ticket = self.open_pairing(role).await;
        let mut device = Device::connect(self).await;
        let paired = device
            .request(json!({
                "t": "pair",
                "id": 1,
                "code": ticket["formattedCode"],
                "device": { "name": "Phone", "platform": "ios" },
            }))
            .await;
        assert_eq!(paired["t"], "paired", "{paired}");
        let id = paired["deviceId"].as_str().unwrap().to_owned();
        let token = paired["token"].as_str().unwrap().to_owned();
        (device, id, token)
    }

    pub async fn auth(&self, id: &str, token: &str) -> Device {
        let mut device = Device::connect(self).await;
        let ready = device
            .request(json!({ "t": "auth", "deviceId": id, "token": token }))
            .await;
        assert_eq!(ready["t"], "ready", "{ready}");
        device
    }

    pub fn share(&self, host: &FakeHost, id: &str, shared: bool, guest: bool) {
        wrapper_state::register(
            &self.state_dir,
            SessionRecord {
                id: id.into(),
                pid: std::process::id(),
                port: host.port,
                cwd: "/home/me/project".into(),
                shell: "/bin/zsh -l".into(),
                label: None,
                created_at: "2026-01-01T00:00:00.000Z".into(),
                shared,
                guest_input: guest,
                waiting: false,
                wait: None,
                local_token: host.token.clone(),
            },
        )
        .unwrap();
    }

    pub fn set_share(&self, id: &str, shared: bool, guest: bool) {
        wrapper_state::set_share(&self.state_dir, id, shared, guest).unwrap();
    }

    /// Waits for the gateway task to end.
    pub async fn finished(&mut self) -> Result<()> {
        let task = self.task.take().expect("already finished");
        tokio::time::timeout(Duration::from_secs(10), task)
            .await
            .expect("gateway did not stop")
            .unwrap()
    }

    pub async fn stop(mut self) {
        let (code, body) = self.control("POST", "/v1/stop", None).await;
        assert_eq!((code, &body), (200, &json!({ "ok": true })));
        self.finished().await.unwrap();
        assert!(!self.state_dir.join("gateway.json").exists());
    }
}

/// A raw HTTP/1.1 exchange; the body is parsed as JSON when possible.
pub(crate) async fn http(
    port: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> (u16, Value) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let mut request = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\n");
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    let body = body.unwrap_or_default();
    request.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = Vec::new();
    tokio::time::timeout(Duration::from_secs(70), stream.read_to_end(&mut response))
        .await
        .expect("HTTP response timed out")
        .unwrap();
    let response = String::from_utf8_lossy(&response);
    let (head, body) = response.split_once("\r\n\r\n").unwrap_or((&response, ""));
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let body = serde_json::from_str(body).unwrap_or_else(|_| Value::String(body.to_owned()));
    (status, body)
}

pub(crate) type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

#[derive(Debug)]
pub(crate) enum Event {
    Message(Value),
    Closed(u16),
}

/// A device: Noise NK initiator over a real WebSocket.
pub(crate) struct Device {
    pub ws: Socket,
    pub transport: Transport,
}

impl Device {
    pub async fn connect(gateway: &Gateway) -> Device {
        Device::connect_to(&gateway.url(), &gateway.public_key())
            .await
            .unwrap()
    }

    pub async fn connect_to(url: &str, key: &[u8; 32]) -> Result<Device> {
        let (mut ws, _) = tokio_tungstenite::connect_async(url).await?;
        let (initiator, first) = initiate(key)?;
        ws.send(Message::Binary(first.into())).await?;
        let reply = loop {
            match tokio::time::timeout(WAIT, ws.next()).await? {
                Some(Ok(Message::Binary(reply))) => break reply,
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                other => anyhow::bail!("no handshake reply: {other:?}"),
            }
        };
        let transport = initiator.finish(&reply)?;
        Ok(Device { ws, transport })
    }

    pub async fn send(&mut self, value: Value) {
        for fragment in self.transport.encode(&value).unwrap() {
            self.ws
                .send(Message::Binary(fragment.into()))
                .await
                .unwrap();
        }
    }

    pub async fn raw(&mut self, message: Message) {
        self.ws.send(message).await.unwrap();
    }

    pub async fn event(&mut self) -> Event {
        loop {
            let next = tokio::time::timeout(WAIT, self.ws.next())
                .await
                .expect("timed out waiting for the gateway");
            match next {
                Some(Ok(Message::Binary(bytes))) => {
                    if let Some(value) = self.transport.receive(&bytes).unwrap() {
                        return Event::Message(value);
                    }
                }
                Some(Ok(Message::Close(frame))) => {
                    return Event::Closed(frame.map_or(1005, |f| f.code.into()));
                }
                Some(Ok(Message::Text(text))) => panic!("unexpected text frame {text}"),
                Some(Ok(_)) => {}
                Some(Err(_)) | None => return Event::Closed(1006),
            }
        }
    }

    pub async fn recv(&mut self) -> Value {
        match self.event().await {
            Event::Message(value) => value,
            Event::Closed(code) => panic!("closed with {code}"),
        }
    }

    /// Skips messages until one matches.
    pub async fn recv_until(&mut self, mut matches: impl FnMut(&Value) -> bool) -> Value {
        loop {
            let value = self.recv().await;
            if matches(&value) {
                return value;
            }
        }
    }

    pub async fn request(&mut self, value: Value) -> Value {
        self.send(value).await;
        self.recv().await
    }

    /// The close code, skipping any messages before it.
    pub async fn closed(&mut self) -> u16 {
        loop {
            if let Event::Closed(code) = self.event().await {
                return code;
            }
        }
    }

    /// Asserts a request fails with `code` and the channel closes with `close`.
    pub async fn refused(&mut self, value: Value, code: &str, close: u16) {
        let error = self.request(value).await;
        assert_eq!(
            (error["t"].as_str(), error["code"].as_str()),
            (Some("error"), Some(code)),
            "{error}"
        );
        assert_eq!(self.closed().await, close);
    }

    /// Sends a control message; returns the next control reply, skipping session frames.
    pub async fn control(&mut self, value: Value) -> Value {
        self.send(value).await;
        self.recv_until(|v| v.get("t").is_some()).await
    }

    pub async fn ping(&mut self) {
        let pong = self.control(json!({ "t": "ping", "id": 99 })).await;
        assert_eq!(pong, json!({ "t": "pong", "id": 99 }));
    }

    /// `session.open` up to `viewer.caps`; returns `(ready, caps)`.
    pub async fn open(&mut self, session: &str) -> (Value, Value) {
        let ready = self
            .request(json!({ "t": "session.open", "id": 5, "sessionId": session }))
            .await;
        assert_eq!(ready["t"], "session.ready", "{ready}");
        let caps = self.recv().await;
        assert_eq!(caps["type"], "viewer.caps", "{caps}");
        (ready, caps)
    }
}

pub(crate) enum HostCmd {
    Send(Value),
    Close,
}

/// A session host on 127.0.0.1 speaking section 5.1: it requires
/// `?token=`, sends `session.opened` and a replay, echoes `input` as
/// `output`, and records every frame it receives.
/// What a fake host says to an answer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Says {
    Typed,
    Stale,
    /// Goes away without a word.
    Nothing,
    /// A host from before answers: takes every connection for a viewer.
    Old,
}

pub(crate) struct FakeHost {
    pub port: u16,
    pub token: String,
    pub received: Arc<Mutex<Vec<Value>>>,
    pub rejected: Arc<Mutex<usize>>,
    /// Answers `&screen=` and what follows, as a current host does.
    pub screens: Arc<Mutex<bool>>,
    /// What followed the token in each request.
    pub queries: Arc<Mutex<Vec<String>>>,
    pub says: Arc<Mutex<Says>>,
    /// The answer to `&question=1`. Without one it takes too long.
    pub question: Arc<Mutex<Option<Value>>>,
    commands: broadcast::Sender<Arc<HostCmd>>,
    task: JoinHandle<()>,
}

impl FakeHost {
    pub async fn start(session: &str) -> FakeHost {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let token = b64(&random::<24>());
        let received = Arc::new(Mutex::new(Vec::new()));
        let rejected = Arc::new(Mutex::new(0));
        let screens = Arc::new(Mutex::new(false));
        let queries = Arc::new(Mutex::new(Vec::new()));
        let says = Arc::new(Mutex::new(Says::Typed));
        let question = Arc::new(Mutex::new(None));
        let (commands, _) = broadcast::channel(1024);
        let task = tokio::spawn(FakeHost::serve(
            listener,
            session.to_owned(),
            token.clone(),
            received.clone(),
            rejected.clone(),
            screens.clone(),
            queries.clone(),
            says.clone(),
            question.clone(),
            commands.clone(),
        ));
        FakeHost {
            port,
            token,
            received,
            rejected,
            screens,
            queries,
            says,
            question,
            commands,
            task,
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn serve(
        listener: TcpListener,
        session: String,
        token: String,
        received: Arc<Mutex<Vec<Value>>>,
        rejected: Arc<Mutex<usize>>,
        screens: Arc<Mutex<bool>>,
        queries: Arc<Mutex<Vec<String>>>,
        says: Arc<Mutex<Says>>,
        question: Arc<Mutex<Option<Value>>>,
        commands: broadcast::Sender<Arc<HostCmd>>,
    ) {
        while let Ok((stream, _)) = listener.accept().await {
            let expected = format!("/?token={token}");
            let (rejected, queries) = (rejected.clone(), queries.clone());
            let asked = Arc::new(Mutex::new(false));
            let asks = asked.clone();
            let screens = *screens.lock().unwrap();
            let says = *says.lock().unwrap();
            let mut answer = false;
            let answers = &mut answer;
            let check = |req: &Request, mut resp: Response| -> Result<Response, ErrorResponse> {
                if let Some(rest) = req.uri().to_string().strip_prefix(&expected) {
                    queries.lock().unwrap().push(rest.to_owned());
                    *asks.lock().unwrap() = rest == "&question=1";
                    if screens && rest.starts_with("&screen=") {
                        let value = http::HeaderValue::from_static("1");
                        resp.headers_mut().insert("x-wrapper-screen", value);
                    }
                    if says != Says::Old && rest.starts_with("&answer=") {
                        *answers = true;
                        let value = http::HeaderValue::from_static("1");
                        resp.headers_mut().insert("x-wrapper-answer", value);
                    }
                    Ok(resp)
                } else {
                    *rejected.lock().unwrap() += 1;
                    let mut deny = ErrorResponse::new(None);
                    *deny.status_mut() = http::StatusCode::UNAUTHORIZED;
                    Err(deny)
                }
            };
            let Ok(mut ws) = tokio_tungstenite::accept_hdr_async(stream, check).await else {
                continue;
            };
            if answer {
                let verdict = format!(r#"{{"answered":{}}}"#, says == Says::Typed);
                if says != Says::Nothing {
                    let _ = ws.send(Message::Text(verdict.into())).await;
                }
                continue;
            }
            if *asked.lock().unwrap() {
                let answer = question.lock().unwrap().clone();
                tokio::spawn(async move {
                    match answer {
                        Some(answer) => {
                            drop(ws.send(Message::Text(answer.to_string().into())).await)
                        }
                        None => tokio::time::sleep(WAIT).await,
                    }
                });
                continue;
            }
            let (session, received) = (session.clone(), received.clone());
            let mut cmds = commands.subscribe();
            tokio::spawn(async move {
                let opened = json!({ "protocolVersion": 1, "type": "session.opened", "sessionId": session, "size": { "cols": 80, "rows": 24 } });
                let replay = json!({ "protocolVersion": 1, "type": "output", "sessionId": session, "data": "$ " });
                for frame in [opened, replay] {
                    let _ = ws.send(Message::Text(frame.to_string().into())).await;
                }
                loop {
                    tokio::select! {
                        cmd = cmds.recv() => match cmd.as_deref() {
                            Ok(HostCmd::Send(frame)) => {
                                let _ = ws.send(Message::Text(frame.to_string().into())).await;
                            }
                            Err(broadcast::error::RecvError::Lagged(_)) => panic!("fake host fell behind"),
                            Ok(HostCmd::Close) | Err(_) => {
                                let _ = ws.close(None).await;
                                return;
                            }
                        },
                        message = ws.next() => {
                            let Some(Ok(Message::Text(text))) = message else {
                                if matches!(message, Some(Ok(_))) { continue }
                                return;
                            };
                            let frame: Value = serde_json::from_str(&text).unwrap();
                            if frame["type"] == "input" {
                                let echo = json!({ "protocolVersion": 1, "type": "output", "sessionId": frame["sessionId"], "data": frame["data"] });
                                let _ = ws.send(Message::Text(echo.to_string().into())).await;
                            }
                            received.lock().unwrap().push(frame);
                        }
                    }
                }
            });
        }
    }

    pub fn send(&self, frame: Value) {
        let _ = self.commands.send(Arc::new(HostCmd::Send(frame)));
    }

    pub fn close(&self) {
        let _ = self.commands.send(Arc::new(HostCmd::Close));
    }

    pub fn frames(&self) -> Vec<Value> {
        self.received.lock().unwrap().clone()
    }

    /// Waits until the host has received `count` frames.
    pub async fn wait_frames(&self, count: usize) -> Vec<Value> {
        eventually("host frames", || {
            let frames = self.frames();
            (frames.len() >= count).then_some(frames)
        })
        .await
    }
}

impl Drop for FakeHost {
    fn drop(&mut self) {
        self.task.abort();
    }
}
