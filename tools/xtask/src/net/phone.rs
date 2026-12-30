//! A phone: pairs, opens the only session, and shows it.

use anyhow::{Context, Result, bail, ensure};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::time::{Duration, Instant};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};
use wrapper_protocol::{CHANNEL_PATH, Pairing, Transport, initiate};
use wrapper_terminal::{Size, screen::Terminal};

const PATIENCE: Duration = Duration::from_secs(120);

struct Channel {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    noise: Transport,
}

impl Channel {
    async fn connect(address: SocketAddr, key: &[u8; 32]) -> Result<Channel> {
        let (mut socket, _) = connect_async(format!("ws://{address}{CHANNEL_PATH}")).await?;
        let (initiator, first) = initiate(key)?;
        socket.send(Message::Binary(first.into())).await?;
        loop {
            match socket.next().await.context("no handshake")?? {
                Message::Binary(reply) => {
                    let noise = initiator.finish(&reply)?;
                    return Ok(Channel { socket, noise });
                }
                Message::Close(_) => bail!("refused"),
                _ => {}
            }
        }
    }

    async fn send(&mut self, value: Value) -> Result<()> {
        for part in self.noise.encode(&value)? {
            self.socket.send(Message::Binary(part.into())).await?;
        }
        Ok(())
    }

    async fn receive(&mut self) -> Result<Value> {
        loop {
            match self.socket.next().await.context("the connection ended")?? {
                Message::Binary(part) => {
                    if let Some(value) = self.noise.receive(&part)? {
                        return Ok(value);
                    }
                }
                Message::Close(frame) => bail!("closed: {frame:?}"),
                _ => {}
            }
        }
    }

    async fn reply(&mut self, kind: &str) -> Result<Value> {
        loop {
            let value = self.receive().await?;
            ensure!(value["t"] != "error", "{value}");
            if value["t"] == kind {
                return Ok(value);
            }
        }
    }
}

pub struct Phone {
    channel: Channel,
    address: SocketAddr,
    key: [u8; 32],
    login: Value,
    size: Size,
    synchronized: bool,
    session: String,
    terminal: Terminal,
    seq: u64,
    parts: String,
    /// Frames that drew something.
    pub messages: u64,
}

impl Phone {
    pub async fn pair(
        uri: &str,
        address: SocketAddr,
        size: Size,
        synchronized: bool,
    ) -> Result<Phone> {
        let pairing = Pairing::parse(uri)?;
        let mut channel = Channel::connect(address, &pairing.public_key).await?;
        channel
            .send(json!({ "t": "pair", "code": pairing.code,
                "device": { "name": "Measured phone", "platform": "ios" } }))
            .await?;
        let paired = channel.reply("paired").await?;
        Ok(Phone {
            channel,
            address,
            key: pairing.public_key,
            login: json!({ "t": "auth", "deviceId": paired["deviceId"], "token": paired["token"] }),
            size,
            synchronized,
            session: String::new(),
            terminal: Terminal::new(size),
            seq: 0,
            parts: String::new(),
            messages: 0,
        })
    }

    pub async fn open(&mut self) -> Result<()> {
        if self.session.is_empty() {
            self.channel
                .send(json!({ "t": "sessions.list", "id": 1 }))
                .await?;
            let list = self.channel.reply("sessions").await?;
            let id = list["sessions"][0]["id"].as_str().context("no session")?;
            self.session = id.to_owned();
        }
        let size = json!({ "cols": self.size.cols, "rows": self.size.rows });
        let mut open = json!({ "t": "session.open", "id": 2, "sessionId": self.session });
        if self.synchronized {
            open["screen"] = json!({ "seq": self.seq, "size": size });
        }
        self.channel.send(open).await?;
        let ready = self.channel.reply("session.ready").await?;
        ensure!(
            self.synchronized == (ready["screen"] == true),
            "unexpected {ready}"
        );
        if !self.synchronized {
            self.send(json!({ "type": "resize", "size": size })).await?;
        }
        Ok(())
    }

    pub async fn reconnect(&mut self) -> Result<()> {
        self.channel = Channel::connect(self.address, &self.key).await?;
        self.channel.send(self.login.clone()).await?;
        self.channel.reply("ready").await?;
        if !self.synchronized {
            self.terminal = Terminal::new(self.size);
        }
        self.parts.clear();
        self.open().await
    }

    async fn send(&mut self, mut frame: Value) -> Result<()> {
        frame["sessionId"] = self.session.clone().into();
        frame["protocolVersion"] = 1.into();
        self.channel.send(frame).await
    }

    pub async fn key(&mut self, text: &str) -> Result<()> {
        self.send(json!({ "type": "input", "data": text })).await
    }

    pub fn text(&mut self) -> Vec<String> {
        self.terminal.screen(0).text()
    }

    pub fn cursor(&mut self) -> (usize, usize) {
        self.terminal.screen(0).cursor()
    }

    async fn step(&mut self) -> Result<()> {
        let frame = self.channel.receive().await?;
        ensure!(frame["t"] != "error" && frame["type"] != "error", "{frame}");
        let data = frame["data"].as_str().unwrap_or_default();
        match frame["type"].as_str() {
            Some("output") => {
                self.terminal.feed(data.as_bytes());
                self.messages += 1;
            }
            Some("screen") => {
                ensure!(
                    frame["base"] == 0 || frame["base"] == self.seq,
                    "a screen that does not fit"
                );
                self.parts += data;
                if frame["last"] == true {
                    self.terminal
                        .feed(std::mem::take(&mut self.parts).as_bytes());
                    self.messages += 1;
                    self.seq = frame["seq"].as_u64().context("seq")?;
                    self.send(json!({ "type": "screen.ack", "seq": self.seq }))
                        .await?;
                }
            }
            Some("session.closed") => bail!("the session ended"),
            _ => {}
        }
        Ok(())
    }

    pub async fn until(&mut self, mut done: impl FnMut(&mut Phone) -> bool) -> Result<()> {
        timeout(PATIENCE, async {
            while !done(self) {
                // The program may finish without drawing anything more.
                if let Ok(result) = timeout(Duration::from_millis(100), self.step()).await {
                    result?;
                }
            }
            Ok(())
        })
        .await
        .context("took too long")?
    }

    /// Follows the session for `time`; returns the longest wait for a frame.
    pub async fn listen(&mut self, time: Duration) -> Result<Duration> {
        let end = Instant::now() + time;
        let mut last = Instant::now();
        let mut longest = Duration::ZERO;
        while let Ok(result) =
            timeout(end.saturating_duration_since(Instant::now()), self.step()).await
        {
            result?;
            longest = longest.max(last.elapsed());
            last = Instant::now();
        }
        Ok(longest)
    }
}
