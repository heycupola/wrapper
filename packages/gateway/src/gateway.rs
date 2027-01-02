//! Process-wide gateway state shared by the device listener, the control
//! listener, the tunnel supervisor and the daemon loop. One mutex guards
//! everything; it is never held across an await.

use anyhow::Result;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::future::Future;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::{Notify, mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use wrapper_protocol::{
    MAX_MESSAGE, PROTOCOL_VERSION, Pairing as PairingUri, format_code, valid_name,
};
use wrapper_state::{SessionRecord, WaitKind};

use crate::addresses::{self, Interfaces};
use crate::api::{
    DeviceInfo, GatewayStatus, PairingInfo, PairingStatus, PairingTicket, Role, SessionInfo,
    TunnelInfo, TunnelStatus,
};
use crate::pairing::{Limiter, Pairing, Refusal};
use crate::push::{self, Ask, Job};
use crate::registry::title;
use crate::store::{DeviceStore, Identity, PushTarget};
use crate::util::{clip_utf16, ct_eq, log, sha256_hex};

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
/// What fits in a sealed notification beside its nonce and tag.
const MAX_PUSH_TEXT: usize = wrapper_protocol::MAX_PUSH_SEALED - 28;

pub(crate) type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
/// Checks that a tunnel URL reaches this gateway: `(url, gateway public key, local port)`.
pub(crate) type Verify = fn(&str, [u8; 32], u16) -> BoxFuture<Result<()>>;

/// Limits and intervals. `Default` matches GATEWAY.md; tests use smaller values.
#[derive(Clone)]
pub(crate) struct Tuning {
    pub handshake_timeout: Duration,
    pub opening_timeout: Duration,
    /// Send a WebSocket ping after this much silence from the device.
    pub ping_after: Duration,
    /// Close a channel that sent nothing, not even a pong, for this long.
    pub dead_after: Duration,
    pub max_pending: usize,
    pub max_channels: usize,
    /// Bytes queued for a device before it counts as too slow (4008).
    pub device_buffer: usize,
    /// Device input queued for a session host before the channel closes (4008).
    pub host_buffer: usize,
    pub host_connect_timeout: Duration,
    pub auth_failures_per_minute: usize,
    pub pairing_ttl: Duration,
    pub pairing_wrong_codes: u32,
    pub pairing_attempts_per_minute: usize,
    /// Registry stat interval while a device is connected / otherwise.
    pub registry_active: Duration,
    pub registry_idle: Duration,
    /// Full registry re-read (catches session hosts that died without unregistering).
    pub registry_reload: Duration,
    /// Address recomputation while a device is connected.
    pub address_refresh: Duration,
    /// Notifications one device gets in a minute (section 4.5).
    pub pushes_per_minute: usize,
    /// How long an agent has to wait before a device hears about it: nobody
    /// at the computer needs a notification for what they just answered.
    pub push_after_question: Duration,
    pub push_after_finish: Duration,
    pub interfaces: Interfaces,
    pub tunnel: TunnelTuning,
}

#[derive(Clone)]
pub(crate) struct TunnelTuning {
    pub backoff_initial: Duration,
    pub backoff_max: Duration,
    /// A run at least this long resets the backoff.
    pub stable_after: Duration,
    /// Start checking the URL this long after it appears even without a registration line.
    pub registration_grace: Duration,
    /// Pause between registration and the first reachability check.
    pub verify_delay: Duration,
    pub verify_timeout: Duration,
    pub verify: Verify,
    /// SIGTERM, then SIGKILL after this long.
    pub kill_grace: Duration,
}

impl Default for Tuning {
    fn default() -> Tuning {
        Tuning {
            handshake_timeout: Duration::from_secs(10),
            opening_timeout: Duration::from_secs(10),
            ping_after: Duration::from_secs(25),
            dead_after: Duration::from_secs(60),
            max_pending: 32,
            max_channels: 256,
            device_buffer: 4 << 20,
            host_buffer: 1 << 20,
            host_connect_timeout: Duration::from_secs(5),
            auth_failures_per_minute: 10,
            pairing_ttl: Duration::from_secs(300),
            pairing_wrong_codes: 5,
            pairing_attempts_per_minute: 10,
            registry_active: Duration::from_millis(500),
            registry_idle: Duration::from_secs(5),
            registry_reload: Duration::from_secs(5),
            address_refresh: Duration::from_secs(10),
            pushes_per_minute: 6,
            push_after_question: Duration::from_secs(5),
            push_after_finish: Duration::from_secs(60),
            interfaces: addresses::system_interfaces,
            tunnel: TunnelTuning {
                backoff_initial: Duration::from_secs(1),
                backoff_max: Duration::from_secs(60),
                stable_after: Duration::from_secs(60),
                registration_grace: Duration::from_secs(10),
                verify_delay: Duration::from_secs(2),
                verify_timeout: Duration::from_secs(15),
                verify: |url, key, _| {
                    Box::pin(crate::tunnel::verify_reachable(url.to_owned(), key))
                },
                kill_grace: Duration::from_secs(3),
            },
        }
    }
}

pub(crate) struct Config {
    pub state_dir: PathBuf,
    pub data_dir: PathBuf,
    /// The bound public address (real port).
    pub bind: SocketAddr,
    pub hosts: Vec<String>,
    pub cloudflared: fn(&Path) -> Result<Option<PathBuf>>,
    pub started_at: String,
    /// Takes notifications to the relay. `None` when they are turned off.
    pub push: Option<mpsc::UnboundedSender<Job>>,
    pub tuning: Tuning,
}

/// Instructions from the gateway to one channel task.
pub(crate) enum Cmd {
    Close(u16),
    /// Push `sessions` if the channel is watching.
    Sessions,
    Addresses(Vec<String>),
    /// The attached session's `guestInput` changed.
    GuestInput(bool),
}

struct Entry {
    device: Option<(String, Role)>,
    watching: bool,
    session: Option<String>,
    tx: mpsc::UnboundedSender<Cmd>,
}

impl Entry {
    fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }
}

struct Tunnel {
    info: TunnelInfo,
    task: Option<(oneshot::Sender<()>, JoinHandle<()>)>,
    toggling: bool,
}

pub(crate) struct State {
    devices: DeviceStore,
    pairing: Pairing,
    auth_failures: Limiter,
    /// Token hashes of devices revoked during this run, so they hear `revoked`.
    revoked: HashMap<String, String>,
    /// Notifications sent to each device lately.
    pushed: HashMap<String, Limiter>,
    channels: HashMap<u64, Entry>,
    pending: usize,
    /// Live registry records, shared or not.
    sessions: Vec<SessionRecord>,
    /// What each session's host said about the question with this id.
    questions: HashMap<String, (String, Asked)>,
    /// What `sessions` says, to notice a change.
    listed: Value,
    notices: HashMap<String, Notice>,
    addresses: Vec<String>,
    tunnel: Tunnel,
    stopping: bool,
}

enum Asked {
    /// On its way. The session does not wait for anyone before it is here.
    Fetching,
    /// Without the question if the host did not tell.
    Known(Option<Value>),
}

/// The notification for one wait of a session.
struct Notice {
    since: String,
    due: Option<Instant>,
    sent: bool,
}

/// A refused `pair` or `auth`: error code, message and close code.
pub(crate) struct Refused(pub &'static str, pub &'static str, pub u16);

pub(crate) struct Opened {
    pub device_id: String,
    pub role: Role,
    pub reply: Value,
}

/// A control API failure: HTTP status, error code, message.
#[derive(Debug)]
pub(crate) struct Failure(pub u16, pub &'static str, pub String);

pub(crate) fn access(role: Role, guest_input: bool) -> &'static str {
    if role == Role::Owner || guest_input {
        "rw"
    } else {
        "view"
    }
}

/// When the wait began. Empty from a session host before version 0.7.
fn since(session: &SessionRecord) -> String {
    session
        .wait
        .as_ref()
        .map_or_else(String::new, |w| w.since.clone())
}

/// Whether devices are told that the session waits.
fn waits(asked: Option<&(String, Asked)>, session: &SessionRecord) -> bool {
    session.waiting && !matches!(asked, Some((_, Asked::Fetching)))
}

fn sessions_for(st: &State, role: Role) -> Value {
    let mut out = Vec::new();
    let mut size = 64;
    for s in st.sessions.iter().filter(|s| s.shared).take(1024) {
        let access = access(role, s.guest_input);
        let mut entry = json!({
            "id": s.id,
            "title": title(s),
            "shell": clip_utf16(&s.shell, 1024),
            "cwd": clip_utf16(&s.cwd, 4096),
            "createdAt": clip_utf16(&s.created_at, 64),
            "access": access,
        });
        let asked = st.questions.get(&s.id);
        if waits(asked, s) {
            entry["waiting"] = true.into();
            if let Some(wait) = &s.wait {
                entry["wait"] = json!({ "since": clip_utf16(&wait.since, 64) });
                if let Some(kind) = wait.kind {
                    entry["wait"]["kind"] = kind.as_str().into();
                }
                if let Some(agent) = &wait.agent {
                    entry["wait"]["agent"] = clip_utf16(agent, 64).into();
                }
            }
            if let Some((_, Asked::Known(Some(question)))) = asked {
                let mut question = question.clone();
                // Who only watches sees what is asked, and cannot answer.
                if role != Role::Owner
                    && let Some(fields) = question.as_object_mut()
                {
                    fields.remove("id");
                    fields.remove("choices");
                }
                // Rather a session without its question than no session.
                if size + question.to_string().len() < MAX_MESSAGE / 2 {
                    entry["wait"]["question"] = question;
                }
            }
        }
        size += entry.to_string().len() + 1;
        if size > MAX_MESSAGE {
            break;
        }
        out.push(entry);
    }
    Value::Array(out)
}

pub(crate) struct Shared {
    pub cfg: Config,
    pub identity: Identity,
    pub public_key: [u8; 32],
    state: Mutex<State>,
    /// Something that affects idleness or polling changed.
    pub activity: Notify,
    pub pairing_changed: watch::Sender<u64>,
    pub shutdown: watch::Sender<bool>,
    pub stop: Notify,
    next_id: AtomicU64,
    pub waiters: AtomicUsize,
}

impl Shared {
    pub fn new(
        cfg: Config,
        identity: Identity,
        public_key: [u8; 32],
        devices: DeviceStore,
        sessions: Vec<SessionRecord>,
    ) -> Shared {
        let t = &cfg.tuning;
        let state = State {
            devices,
            pairing: Pairing::new(
                t.pairing_ttl,
                t.pairing_wrong_codes,
                t.pairing_attempts_per_minute,
            ),
            auth_failures: Limiter::new(t.auth_failures_per_minute, Duration::from_secs(60)),
            revoked: HashMap::new(),
            pushed: HashMap::new(),
            channels: HashMap::new(),
            pending: 0,
            // Devices heard about these from the gateway before this one.
            notices: sessions
                .iter()
                .filter(|s| s.shared && s.waiting)
                .map(|s| {
                    let notice = Notice {
                        since: since(s),
                        due: None,
                        sent: true,
                    };
                    (s.id.clone(), notice)
                })
                .collect(),
            questions: HashMap::new(),
            listed: Value::Null,
            sessions,
            addresses: Vec::new(),
            tunnel: Tunnel {
                info: TunnelInfo {
                    status: TunnelStatus::Off,
                    url: None,
                    error: None,
                    enabled: false,
                },
                task: None,
                toggling: false,
            },
            stopping: false,
        };
        Shared {
            cfg,
            identity,
            public_key,
            state: Mutex::new(state),
            activity: Notify::new(),
            pairing_changed: watch::channel(0).0,
            shutdown: watch::channel(false).0,
            stop: Notify::new(),
            next_id: AtomicU64::new(1),
            waiters: AtomicUsize::new(0),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn pairing_bump(&self) {
        self.pairing_changed.send_modify(|v| *v += 1);
        self.activity.notify_one();
    }

    pub fn port(&self) -> u16 {
        self.cfg.bind.port()
    }

    pub fn gateway_info(&self) -> Value {
        json!({
            "id": self.identity.id,
            "name": self.identity.name,
            "version": VERSION,
            "protocol": PROTOCOL_VERSION,
        })
    }

    // ── channels ────────────────────────────────────────────────────────

    pub fn register_channel(&self) -> Option<(u64, mpsc::UnboundedReceiver<Cmd>)> {
        let t = &self.cfg.tuning;
        let mut st = self.lock();
        if st.stopping || st.pending >= t.max_pending || st.channels.len() >= t.max_channels {
            return None;
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::unbounded_channel();
        st.channels.insert(
            id,
            Entry {
                device: None,
                watching: false,
                session: None,
                tx,
            },
        );
        st.pending += 1;
        Some((id, rx))
    }

    pub fn unregister_channel(&self, id: u64) {
        let mut st = self.lock();
        if let Some(entry) = st.channels.remove(&id)
            && entry.device.is_none()
        {
            st.pending -= 1;
        }
        drop(st);
        self.activity.notify_one();
    }

    fn authenticated(st: &mut State, channel: u64, device_id: &str, role: Role) {
        if let Some(entry) = st.channels.get_mut(&channel)
            && entry.device.is_none()
        {
            entry.device = Some((device_id.to_owned(), role));
            st.pending -= 1;
        }
    }

    pub fn has_devices(&self) -> bool {
        self.lock().channels.values().any(|e| e.device.is_some())
    }

    pub fn pair(&self, channel: u64, msg: &Value) -> Result<Opened, Refused> {
        let code = msg["code"].as_str().unwrap_or_default();
        let name = msg["device"]["name"].as_str().unwrap_or_default();
        let platform = msg["device"]["platform"].as_str().unwrap_or_default();
        self.refresh_addresses();
        let mut guard = self.lock();
        let st = &mut *guard;
        let attempt = st.pairing.attempt(code);
        let result = match attempt {
            Err(Refusal::RateLimited) => Err(Refused("rate_limited", "Too many attempts.", 4008)),
            Err(Refusal::Expired) => Err(Refused("expired_code", "Pairing window closed.", 4003)),
            Err(Refusal::Invalid) => Err(Refused(
                "invalid_code",
                "Pairing code is wrong or already used.",
                4003,
            )),
            Ok((window, role)) => match st.devices.create(name, platform, role) {
                Err(e) => {
                    st.pairing.abort(&window);
                    log!(1; "could not store a paired device: {e:#}");
                    Err(Refused("bad_request", "Could not pair this device.", 4003))
                }
                Ok((record, token)) => {
                    st.pairing.complete(&window, &record.id);
                    Shared::authenticated(st, channel, &record.id, role);
                    Ok(Opened {
                        reply: json!({
                            "t": "paired",
                            "deviceId": record.id,
                            "token": token,
                            "role": role.as_str(),
                            "gateway": self.gateway_info(),
                            "addresses": st.addresses,
                        }),
                        device_id: record.id,
                        role,
                    })
                }
            },
        };
        drop(guard);
        self.pairing_bump();
        result
    }

    /// After 10 failures a minute, further failures get `rate_limited`, but a
    /// valid credential is still accepted so nobody can lock devices out.
    pub fn auth(&self, channel: u64, msg: &Value) -> Result<Opened, Refused> {
        let id = msg["deviceId"].as_str().unwrap_or_default();
        let token = msg["token"].as_str().unwrap_or_default();
        self.refresh_addresses();
        let mut guard = self.lock();
        let st = &mut *guard;
        let limited = st.auth_failures.limited();
        if let Some(record) = st.devices.verify(id, token) {
            st.devices.touch(&record.id);
            Shared::authenticated(st, channel, &record.id, record.role);
            let reply = json!({
                "t": "ready",
                "role": record.role.as_str(),
                "gateway": self.gateway_info(),
                "addresses": st.addresses,
            });
            drop(guard);
            self.activity.notify_one();
            return Ok(Opened {
                device_id: record.id,
                role: record.role,
                reply,
            });
        }
        st.auth_failures.record();
        if limited {
            return Err(Refused("rate_limited", "Too many attempts.", 4008));
        }
        let hash = sha256_hex(token);
        if st
            .revoked
            .get(id)
            .is_some_and(|h| ct_eq(h.as_bytes(), hash.as_bytes()))
        {
            return Err(Refused("revoked", "This device was removed.", 4003));
        }
        Err(Refused(
            "unknown_device",
            "Unknown device or wrong token.",
            4003,
        ))
    }

    pub fn sessions_for(&self, role: Role) -> Value {
        sessions_for(&self.lock(), role)
    }

    pub fn set_watching(&self, channel: u64, watching: bool) {
        if let Some(entry) = self.lock().channels.get_mut(&channel) {
            entry.watching = watching;
        }
    }

    pub fn shared_session(&self, id: &str) -> Option<SessionRecord> {
        let st = self.lock();
        st.sessions.iter().find(|s| s.shared && s.id == id).cloned()
    }

    /// Marks the channel attached and returns the record, if it is shared.
    pub fn open_session(&self, channel: u64, session_id: &str) -> Option<SessionRecord> {
        let mut st = self.lock();
        let record = st
            .sessions
            .iter()
            .find(|s| s.shared && s.id == session_id)?
            .clone();
        let entry = st.channels.get_mut(&channel)?;
        entry.session = Some(record.id.clone());
        entry.watching = false;
        Some(record)
    }

    pub fn clear_session(&self, channel: u64) {
        if let Some(entry) = self.lock().channels.get_mut(&channel) {
            entry.session = None;
        }
    }

    // ── registry ────────────────────────────────────────────────────────

    /// Closes channels on unshare (4011) or end (4001), sends fresh caps on
    /// guest typing changes and pushes `sessions` to watchers.
    /// Returns the questions to fetch from their hosts.
    #[must_use]
    pub fn apply_sessions(&self, next: Vec<SessionRecord>) -> Vec<(SessionRecord, String)> {
        let mut guard = self.lock();
        let st = &mut *guard;
        let previous = std::mem::replace(&mut st.sessions, next);
        let mut fetch = Vec::new();
        let mut questions = HashMap::new();
        for session in st.sessions.iter().filter(|s| s.shared && s.waiting) {
            let Some(id) = session.wait.as_ref().and_then(|w| w.question.as_ref()) else {
                continue;
            };
            let known = st.questions.remove(&session.id).filter(|q| q.0 == *id);
            let known = known.unwrap_or_else(|| {
                fetch.push((session.clone(), id.clone()));
                (id.clone(), Asked::Fetching)
            });
            questions.insert(session.id.clone(), known);
        }
        st.questions = questions;
        self.list_changed(st);
        for entry in st.channels.values() {
            let Some(id) = entry.session.as_deref() else {
                continue;
            };
            let before = previous.iter().find(|s| s.id == id);
            match st.sessions.iter().find(|s| s.id == id) {
                None => entry.send(Cmd::Close(wrapper_protocol::CLOSE_SESSION_ENDED)),
                Some(after) if !after.shared => {
                    entry.send(Cmd::Close(wrapper_protocol::CLOSE_SESSION_UNSHARED));
                }
                Some(after)
                    if before.is_none_or(|b| {
                        b.port != after.port || b.local_token != after.local_token
                    }) =>
                {
                    entry.send(Cmd::Close(wrapper_protocol::CLOSE_SESSION_ENDED));
                }
                Some(after) => entry.send(Cmd::GuestInput(after.guest_input)),
            }
        }
        drop(guard);
        self.activity.notify_one();
        fetch
    }

    /// The host of `session` answered, or did not.
    pub fn question_fetched(&self, session: &str, id: &str, question: Option<Value>) {
        let mut guard = self.lock();
        let st = &mut *guard;
        if let Some((current, asked)) = st.questions.get_mut(session)
            && current == id
        {
            *asked = Asked::Known(question);
            self.list_changed(st);
            drop(guard);
            self.activity.notify_one();
        }
    }

    /// Tells watchers and plans notifications, if `sessions` says something new.
    fn list_changed(&self, st: &mut State) {
        let guests = st.sessions.iter().filter(|s| s.shared);
        let guests: Vec<bool> = guests.map(|s| s.guest_input).collect();
        let listed = json!([guests, sessions_for(st, Role::Owner)]);
        if listed == st.listed {
            return;
        }
        st.listed = listed;
        for entry in st.channels.values() {
            if entry.session.is_none() && entry.watching {
                entry.send(Cmd::Sessions);
            }
        }
        let now = Instant::now();
        let t = &self.cfg.tuning;
        st.notices
            .retain(|id, _| st.sessions.iter().any(|s| s.id == *id && s.shared));
        for session in st.sessions.iter().filter(|s| s.shared) {
            if !waits(st.questions.get(&session.id), session) {
                // It may come back: a key can leave the question as it is.
                st.notices.retain(|id, notice| {
                    let over = *id == session.id;
                    if over {
                        notice.due = None;
                    }
                    !over || !notice.since.is_empty()
                });
                continue;
            }
            let since = since(session);
            let delay = match session.wait.as_ref().and_then(|w| w.kind) {
                Some(WaitKind::Permission | WaitKind::Question) => t.push_after_question,
                Some(WaitKind::Message) => t.push_after_finish,
                None => Duration::ZERO,
            };
            let notice = st.notices.entry(session.id.clone()).or_insert(Notice {
                since: String::new(),
                due: None,
                sent: false,
            });
            if notice.since != since {
                (notice.since, notice.sent, notice.due) = (since, false, None);
            }
            if !notice.sent && notice.due.is_none() {
                notice.due = Some(now + delay);
            }
        }
    }

    /// Section 4.5: sends the notifications that are due and says when the
    /// next one is. Every device that asked for them and has no channel open
    /// gets one.
    pub fn notify_waiting(&self) -> Option<Instant> {
        let mut guard = self.lock();
        let st = &mut *guard;
        let now = Instant::now();
        let mut next = None;
        let limit = self.cfg.tuning.pushes_per_minute;
        for (id, notice) in &mut st.notices {
            let Some(due) = notice.due else { continue };
            if due > now {
                next = Some(next.map_or(due, |next: Instant| next.min(due)));
                continue;
            }
            (notice.due, notice.sent) = (None, true);
            let Some(jobs) = &self.cfg.push else { continue };
            let Some(session) = st.sessions.iter().find(|s| s.id == *id) else {
                continue;
            };
            let text = |title: &str| {
                json!({
                    "v": 1,
                    "state": "waiting",
                    "gateway": { "id": self.identity.id, "name": self.identity.name },
                    "session": { "id": clip_utf16(&session.id, 64), "title": title },
                })
            };
            // A sealed notification is small. A title that does not fit stays home.
            let mut text_with_title = text(&clip_utf16(&title(session), 128));
            if text_with_title.to_string().len() > MAX_PUSH_TEXT {
                text_with_title = text("");
            }
            let text = text_with_title;
            let mut with_question = text.clone();
            if let Some((_, Asked::Known(Some(question)))) = st.questions.get(&session.id)
                && let Some(ask) = Ask::of(question)
            {
                push::add_question(&mut with_question, &ask, MAX_PUSH_TEXT);
            }
            let (text, with_question) = (text.to_string(), with_question.to_string());
            for device in st.devices.list() {
                let Some(target) = &device.push else { continue };
                let connected = st
                    .channels
                    .values()
                    .any(|e| e.device.as_ref().is_some_and(|(id, _)| *id == device.id));
                if connected {
                    continue;
                }
                let sent = st
                    .pushed
                    .entry(device.id.clone())
                    .or_insert_with(|| Limiter::new(limit, Duration::from_secs(60)));
                if !sent.try_record() {
                    log!(3; "too many notifications for {}", device.id);
                    continue;
                }
                let _ = jobs.send(Job {
                    device_id: device.id.clone(),
                    target: target.clone(),
                    // Who only watches cannot answer, and gets no command.
                    text: match device.role {
                        Role::Owner => with_question.clone(),
                        Role::Viewer => text.clone(),
                    },
                });
            }
        }
        next
    }

    pub fn is_idle(&self) -> bool {
        let mut st = self.lock();
        !st.sessions.iter().any(|s| s.shared)
            && st.pairing.current().is_none()
            && !st.channels.values().any(|e| e.device.is_some())
    }

    // ── addresses ───────────────────────────────────────────────────────

    pub fn refresh_addresses(&self) -> Vec<String> {
        let interfaces = (self.cfg.tuning.interfaces)();
        let mut st = self.lock();
        let tunnel = match &st.tunnel.info {
            TunnelInfo {
                status: TunnelStatus::Running,
                url: Some(url),
                ..
            } => Some(url.clone()),
            _ => None,
        };
        let next = addresses::collect(
            self.cfg.bind.ip(),
            self.port(),
            &interfaces,
            &self.cfg.hosts,
            tunnel.as_deref(),
        );
        if next != st.addresses {
            st.addresses = next.clone();
            for entry in st.channels.values().filter(|e| e.device.is_some()) {
                entry.send(Cmd::Addresses(next.clone()));
            }
        }
        next
    }

    // ── pairing ─────────────────────────────────────────────────────────

    pub fn open_pairing(&self, role: Role) -> Result<PairingTicket, Failure> {
        let addresses = self.refresh_addresses();
        if addresses.is_empty() {
            return Err(Failure(
                409,
                "no_addresses",
                "The gateway has no reachable address (no LAN, VPN, host, or tunnel).".into(),
            ));
        }
        let mut st = self.lock();
        let window = st.pairing.open(role);
        let (id, code, expires_at) = (
            window.id.clone(),
            window.code.clone(),
            window.expires_at.clone(),
        );
        let uri = PairingUri {
            public_key: self.public_key,
            code: code.clone(),
            name: self.identity.name.clone(),
            addresses: addresses.clone(),
        }
        .uri();
        let uri = match uri {
            Ok(uri) => uri,
            Err(e) => {
                st.pairing.cancel(&id);
                drop(st);
                self.pairing_bump();
                return Err(Failure(500, "internal", format!("{e:#}")));
            }
        };
        drop(st);
        self.pairing_bump();
        Ok(PairingTicket {
            window_id: id,
            role,
            formatted_code: format_code(&code).unwrap_or_else(|| code.clone()),
            code,
            uri,
            expires_at,
            addresses,
        })
    }

    pub fn pairing_status(&self, id: &str) -> Option<PairingStatus> {
        let mut st = self.lock();
        let expired = st.pairing.expire();
        let status = st.pairing.status(id);
        drop(st);
        if expired {
            self.pairing_bump();
        }
        status
    }

    pub fn pairing_deadline(&self, id: &str) -> Option<Instant> {
        self.lock().pairing.window_deadline(id)
    }

    pub fn cancel_pairing(&self, id: &str) -> bool {
        let done = self.lock().pairing.cancel(id);
        if done {
            self.pairing_bump();
        }
        done
    }

    /// Expires a due window; returns the next deadline, if a window is open.
    pub fn tick_pairing(&self) -> Option<Instant> {
        let mut st = self.lock();
        let expired = st.pairing.expire();
        let next = st.pairing.deadline();
        drop(st);
        if expired {
            self.pairing_bump();
        }
        next
    }

    // ── devices ─────────────────────────────────────────────────────────

    pub fn devices(&self, connected_only: bool) -> Vec<DeviceInfo> {
        let st = self.lock();
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for entry in st.channels.values() {
            if let Some((id, _)) = &entry.device {
                *counts.entry(id).or_default() += 1;
            }
        }
        st.devices
            .list()
            .iter()
            .map(|d| d.info(counts.get(d.id.as_str()).copied().unwrap_or(0)))
            .filter(|d| !connected_only || d.channels > 0)
            .collect()
    }

    pub fn rename_device(&self, id: &str, name: &str) -> Result<(), Failure> {
        if !valid_name(name) {
            return Err(Failure(400, "bad_request", "invalid device name".into()));
        }
        match self.lock().devices.rename(id, name) {
            Ok(true) => Ok(()),
            Ok(false) => Err(Failure(404, "not_found", "no device with that id".into())),
            Err(e) => Err(Failure(500, "internal", format!("{e:#}"))),
        }
    }

    /// Removes the device and closes its channels with 4012.
    pub fn revoke_device(&self, id: &str) -> Result<(), Failure> {
        let mut st = self.lock();
        let Some((hash, saved)) = st.devices.revoke(id) else {
            return Err(Failure(404, "not_found", "no device with that id".into()));
        };
        st.revoked.insert(id.to_owned(), hash);
        for entry in st.channels.values() {
            if entry.device.as_ref().is_some_and(|(d, _)| d == id) {
                entry.send(Cmd::Close(wrapper_protocol::CLOSE_DEVICE_REVOKED));
            }
        }
        drop(st);
        self.activity.notify_one();
        saved.map_err(|e| {
            Failure(
                500,
                "internal",
                format!("revoked for this run, but devices.json was not updated: {e:#}"),
            )
        })
    }

    /// `push.set` (section 4.5) from the device on `channel`.
    pub fn set_push(&self, channel: u64, push: Option<&Value>) -> Result<(), Refused> {
        let target = match push {
            None => None,
            Some(_) if self.cfg.push.is_none() => {
                return Err(Refused(
                    "forbidden",
                    "Notifications are turned off on this computer.",
                    0,
                ));
            }
            Some(push) => Some(PushTarget::from_message(push).ok_or(Refused(
                "bad_request",
                "Malformed notification settings.",
                0,
            ))?),
        };
        let mut st = self.lock();
        let device = st
            .channels
            .get(&channel)
            .and_then(|entry| entry.device.as_ref())
            .map(|(id, _)| id.clone());
        let stored = device.map(|id| st.devices.set_push(&id, target));
        match stored {
            Some(Ok(true)) => Ok(()),
            Some(Err(e)) => {
                log!(1; "could not store notification settings: {e:#}");
                Err(Refused(
                    "bad_request",
                    "Could not store notification settings.",
                    0,
                ))
            }
            _ => Err(Refused("unknown_device", "Unknown device.", 0)),
        }
    }

    /// The notification service no longer knows this token. A newer one stays.
    pub fn forget_push(&self, device_id: &str, target: &PushTarget) {
        let mut st = self.lock();
        let current = st
            .devices
            .list()
            .iter()
            .any(|d| d.id == device_id && d.push.as_ref() == Some(target));
        if current && let Err(e) = st.devices.set_push(device_id, None) {
            log!(1; "could not clear notification settings: {e:#}");
        }
    }

    pub fn flush_devices(&self) {
        if let Err(e) = self.lock().devices.flush() {
            log!(1; "could not save devices.json: {e:#}");
        }
    }

    // ── tunnel ──────────────────────────────────────────────────────────

    pub fn tunnel_info(&self) -> TunnelInfo {
        self.lock().tunnel.info.clone()
    }

    pub fn tunnel_update(&self, status: TunnelStatus, url: Option<String>, error: Option<String>) {
        {
            let mut st = self.lock();
            let info = &mut st.tunnel.info;
            if info.status != status || info.error != error {
                match &error {
                    Some(e) => log!("tunnel {status:?}: {e}"),
                    None => log!(3; "tunnel {status:?}"),
                }
            }
            info.status = status;
            info.url = url;
            info.error = error;
        }
        self.refresh_addresses();
    }

    /// `cloudflared` reaches the gateway on 127.0.0.1, so a bind to one
    /// specific non-loopback address cannot be tunneled.
    fn tunnel_reachable(&self) -> bool {
        let ip = self.cfg.bind.ip();
        ip.is_unspecified() || ip.is_loopback()
    }

    pub async fn set_tunnel(
        self: &std::sync::Arc<Self>,
        enabled: bool,
    ) -> Result<TunnelInfo, Failure> {
        {
            let mut st = self.lock();
            if st.tunnel.toggling {
                return Err(Failure(
                    409,
                    "unavailable",
                    "a tunnel change is in progress".into(),
                ));
            }
            if enabled && (st.tunnel.task.is_some() || st.stopping) {
                return Ok(st.tunnel.info.clone());
            }
            st.tunnel.toggling = true;
        }
        let result = if enabled {
            self.start_tunnel().await
        } else {
            self.stop_tunnel().await;
            Ok(self.tunnel_info())
        };
        self.lock().tunnel.toggling = false;
        self.activity.notify_one();
        result
    }

    async fn start_tunnel(self: &std::sync::Arc<Self>) -> Result<TunnelInfo, Failure> {
        if !self.tunnel_reachable() {
            return Err(Failure(
                409,
                "not_configured",
                format!(
                    "the gateway is bound to {}; a tunnel needs 0.0.0.0 or 127.0.0.1",
                    self.cfg.bind.ip()
                ),
            ));
        }
        let resolve = self.cfg.cloudflared;
        let dir = self.cfg.data_dir.clone();
        let found = tokio::task::spawn_blocking(move || resolve(&dir))
            .await
            .map_err(anyhow::Error::from)
            .and_then(|r| r);
        let binary = match found {
            Ok(Some(path)) => path,
            Ok(None) => {
                let message = "no verified cloudflared is available".to_owned();
                self.tunnel_update(TunnelStatus::Error, None, Some(message.clone()));
                return Err(Failure(409, "unavailable", message));
            }
            Err(e) => {
                let message = format!("cloudflared could not be resolved: {e:#}");
                self.tunnel_update(TunnelStatus::Error, None, Some(message.clone()));
                return Err(Failure(409, "unavailable", message));
            }
        };
        let mut st = self.lock();
        if st.stopping {
            return Err(Failure(
                409,
                "unavailable",
                "the gateway is stopping".into(),
            ));
        }
        let (stop_tx, stop_rx) = oneshot::channel();
        let task = tokio::spawn(crate::tunnel::supervise(self.clone(), binary, stop_rx));
        st.tunnel.task = Some((stop_tx, task));
        st.tunnel.info = TunnelInfo {
            status: TunnelStatus::Starting,
            url: None,
            error: None,
            enabled: true,
        };
        Ok(st.tunnel.info.clone())
    }

    pub fn tunnel_toggling(&self) -> bool {
        self.lock().tunnel.toggling
    }

    pub async fn stop_tunnel(&self) {
        let task = self.lock().tunnel.task.take();
        if let Some((stop, mut handle)) = task {
            let _ = stop.send(());
            let wait = self.cfg.tuning.tunnel.kill_grace + Duration::from_secs(2);
            if tokio::time::timeout(wait, &mut handle).await.is_err() {
                handle.abort();
            }
        }
        self.lock().tunnel.info = TunnelInfo {
            status: TunnelStatus::Off,
            url: None,
            error: None,
            enabled: false,
        };
        self.refresh_addresses();
    }

    // ── lifecycle ───────────────────────────────────────────────────────

    pub fn status(&self) -> GatewayStatus {
        let addresses = self.refresh_addresses();
        let devices = self.devices(true);
        let mut st = self.lock();
        let pairing = match st.pairing.current() {
            Some(w) => PairingInfo {
                open: true,
                role: Some(w.role),
                expires_at: Some(w.expires_at.clone()),
            },
            None => PairingInfo {
                open: false,
                role: None,
                expires_at: None,
            },
        };
        let sessions = st
            .sessions
            .iter()
            .filter(|s| s.shared)
            .map(|s| SessionInfo {
                id: s.id.clone(),
                title: title(s),
                cwd: s.cwd.clone(),
                created_at: s.created_at.clone(),
                guest_input: s.guest_input,
                channels: st
                    .channels
                    .values()
                    .filter(|e| e.session.as_deref() == Some(&s.id))
                    .count(),
            })
            .collect();
        GatewayStatus {
            pid: std::process::id(),
            version: VERSION.to_owned(),
            gateway_id: self.identity.id.clone(),
            name: self.identity.name.clone(),
            public_key: self.identity.public_b64.clone(),
            port: self.port(),
            bind: self.cfg.bind.ip().to_string(),
            started_at: self.cfg.started_at.clone(),
            addresses,
            tunnel: st.tunnel.info.clone(),
            pairing,
            devices,
            sessions,
        }
    }

    pub fn request_stop(&self) {
        self.stop.notify_one();
    }

    pub fn begin_shutdown(&self) {
        self.lock().stopping = true;
        self.shutdown.send_replace(true);
        for entry in self.lock().channels.values() {
            entry.send(Cmd::Close(wrapper_protocol::CLOSE_SHUTTING_DOWN));
        }
    }

    pub fn channel_count(&self) -> usize {
        self.lock().channels.len()
    }
}
