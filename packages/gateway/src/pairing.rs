//! Section 6 pairing windows and the global sliding-window limits of
//! sections 6 and 7. Limits are global on purpose: behind a tunnel every
//! request comes from 127.0.0.1.

use std::collections::VecDeque;
use std::time::{Duration, Instant, SystemTime};
use wrapper_protocol::{CODE_ALPHABET, CODE_LENGTH, normalize_code};

use crate::api::{PairingStatus, Role};
use crate::util::{ct_eq, iso, random, random_id};

pub(crate) struct Limiter {
    limit: usize,
    window: Duration,
    events: VecDeque<Instant>,
}

impl Limiter {
    pub fn new(limit: usize, window: Duration) -> Limiter {
        Limiter {
            limit,
            window,
            events: VecDeque::new(),
        }
    }

    fn prune(&mut self) {
        let now = Instant::now();
        while self
            .events
            .front()
            .is_some_and(|&at| now.duration_since(at) >= self.window)
        {
            self.events.pop_front();
        }
    }

    /// Another event would exceed the limit.
    pub fn limited(&mut self) -> bool {
        self.prune();
        self.events.len() >= self.limit
    }

    pub fn record(&mut self) {
        self.prune();
        self.events.push_back(Instant::now());
        while self.events.len() > self.limit {
            self.events.pop_front();
        }
    }

    pub fn try_record(&mut self) -> bool {
        if self.limited() {
            return false;
        }
        self.record();
        true
    }
}

pub(crate) struct Window {
    pub id: String,
    pub code: String,
    pub role: Role,
    pub deadline: Instant,
    pub expires_at: String,
    wrong: u32,
    state: PairingStatus,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    Invalid,
    Expired,
    RateLimited,
}

/// Closed windows are remembered so `status` can report how they ended.
const HISTORY: usize = 16;

/// At most one window is open: opening another cancels it, so a code and a
/// wrong-code counter always belong to the same window and a stale QR stops working.
pub(crate) struct Pairing {
    ttl: Duration,
    max_wrong: u32,
    attempts: Limiter,
    current: Option<usize>,
    latest_expired: bool,
    history: VecDeque<Window>,
}

fn generate_code() -> String {
    // 256 is a multiple of 32, so masking keeps the choice uniform.
    random::<CODE_LENGTH>()
        .iter()
        .map(|b| CODE_ALPHABET[usize::from(b & 31)] as char)
        .collect()
}

impl Pairing {
    pub fn new(ttl: Duration, max_wrong: u32, attempts_per_minute: usize) -> Pairing {
        Pairing {
            ttl,
            max_wrong,
            attempts: Limiter::new(attempts_per_minute, Duration::from_secs(60)),
            current: None,
            latest_expired: false,
            history: VecDeque::new(),
        }
    }

    fn index(&self, id: &str) -> Option<usize> {
        self.history.iter().position(|w| w.id == id)
    }

    fn close(&mut self, index: usize, state: PairingStatus) {
        let window = &mut self.history[index];
        if matches!(window.state, PairingStatus::Open { .. }) {
            window.state = state;
        }
        if self.current == Some(index) {
            self.current = None;
        }
    }

    /// Expires the open window when due; true when something changed.
    pub fn expire(&mut self) -> bool {
        match self.current {
            Some(i) if Instant::now() >= self.history[i].deadline => {
                self.close(i, PairingStatus::Expired);
                self.latest_expired = true;
                true
            }
            _ => false,
        }
    }

    pub fn open(&mut self, role: Role) -> &Window {
        self.expire();
        if let Some(i) = self.current {
            self.close(i, PairingStatus::Cancelled);
        }
        let deadline = Instant::now() + self.ttl;
        let expires_at = iso(SystemTime::now() + self.ttl);
        self.history.push_back(Window {
            id: random_id("pw_"),
            code: generate_code(),
            role,
            deadline,
            expires_at: expires_at.clone(),
            wrong: 0,
            state: PairingStatus::Open { expires_at },
        });
        if self.history.len() > HISTORY {
            self.history.pop_front();
        }
        self.latest_expired = false;
        self.current = Some(self.history.len() - 1);
        &self.history[self.history.len() - 1]
    }

    pub fn current(&mut self) -> Option<&Window> {
        self.expire();
        self.current.map(|i| &self.history[i])
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.current.map(|i| self.history[i].deadline)
    }

    pub fn window_deadline(&self, id: &str) -> Option<Instant> {
        self.index(id).map(|i| self.history[i].deadline)
    }

    pub fn cancel(&mut self, id: &str) -> bool {
        self.expire();
        match self.current {
            Some(i) if self.history[i].id == id => {
                self.close(i, PairingStatus::Cancelled);
                true
            }
            _ => false,
        }
    }

    /// On success the window is closed for everyone else; the caller must
    /// `complete` or `abort` it.
    pub fn attempt(&mut self, raw: &str) -> Result<(String, Role), Refusal> {
        if !self.attempts.try_record() {
            return Err(Refusal::RateLimited);
        }
        self.expire();
        let Some(i) = self.current else {
            return Err(if self.latest_expired {
                Refusal::Expired
            } else {
                Refusal::Invalid
            });
        };
        let code = normalize_code(raw).unwrap_or_default();
        let window = &mut self.history[i];
        if !ct_eq(code.as_bytes(), window.code.as_bytes()) {
            window.wrong += 1;
            if window.wrong >= self.max_wrong {
                self.close(i, PairingStatus::Invalidated);
            }
            return Err(Refusal::Invalid);
        }
        self.current = None;
        Ok((window.id.clone(), window.role))
    }

    pub fn complete(&mut self, id: &str, device_id: &str) {
        if let Some(i) = self.index(id) {
            self.close(
                i,
                PairingStatus::Paired {
                    device_id: device_id.to_owned(),
                },
            );
        }
    }

    pub fn abort(&mut self, id: &str) {
        if let Some(i) = self.index(id) {
            self.close(i, PairingStatus::Cancelled);
        }
    }

    pub fn status(&mut self, id: &str) -> Option<PairingStatus> {
        self.expire();
        self.index(id).map(|i| self.history[i].state.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_pairs_once() {
        let mut p = Pairing::new(Duration::from_secs(60), 5, 10);
        let w = p.open(Role::Viewer);
        let (id, code) = (w.id.clone(), w.code.clone());
        assert!(code.bytes().all(|b| CODE_ALPHABET.contains(&b)));
        let dashed = format!("{}-{}", &code[..4], &code[4..]).to_lowercase();
        assert_eq!(p.attempt(&dashed), Ok((id.clone(), Role::Viewer)));
        p.complete(&id, "dev_AAAAAAAAAAAA");
        assert_eq!(p.attempt(&code), Err(Refusal::Invalid));
        assert_eq!(
            p.status(&id),
            Some(PairingStatus::Paired {
                device_id: "dev_AAAAAAAAAAAA".into()
            })
        );
    }

    #[test]
    fn wrong_codes_invalidate_and_opening_cancels() {
        let mut p = Pairing::new(Duration::from_secs(60), 5, 100);
        let first = p.open(Role::Owner).id.clone();
        let second = p.open(Role::Owner).id.clone();
        assert_eq!(p.status(&first), Some(PairingStatus::Cancelled));
        for _ in 0..5 {
            assert_eq!(p.attempt("00000000"), Err(Refusal::Invalid));
        }
        assert_eq!(p.status(&second), Some(PairingStatus::Invalidated));
        assert!(p.current().is_none());
    }

    #[test]
    fn expiry_and_rate_limit() {
        let mut p = Pairing::new(Duration::ZERO, 5, 3);
        let id = p.open(Role::Owner).id.clone();
        assert_eq!(p.attempt("x"), Err(Refusal::Expired));
        assert_eq!(p.status(&id), Some(PairingStatus::Expired));
        assert_eq!(p.attempt("x"), Err(Refusal::Expired));
        assert_eq!(p.attempt("x"), Err(Refusal::Expired));
        assert_eq!(p.attempt("x"), Err(Refusal::RateLimited));
    }
}
