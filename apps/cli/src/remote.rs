//! Another computer is a device, just like the phone. Race connections, not
//! pairing codes: only one authenticated Noise channel gets to send `pair`.

use crate::{config, paths::Paths, ui};
use anyhow::{Context, Result, bail, ensure};
use futures_util::{SinkExt, StreamExt, future::join_all, stream::FuturesUnordered};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{self, BufRead, Read};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep, sleep_until, timeout};
use tokio_tungstenite::tungstenite::{Bytes, Message, protocol::WebSocketConfig};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async_with_config};
use wrapper_protocol::{
    CHANNEL_PATH, CLOSE_DEVICE_REVOKED, CLOSE_SESSION_ENDED, CLOSE_SESSION_UNSHARED, MAX_ADDRESSES,
    MAX_FRAGMENT, MAX_URI_LEN, Pairing, Transport, canonical_address, initiate, parse_control,
    private_address, valid_frame, valid_name,
};
use wrapper_state::{lock_file, private_dir, read_private, write_private};
use wrapper_terminal::{Incoming, Size};

const OPEN: Duration = Duration::from_secs(10);
/// A quiet connection is asked for a sign of life, then given up.
const QUIET: Duration = Duration::from_secs(5);
const DEAD: Duration = Duration::from_secs(15);
/// Waits between attempts to reconnect. The last one repeats.
const RETRY: [u64; 6] = [0, 1, 2, 4, 8, 15];
type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
type Remotes = BTreeMap<String, Saved>;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Saved {
    public_key: [u8; 32],
    gateway_id: String,
    addresses: Vec<String>,
    device_id: String,
    token: String,
}

fn load(paths: &Paths) -> Result<Remotes> {
    Ok(read_private(&paths.config.join("remotes.json"))?.unwrap_or_default())
}

/// `change` returns whether there is anything to write.
fn edit(paths: &Paths, change: impl FnOnce(&mut Remotes) -> Result<bool>) -> Result<()> {
    private_dir(&paths.config)?;
    let lock = lock_file(&paths.config.join("remotes.lock"))?;
    lock.lock()?;
    let mut records = load(paths)?;
    if change(&mut records)? {
        write_private(&paths.config.join("remotes.json"), &records)?;
    }
    Ok(())
}

fn save(paths: &Paths, name: &str, record: &Saved) -> Result<()> {
    edit(paths, |records| {
        ensure!(
            records
                .get(name)
                .is_none_or(|r| r.public_key == record.public_key),
            "that name belongs to another gateway; specify a different --name"
        );
        records.insert(name.into(), record.clone());
        Ok(true)
    })
}

/// An attached session keeps receiving addresses. It must not bring back a
/// pairing that was removed or replaced in the meantime.
fn update_addresses(paths: &Paths, name: &str, record: &Saved) -> Result<()> {
    edit(paths, |records| {
        let Some(current) = records
            .get_mut(name)
            .filter(|r| r.public_key == record.public_key && r.device_id == record.device_id)
        else {
            return Ok(false);
        };
        current.addresses.clone_from(&record.addresses);
        Ok(true)
    })
}

pub fn list(paths: &Paths, json: bool) -> Result<()> {
    let records = load(paths)?;
    if json {
        // The token stays in the private file.
        let list: Vec<_> = records
            .iter()
            .map(|(name, r)| {
                json!({
                    "name": name,
                    "gatewayId": r.gateway_id,
                    "deviceId": r.device_id,
                    "addresses": r.addresses,
                })
            })
            .collect();
        return crate::print_json(&list);
    }
    if records.is_empty() {
        println!("No paired computers. Run `wrapper remote add -`.");
    }
    for (name, record) in records {
        println!(
            "{}  {}",
            ui::label(&name),
            ui::label(&record.addresses.join(" · "))
        );
    }
    Ok(())
}

pub fn remove(paths: &Paths, name: &str, yes: bool) -> Result<()> {
    const UNKNOWN: &str = "unknown computer; run `wrapper remote list`";
    ensure!(load(paths)?.contains_key(name), UNKNOWN);
    let shown = ui::label(name);
    if !yes && !ui::confirm(&format!("Forget {shown} and delete its credential?"))? {
        return Ok(());
    }
    let mut device = String::new();
    edit(paths, |records| {
        device = records.remove(name).context(UNKNOWN)?.device_id;
        Ok(true)
    })?;
    println!(
        "Removed {shown}. To revoke this computer there too, run `wrapper devices revoke {}` on it.",
        ui::label(&device)
    );
    Ok(())
}

/// The gateway's last word: a new connection would not change it.
#[derive(Debug)]
struct Refused(String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

struct Channel {
    socket: Socket,
    noise: Transport,
}

async fn binary(socket: &mut Socket) -> Result<Bytes> {
    loop {
        match socket.next().await.context("gateway disconnected")?? {
            Message::Binary(data) => return Ok(data),
            Message::Ping(_) => socket.flush().await?,
            Message::Pong(_) => {}
            Message::Close(frame) => {
                let code = frame.map(|f| u16::from(f.code));
                bail!(Refused(
                    match code {
                        Some(CLOSE_SESSION_UNSHARED) => "the session was unshared",
                        Some(CLOSE_DEVICE_REVOKED) => "this device was revoked",
                        Some(CLOSE_SESSION_ENDED) => "session ended",
                        _ => bail!("the gateway closed the channel"),
                    }
                    .into()
                ));
            }
            _ => bail!("expected a binary gateway message"),
        }
    }
}

impl Channel {
    async fn handshake(address: &str, key: &[u8; 32]) -> Result<Self> {
        let address = canonical_address(address)?;
        if !private_address(&address) {
            sleep(Duration::from_millis(400)).await;
        }
        let limit = Some(MAX_FRAGMENT + 17);
        let cfg = WebSocketConfig::default()
            .max_message_size(limit)
            .max_frame_size(limit);
        let (mut socket, _) =
            connect_async_with_config(format!("{address}{CHANNEL_PATH}"), Some(cfg), true).await?;
        let (initiator, first) = initiate(key)?;
        socket.send(Message::Binary(first.into())).await?;
        let noise = initiator.finish(&binary(&mut socket).await?)?;
        Ok(Self { socket, noise })
    }

    async fn send(&mut self, message: &Value) -> Result<()> {
        for fragment in self.noise.encode(message)? {
            self.socket.send(Message::Binary(fragment.into())).await?;
        }
        Ok(())
    }

    async fn recv(&mut self) -> Result<Value> {
        loop {
            let fragment = binary(&mut self.socket).await?;
            let Some(value) = self.noise.receive(&fragment)? else {
                continue;
            };
            if value["t"].is_string() {
                let msg = parse_control(&value).context("malformed gateway control message")?;
                match msg["t"].as_str() {
                    Some("ping") => {
                        let mut pong = json!({"t":"pong"});
                        if let Some(id) = msg.get("id") {
                            pong["id"] = id.clone();
                        }
                        self.send(&pong).await?;
                    }
                    Some("pong") => {}
                    _ => return Ok(msg),
                }
            } else {
                ensure!(value["type"].is_string(), "unknown gateway message");
                if valid_frame(&value) {
                    return Ok(value);
                }
            }
        }
    }

    async fn request(&mut self, msg: Value, reply: &str, peer: &mut Peer<'_>) -> Result<Value> {
        timeout(OPEN, async {
            self.send(&msg).await?;
            loop {
                let value = self.recv().await?;
                if value["t"] == "addresses" {
                    peer.addresses(&value)?;
                    continue;
                }
                check_error(&value)?;
                ensure!(
                    value["t"] == reply && value["id"] == msg["id"],
                    "unexpected reply to {reply}"
                );
                return Ok(value);
            }
        })
        .await
        .context("gateway request timed out")?
    }
}

fn check_error(value: &Value) -> Result<()> {
    if value["t"] == "error" {
        let message = ui::label(value["message"].as_str().unwrap_or_default());
        let text = format!("gateway: {message} ({})", value["code"]);
        ensure!(value["code"] != "rate_limited", text);
        bail!(Refused(text));
    }
    Ok(())
}

/// For an existing pairing race all the way through `auth`. For a new
/// pairing stop at the handshake; dropping the other futures closes them.
async fn connect(
    addresses: &[String],
    key: &[u8; 32],
    saved: Option<&Saved>,
) -> Result<(Channel, Option<Value>)> {
    ensure!(
        !addresses.is_empty() && addresses.len() <= MAX_ADDRESSES,
        "no usable gateway addresses; pair again"
    );
    let mut attempts = FuturesUnordered::new();
    for address in addresses {
        attempts.push(timeout(OPEN, async move {
            let mut channel = Channel::handshake(address, key).await?;
            let response = if let Some(saved) = saved {
                channel
                    .send(&json!({"t":"auth","token":saved.token,"deviceId":saved.device_id}))
                    .await?;
                let msg = channel.recv().await?;
                if msg["t"] != "error" {
                    ensure!(
                        msg["t"] == "ready" && msg["gateway"]["id"] == saved.gateway_id,
                        "unexpected gateway identity"
                    );
                }
                Some(msg)
            } else {
                None
            };
            anyhow::Ok((channel, response))
        }));
    }
    let mut failure = None;
    while let Some(attempt) = attempts.next().await {
        if let Ok(Ok((channel, reply))) = attempt {
            if reply.as_ref().is_some_and(|v| v["t"] == "error") {
                failure = Some((channel, reply));
            } else {
                return Ok((channel, reply));
            }
        }
    }
    failure.context(
        "could not reach the paired computer; check its network or scan a new pairing link",
    )
}

struct Peer<'a> {
    paths: &'a Paths,
    name: &'a str,
    saved: Saved,
}

impl Peer<'_> {
    fn addresses(&mut self, reply: &Value) -> Result<()> {
        let addresses: Vec<String> = serde_json::from_value(reply["addresses"].clone())?;
        if addresses != self.saved.addresses {
            self.saved.addresses = addresses;
            update_addresses(self.paths, self.name, &self.saved)?;
        }
        Ok(())
    }
}

pub async fn add(paths: &Paths, link: &str, alias: Option<&str>) -> Result<()> {
    let mut stdin = String::new();
    let uri = if link == "-" {
        if ui::interactive() {
            eprintln!("Paste the private pairing link and press Enter:");
        }
        io::stdin()
            .lock()
            .take((MAX_URI_LEN * 4 + 1) as u64)
            .read_line(&mut stdin)?;
        stdin.trim_end()
    } else {
        link
    };
    let pairing = Pairing::parse(uri)?;
    let name = alias.unwrap_or(&pairing.name);
    ensure!(valid_name(name), "invalid computer name");
    let mut saved = load(paths)?;
    if let Some(mut known) = saved.remove(name) {
        ensure!(
            known.public_key == pairing.public_key,
            "a different computer already uses this name; use --name, or `wrapper remote remove` it first"
        );
        let (_, response) = connect(&pairing.addresses, &known.public_key, Some(&known)).await?;
        let reply = response.context("missing authentication response")?;
        if reply["t"] == "ready" {
            known.addresses = serde_json::from_value(reply["addresses"].clone())?;
            save(paths, name, &known)?;
            println!("Already paired with {name}. Updated its addresses.");
            return Ok(());
        }
        if !matches!(reply["code"].as_str(), Some("unknown_device" | "revoked")) {
            check_error(&reply)?;
        }
    }
    let (mut channel, _) = connect(&pairing.addresses, &pairing.public_key, None).await?;
    let reply = timeout(OPEN, async {
        channel
            .send(&json!({"t":"pair","code":pairing.code,
            "device":{"name":config::hostname(),"platform":"cli","app":env!("CARGO_PKG_VERSION")}}))
            .await?;
        channel.recv().await
    })
    .await
    .context("pairing timed out")??;
    check_error(&reply)?;
    ensure!(reply["t"] == "paired", "expected pairing confirmation");
    let record = Saved {
        public_key: pairing.public_key,
        gateway_id: serde_json::from_value(reply["gateway"]["id"].clone())?,
        addresses: serde_json::from_value(reply["addresses"].clone())?,
        device_id: serde_json::from_value(reply["deviceId"].clone())?,
        token: serde_json::from_value(reply["token"].clone())?,
    };
    save(paths, name, &record)?;
    println!("Paired with {name}. Run `wrapper attach --remote {name:?}`.");
    Ok(())
}

pub async fn attach(
    paths: &Paths,
    name: &str,
    id: Option<&str>,
    prefix: u8,
    hud: bool,
) -> Result<i32> {
    let saved = load(paths)?.remove(name).context(
        "unknown computer; run `wrapper remote list`, or pair it with `wrapper remote add`",
    )?;
    let (mut channel, ready) = connect(&saved.addresses, &saved.public_key, Some(&saved)).await?;
    let ready = ready.context("missing authentication response")?;
    check_error(&ready)?;
    let mut peer = Peer { paths, name, saved };
    peer.addresses(&ready)?;
    let list = channel
        .request(json!({"t":"sessions.list","id":1}), "sessions", &mut peer)
        .await?;
    let sessions = list["sessions"]
        .as_array()
        .context("invalid session list")?;
    let session = ui::select(
        sessions,
        id,
        |s| s["id"].as_str().unwrap_or_default(),
        |s| {
            format!(
                "{} · {}",
                s["title"].as_str().unwrap_or_default(),
                s["cwd"].as_str().unwrap_or_default()
            )
        },
    )?;
    let id = session["id"].as_str().context("missing session id")?;
    let mut attached = Attached {
        id,
        peer,
        seq: 0,
        size: wrapper_terminal::window(),
    };
    let screen = attached.open(&mut channel).await?;

    let (incoming, rx) = mpsc::channel(32);
    let (tx, mut outgoing) = mpsc::channel(32);
    let bridge = async move {
        loop {
            let ended = attached.relay(&mut channel, &incoming, &mut outgoing).await;
            match ended {
                Err(e) if screen && !e.is::<Refused>() => {}
                ended => return ended,
            }
            if incoming.send(Incoming::Lost).await.is_err() {
                return Ok(());
            }
            match attached.reconnect(&mut outgoing).await? {
                Some(new) => channel = new,
                None => return Ok(()),
            }
        }
    };
    let (viewer, result) = tokio::join!(wrapper_terminal::view(id, prefix, hud, rx, tx), bridge);
    result?;
    viewer
}

/// The shared sessions of every paired computer, by its name. All of them are
/// asked at once, so one that is off holds up the others for one timeout.
pub async fn sessions(paths: &Paths) -> Result<Vec<(String, Result<Vec<Value>>)>> {
    let asked = load(paths)?.into_iter().map(|(name, saved)| async move {
        let sessions = timeout(OPEN, listed(paths, &name, saved)).await;
        let sessions = sessions
            .context("could not reach the computer")
            .and_then(|s| s);
        (name, sessions)
    });
    Ok(join_all(asked).await)
}

async fn listed(paths: &Paths, name: &str, saved: Saved) -> Result<Vec<Value>> {
    let (mut channel, ready) = connect(&saved.addresses, &saved.public_key, Some(&saved)).await?;
    let ready = ready.context("missing authentication response")?;
    check_error(&ready)?;
    let mut peer = Peer { paths, name, saved };
    peer.addresses(&ready)?;
    let mut list = channel
        .request(json!({"t":"sessions.list","id":1}), "sessions", &mut peer)
        .await?;
    serde_json::from_value(list["sessions"].take()).context("invalid session list")
}

struct Attached<'a> {
    id: &'a str,
    peer: Peer<'a>,
    /// The last screen the viewer confirmed.
    seq: u64,
    /// The size of this terminal, if the session is shown in one.
    size: Option<Size>,
}

impl Attached<'_> {
    /// Returns whether the host sends a synchronized screen.
    async fn open(&mut self, channel: &mut Channel) -> Result<bool> {
        let mut request = json!({"t":"session.open","sessionId":self.id,"id":2});
        if let Some(size) = self.size {
            request["screen"] = json!({"seq":self.seq,"size":{"cols":size.cols,"rows":size.rows}});
        }
        let ready = channel
            .request(request, "session.ready", &mut self.peer)
            .await?;
        ensure!(
            ready["sessionId"] == self.id,
            "gateway opened the wrong session"
        );
        Ok(ready["screen"] == true)
    }

    /// Carries frames both ways. `Ok` when the viewer or the session is done.
    async fn relay(
        &mut self,
        channel: &mut Channel,
        incoming: &mpsc::Sender<Incoming>,
        outgoing: &mut mpsc::Receiver<Value>,
    ) -> Result<()> {
        let mut heard = Instant::now();
        let mut asked = false;
        loop {
            let limit = heard + if asked { DEAD } else { QUIET };
            tokio::select! {
                out = outgoing.recv() => {
                    let Some(frame) = out else { return Ok(()) };
                    self.remember(&frame);
                    timeout(OPEN, channel.send(&frame)).await??;
                    if frame["type"] == "detach" { return Ok(()); }
                }
                reply = channel.recv() => {
                    let frame = reply?;
                    (heard, asked) = (Instant::now(), false);
                    if frame["t"] == "addresses" {
                        self.peer.addresses(&frame)?;
                    } else {
                        check_error(&frame)?;
                        if frame["sessionId"] == self.id && frame["type"].is_string() {
                            let closed = frame["type"] == "session.closed";
                            let sent = timeout(OPEN, incoming.send(Incoming::Frame(frame))).await?;
                            if sent.is_err() || closed { return Ok(()); }
                        }
                    }
                }
                () = sleep_until(limit) => {
                    ensure!(!asked, "the connection was lost");
                    asked = true;
                    timeout(OPEN, channel.send(&json!({"t":"ping"}))).await??;
                }
            }
        }
    }

    fn remember(&mut self, frame: &Value) {
        if frame["type"] == "screen.ack" {
            self.seq = frame["seq"].as_u64().unwrap_or_default();
        } else if frame["type"] == "resize" {
            self.size = serde_json::from_value(frame["size"].clone())
                .ok()
                .and_then(|v: Value| Size::from_json(&v));
        }
    }

    /// `None` when the person gave up. Typing is not kept for later: nobody
    /// can see what it would do.
    async fn reconnect(&mut self, outgoing: &mut mpsc::Receiver<Value>) -> Result<Option<Channel>> {
        for wait in RETRY.into_iter().chain(std::iter::repeat(RETRY[5])) {
            let saved = &self.peer.saved.clone();
            let attempt = async {
                sleep(Duration::from_secs(wait)).await;
                connect(&saved.addresses, &saved.public_key, Some(saved)).await
            };
            tokio::pin!(attempt);
            let mut frames = Vec::new();
            let connected = loop {
                tokio::select! {
                    out = outgoing.recv() => match out {
                        Some(frame) if frame["type"] != "detach" => frames.push(frame),
                        _ => return Ok(None),
                    },
                    connected = &mut attempt => break connected,
                }
            };
            frames.iter().for_each(|frame| self.remember(frame));
            let opened = async {
                let (mut channel, ready) = connected?;
                let ready = ready.context("missing authentication response")?;
                check_error(&ready)?;
                self.peer.addresses(&ready)?;
                self.open(&mut channel).await?;
                anyhow::Ok(channel)
            };
            match opened.await {
                Ok(channel) => return Ok(Some(channel)),
                Err(e) if e.is::<Refused>() => return Err(e),
                Err(_) => {}
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_addresses_never_restore_a_removed_or_replaced_pairing() {
        let temp = tempfile::tempdir().unwrap();
        let paths = Paths {
            state: temp.path().join("state"),
            config: temp.path().join("config"),
            dev: false,
        };
        let mut old = Saved {
            public_key: [1; 32],
            gateway_id: "gw".into(),
            addresses: vec!["ws://127.0.0.1:1".into()],
            device_id: "dev_old".into(),
            token: "old".into(),
        };
        save(&paths, "work", &old).unwrap();
        old.addresses = vec!["ws://127.0.0.1:2".into()];
        update_addresses(&paths, "work", &old).unwrap();
        assert_eq!(load(&paths).unwrap()["work"].addresses, old.addresses);

        remove(&paths, "work", true).unwrap();
        update_addresses(&paths, "work", &old).unwrap();
        assert!(load(&paths).unwrap().is_empty());

        let mut new = old.clone();
        new.device_id = "dev_new".into();
        new.token = "new".into();
        new.addresses = vec!["ws://127.0.0.1:3".into()];
        save(&paths, "work", &new).unwrap();
        update_addresses(&paths, "work", &old).unwrap();
        let current = load(&paths).unwrap().remove("work").unwrap();
        assert_eq!(
            (current.token, current.addresses),
            (new.token, new.addresses)
        );
    }
}
