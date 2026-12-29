//! A TCP link with delay, loss and a data rate, between two programs on this
//! computer. It does what TCP makes of a bad network: nothing arrives out of
//! order, and everything behind a lost packet waits for it.

use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

const PACKET: usize = 1400;
/// Packets on their way. A sender that has more waits, as with TCP.
const WINDOW: usize = 24;

#[derive(Clone, Copy, Debug)]
pub struct Conditions {
    /// There and back.
    pub round_trip: Duration,
    /// Share of packets that get lost, from 0 to 1.
    pub loss: f64,
}

impl Conditions {
    /// Bytes per second that TCP gets out of such a network (Mathis et al.,
    /// 1997), at most 12.5 MB.
    pub fn rate(self) -> f64 {
        let trip = self.round_trip.as_secs_f64().max(0.001);
        let packet = PACKET as f64;
        (packet / trip * 1.22 / self.loss.max(1e-6).sqrt()).min(12_500_000.0)
    }
}

#[derive(Default)]
struct State {
    down: AtomicBool,
    /// Connections from before this number belong to a network that is gone.
    generation: AtomicU64,
    connections: AtomicU64,
    /// From the listener's side to the target, and back.
    bytes: [AtomicU64; 2],
    sockets: Mutex<Vec<TcpStream>>,
}

pub struct Link {
    pub address: SocketAddr,
    state: Arc<State>,
}

impl Link {
    pub fn start(target: SocketAddr, conditions: Conditions) -> std::io::Result<Link> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        let state = Arc::new(State::default());
        let shared = state.clone();
        spawn(move || {
            for client in listener.incoming().flatten() {
                let Ok(server) = TcpStream::connect(target) else {
                    continue;
                };
                let number = shared.connections.fetch_add(1, SeqCst);
                let generation = shared.generation.load(SeqCst);
                let pairs = [(&client, &server), (&server, &client)];
                for (way, (from, to)) in pairs.into_iter().enumerate() {
                    let (Ok(from), Ok(to)) = (from.try_clone(), to.try_clone()) else {
                        continue;
                    };
                    let _ = to.set_nodelay(true);
                    let pump = Pump {
                        state: shared.clone(),
                        way,
                        generation,
                        conditions,
                        random: 0x9E37_79B9_7F4A_7C15 ^ (number * 2 + way as u64 + 1),
                    };
                    spawn(move || pump.run(from, to));
                }
                if let Ok(mut sockets) = shared.sockets.lock() {
                    sockets.extend([client, server]);
                }
            }
        });
        Ok(Link { address, state })
    }

    /// Bytes carried so far, to the target and back.
    pub fn bytes(&self) -> [u64; 2] {
        [0, 1].map(|way| self.state.bytes[way].load(SeqCst))
    }

    pub fn connections(&self) -> u64 {
        self.state.connections.load(SeqCst)
    }

    /// Nothing passes any more, and nobody is told.
    pub fn cut(&self) {
        self.state.down.store(true, SeqCst);
        self.state.generation.fetch_add(1, SeqCst);
    }

    /// Closes every connection, as a router that was restarted does.
    pub fn hang_up(&self) {
        self.cut();
        if let Ok(mut sockets) = self.state.sockets.lock() {
            for socket in sockets.drain(..) {
                let _ = socket.shutdown(Shutdown::Both);
            }
        }
    }

    /// The network is back with a new address: old connections stay dead.
    pub fn restore(&self) {
        self.state.down.store(false, SeqCst);
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.hang_up();
    }
}

struct Pump {
    state: Arc<State>,
    way: usize,
    generation: u64,
    conditions: Conditions,
    random: u64,
}

impl Pump {
    fn run(mut self, mut from: TcpStream, mut to: TcpStream) {
        let (queue, arrivals) = sync_channel::<(Instant, Vec<u8>)>(WINDOW);
        let state = self.state.clone();
        let generation = self.generation;
        spawn(move || {
            for (at, packet) in arrivals {
                sleep(at.saturating_duration_since(Instant::now()));
                while state.down.load(SeqCst) || state.generation.load(SeqCst) != generation {
                    sleep(Duration::from_millis(20));
                }
                if to.write_all(&packet).is_err() {
                    break;
                }
            }
            let _ = to.shutdown(Shutdown::Write);
        });
        self.read(&mut from, &queue);
    }

    fn read(&mut self, from: &mut TcpStream, queue: &SyncSender<(Instant, Vec<u8>)>) {
        let trip = self.conditions.round_trip;
        let rate = self.conditions.rate();
        let (mut free, mut last) = (Instant::now(), Instant::now());
        let mut buf = vec![0; PACKET];
        while let Ok(n @ 1..) = from.read(&mut buf) {
            let now = Instant::now();
            let busy = free > now;
            free = free.max(now) + Duration::from_secs_f64(n as f64 / rate);
            self.state.bytes[self.way].fetch_add(n as u64, SeqCst);
            let mut at = free + trip / 2;
            // Packets behind a lost one report it within a round trip.
            // Without any, TCP waits for its timer, longer every time.
            let mut wait = if busy {
                trip
            } else {
                trip + Duration::from_millis(200)
            };
            while self.lost() {
                at += wait;
                wait = (trip + Duration::from_millis(200)).max(wait * 2);
            }
            last = last.max(at);
            if queue.send((last, buf[..n].to_vec())).is_err() {
                break;
            }
        }
    }

    fn lost(&mut self) -> bool {
        // SplitMix64: the same network every time.
        self.random = self.random.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.random;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) as f64 / u64::MAX as f64) < self.conditions.loss
    }
}
