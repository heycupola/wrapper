//! A bounded send queue in front of one WebSocket sink. The owner never
//! waits on the network: it queues, and a writer task drains. Passing the
//! byte bound means the peer is too slow, and the owner closes with `4008`.

use axum::extract::ws as ax;
use futures_util::{Sink, SinkExt};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite as ts;

/// How long a close frame may take to leave before the socket is just dropped.
const CLOSE_WAIT: Duration = Duration::from_secs(1);

pub(crate) trait WsMessage: Send + 'static {
    fn size(&self) -> usize;
    fn close(code: u16) -> Self;
}

impl WsMessage for ax::Message {
    fn size(&self) -> usize {
        match self {
            ax::Message::Text(t) => t.len(),
            ax::Message::Binary(b) | ax::Message::Ping(b) | ax::Message::Pong(b) => b.len(),
            ax::Message::Close(_) => 2,
        }
    }

    fn close(code: u16) -> Self {
        ax::Message::Close(Some(ax::CloseFrame {
            code,
            reason: reason(code).into(),
        }))
    }
}

impl WsMessage for ts::Message {
    fn size(&self) -> usize {
        self.len()
    }

    fn close(code: u16) -> Self {
        ts::Message::Close(Some(ts::protocol::CloseFrame {
            code: code.into(),
            reason: reason(code).into(),
        }))
    }
}

fn reason(code: u16) -> &'static str {
    match code {
        1001 => "gateway shutting down",
        4001 => "session ended",
        4002 => "protocol error",
        4003 => "unauthorized",
        4008 => "timed out or rate limited",
        4011 => "session unshared",
        4012 => "device revoked",
        _ => "",
    }
}

enum Item<M> {
    Send(M),
    Close(u16),
}

pub(crate) struct Outbox<M> {
    tx: mpsc::UnboundedSender<Item<M>>,
    queued: Arc<AtomicUsize>,
    limit: usize,
    abort: Option<oneshot::Sender<u16>>,
    task: JoinHandle<()>,
}

impl<M: WsMessage> Outbox<M> {
    pub fn spawn<S>(sink: S, limit: usize) -> Outbox<M>
    where
        S: Sink<M> + Unpin + Send + 'static,
    {
        let (tx, rx) = mpsc::unbounded_channel();
        let (abort, abort_rx) = oneshot::channel();
        let queued = Arc::new(AtomicUsize::new(0));
        let task = tokio::spawn(write(sink, rx, queued.clone(), abort_rx));
        Outbox {
            tx,
            queued,
            limit,
            abort: Some(abort),
            task,
        }
    }

    /// False when the bound would be passed (or the socket is gone); nothing is queued then.
    pub fn push(&self, message: M) -> bool {
        let size = message.size();
        if self.queued.load(Ordering::Relaxed) + size > self.limit {
            return false;
        }
        self.queued.fetch_add(size, Ordering::Relaxed);
        self.tx.send(Item::Send(message)).is_ok()
    }

    /// Close after everything already queued.
    pub fn close(&self, code: u16) {
        let _ = self.tx.send(Item::Close(code));
    }

    /// Close now, dropping whatever is still queued.
    pub fn abort(&mut self, code: u16) {
        if let Some(abort) = self.abort.take() {
            let _ = abort.send(code);
        }
    }

    /// Resolves once the writer has stopped (socket error or close sent).
    pub async fn stopped(&self) {
        self.tx.closed().await;
    }

    /// Lets the writer drain for at most `wait`, then drops the socket.
    pub async fn finish(self, wait: Duration) {
        let Outbox {
            tx,
            abort,
            mut task,
            ..
        } = self;
        drop(tx);
        if tokio::time::timeout(wait, &mut task).await.is_err() {
            task.abort();
        }
        drop(abort);
    }
}

async fn write<M, S>(
    mut sink: S,
    mut rx: mpsc::UnboundedReceiver<Item<M>>,
    queued: Arc<AtomicUsize>,
    mut abort: oneshot::Receiver<u16>,
) where
    M: WsMessage,
    S: Sink<M> + Unpin,
{
    let mut abortable = true;
    loop {
        let item = tokio::select! {
            biased;
            code = &mut abort, if abortable => match code {
                Ok(code) => Item::Close(code),
                Err(_) => {
                    abortable = false;
                    continue;
                }
            },
            item = rx.recv() => match item {
                Some(item) => item,
                None => break,
            },
        };
        let message = match item {
            Item::Close(code) => {
                let _ = tokio::time::timeout(CLOSE_WAIT, sink.send(M::close(code))).await;
                break;
            }
            Item::Send(message) => message,
        };
        let size = message.size();
        let sent = tokio::select! {
            biased;
            code = &mut abort, if abortable => Err(code),
            sent = sink.send(message) => Ok(sent.is_ok()),
        };
        queued.fetch_sub(size, Ordering::Relaxed);
        match sent {
            Ok(true) => {}
            Ok(false) => break,
            Err(Ok(code)) => {
                let _ = tokio::time::timeout(CLOSE_WAIT, sink.send(M::close(code))).await;
                break;
            }
            Err(Err(_)) => abortable = false,
        }
    }
    rx.close();
    let _ = tokio::time::timeout(CLOSE_WAIT, sink.close()).await;
}
