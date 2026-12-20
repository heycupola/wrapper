//! Section 3: `Noise_NK_25519_ChaChaPoly_SHA256` via snow, plus fragment framing.

use anyhow::{Context, Result, anyhow, bail, ensure};
use serde_json::Value;
use snow::params::{DHChoice, NoiseParams};
use snow::resolvers::{CryptoResolver, DefaultResolver};
use snow::{Builder, HandshakeState, TransportState};
use std::fmt;

use crate::{HANDSHAKE_LEN, MAX_FRAGMENT, MAX_MESSAGE, NOISE_NAME, PROLOGUE};

const DH_LEN: usize = 32;
const TAG_LEN: usize = 16;
const FLAG_FINAL: u8 = 0x01;
const MAX_FRAGMENT_WIRE: usize = 1 + MAX_FRAGMENT + TAG_LEN;

fn params() -> Result<NoiseParams> {
    NOISE_NAME.parse().context("unsupported Noise parameters")
}

/// A fresh X25519 key pair as `(private, public)`.
pub fn generate_keypair() -> Result<([u8; 32], [u8; 32])> {
    let pair = Builder::new(params()?).generate_keypair()?;
    let private = pair.private.as_slice().try_into()?;
    let public = pair.public.as_slice().try_into()?;
    Ok((private, public))
}

/// Refuses points of small order: they force an all-zero DH output, which
/// would let anyone complete the handshake as the gateway (Noise section 12.1).
/// X25519 clamps the scalar to a multiple of the cofactor, so the output is
/// zero exactly for those points.
fn reject_low_order(public: &[u8]) -> Result<()> {
    let mut dh = DefaultResolver
        .resolve_dh(&DHChoice::Curve25519)
        .context("X25519 is unavailable")?;
    dh.set(&[0x55; DH_LEN]);
    let mut shared = [0u8; DH_LEN];
    dh.dh(public, &mut shared)?;
    ensure!(
        shared.iter().fold(0, |acc, b| acc | b) != 0,
        "low-order X25519 public key"
    );
    Ok(())
}

/// Device side: sends message 1 to the gateway whose static key is `public`.
pub fn initiate(public: &[u8; 32]) -> Result<(Initiator, Vec<u8>)> {
    start_initiator(public, |builder| builder)
}

fn start_initiator<'a>(
    public: &'a [u8; 32],
    setup: impl FnOnce(Builder<'a>) -> Builder<'a>,
) -> Result<(Initiator, Vec<u8>)> {
    reject_low_order(public).context("invalid gateway public key")?;
    let builder = Builder::new(params()?)
        .prologue(PROLOGUE)?
        .remote_public_key(public)?;
    let mut noise = setup(builder).build_initiator()?;
    let mut message = vec![0u8; HANDSHAKE_LEN];
    let len = noise.write_message(&[], &mut message)?;
    ensure!(
        len == HANDSHAKE_LEN,
        "unexpected handshake message length {len}"
    );
    Ok((Initiator { noise }, message))
}

/// Device side of a handshake waiting for message 2.
pub struct Initiator {
    noise: HandshakeState,
}

impl Initiator {
    pub fn finish(mut self, reply: &[u8]) -> Result<Transport> {
        ensure!(
            reply.len() == HANDSHAKE_LEN,
            "handshake message 2 must be {HANDSHAKE_LEN} bytes, got {}",
            reply.len()
        );
        reject_low_order(&reply[..DH_LEN]).context("invalid gateway ephemeral key")?;
        let mut payload = [0u8; HANDSHAKE_LEN];
        let len = self
            .noise
            .read_message(reply, &mut payload)
            .map_err(|e| anyhow!("handshake message 2 rejected: {e}"))?;
        ensure!(len == 0, "handshake payload must be empty");
        Ok(Transport::new(self.noise.into_transport_mode()?))
    }
}

impl fmt::Debug for Initiator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Initiator").finish_non_exhaustive()
    }
}

/// Gateway side: consumes message 1 and returns the channel plus message 2.
pub fn respond(private: &[u8; 32], first: &[u8]) -> Result<(Transport, Vec<u8>)> {
    start_responder(private, first, |builder| builder)
}

fn start_responder<'a>(
    private: &'a [u8; 32],
    first: &[u8],
    setup: impl FnOnce(Builder<'a>) -> Builder<'a>,
) -> Result<(Transport, Vec<u8>)> {
    ensure!(
        first.len() == HANDSHAKE_LEN,
        "handshake message 1 must be {HANDSHAKE_LEN} bytes, got {}",
        first.len()
    );
    reject_low_order(&first[..DH_LEN]).context("invalid device ephemeral key")?;
    let builder = Builder::new(params()?)
        .prologue(PROLOGUE)?
        .local_private_key(private)?;
    let mut noise = setup(builder).build_responder()?;
    let mut payload = [0u8; HANDSHAKE_LEN];
    let len = noise
        .read_message(first, &mut payload)
        .map_err(|e| anyhow!("handshake message 1 rejected: {e}"))?;
    ensure!(len == 0, "handshake payload must be empty");
    let mut reply = vec![0u8; HANDSHAKE_LEN];
    let len = noise.write_message(&[], &mut reply)?;
    ensure!(
        len == HANDSHAKE_LEN,
        "unexpected handshake message length {len}"
    );
    Ok((Transport::new(noise.into_transport_mode()?), reply))
}

/// Fixed ephemeral keys reproduce the fixture vectors. Test builds only.
#[cfg(test)]
pub(crate) fn initiate_fixed(
    public: &[u8; 32],
    ephemeral: &[u8; 32],
) -> Result<(Initiator, Vec<u8>)> {
    start_initiator(public, |b| {
        b.fixed_ephemeral_key_for_testing_only(ephemeral)
    })
}

#[cfg(test)]
pub(crate) fn respond_fixed(
    private: &[u8; 32],
    first: &[u8],
    ephemeral: &[u8; 32],
) -> Result<(Transport, Vec<u8>)> {
    start_responder(private, first, |b| {
        b.fixed_ephemeral_key_for_testing_only(ephemeral)
    })
}

/// An established channel. Every error is fatal: the caller closes with
/// `4002`, and the transport refuses further use because the nonces may have
/// diverged.
pub struct Transport {
    noise: TransportState,
    pending: Vec<u8>,
    failed: bool,
}

impl fmt::Debug for Transport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Transport")
            .field("pending", &self.pending.len())
            .field("failed", &self.failed)
            .finish_non_exhaustive()
    }
}

impl Transport {
    fn new(noise: TransportState) -> Self {
        Transport {
            noise,
            pending: Vec::new(),
            failed: false,
        }
    }

    /// Encrypts one JSON object as a logical message. Each returned fragment is
    /// one binary WebSocket message; send all of them, in order, before any
    /// other message.
    pub fn encode(&mut self, value: &Value) -> Result<Vec<Vec<u8>>> {
        ensure!(!self.failed, "channel already failed");
        ensure!(value.is_object(), "a logical message must be a JSON object");
        let plaintext = serde_json::to_vec(value)?;
        ensure!(
            plaintext.len() <= MAX_MESSAGE,
            "logical message is {} bytes, the limit is {MAX_MESSAGE}",
            plaintext.len()
        );
        self.seal(&plaintext)
    }

    fn seal(&mut self, plaintext: &[u8]) -> Result<Vec<Vec<u8>>> {
        let count = plaintext.len().div_ceil(MAX_FRAGMENT);
        let mut fragments = Vec::with_capacity(count);
        for (index, chunk) in plaintext.chunks(MAX_FRAGMENT).enumerate() {
            let mut fragment = vec![0u8; 1 + chunk.len() + TAG_LEN];
            fragment[0] = if index + 1 == count { FLAG_FINAL } else { 0 };
            if let Err(e) = self.noise.write_message(chunk, &mut fragment[1..]) {
                self.failed = true;
                bail!("encryption failed: {e}");
            }
            fragments.push(fragment);
        }
        Ok(fragments)
    }

    /// Consumes one received binary WebSocket message. Returns the logical
    /// message once its final fragment arrives: a JSON object that is not yet
    /// classified as control message or session frame.
    pub fn receive(&mut self, data: &[u8]) -> Result<Option<Value>> {
        ensure!(!self.failed, "channel already failed");
        let result = self.open(data);
        if result.is_err() {
            self.failed = true;
            self.pending = Vec::new();
        }
        result
    }

    fn open(&mut self, data: &[u8]) -> Result<Option<Value>> {
        ensure!(data.len() > TAG_LEN, "fragment too short");
        ensure!(data.len() <= MAX_FRAGMENT_WIRE, "fragment too long");
        let flags = data[0];
        ensure!(flags & !FLAG_FINAL == 0, "reserved fragment flag bit set");
        // Bound memory before spending any AEAD work.
        let len = data.len() - 1 - TAG_LEN;
        ensure!(
            self.pending.len() + len <= MAX_MESSAGE,
            "logical message exceeds {MAX_MESSAGE} bytes"
        );
        let start = self.pending.len();
        self.pending.resize(start + data.len() - 1, 0);
        let len = self
            .noise
            .read_message(&data[1..], &mut self.pending[start..])
            .map_err(|e| anyhow!("fragment rejected: {e}"))?;
        self.pending.truncate(start + len);
        if flags & FLAG_FINAL == 0 {
            return Ok(None);
        }
        let message = std::mem::take(&mut self.pending);
        // Decode only the reassembled bytes: a character may span fragments.
        let text = std::str::from_utf8(&message).context("logical message is not UTF-8")?;
        let value: Value = serde_json::from_str(text).context("logical message is not JSON")?;
        ensure!(value.is_object(), "logical message is not a JSON object");
        Ok(Some(value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pair() -> (Transport, Transport) {
        let (private, public) = generate_keypair().unwrap();
        let (initiator, first) = initiate(&public).unwrap();
        let (gateway, reply) = respond(&private, &first).unwrap();
        (initiator.finish(&reply).unwrap(), gateway)
    }

    fn deliver(rx: &mut Transport, fragments: &[Vec<u8>]) -> Result<Option<Value>> {
        let (last, rest) = fragments.split_last().unwrap();
        for fragment in rest {
            assert!(rx.receive(fragment)?.is_none());
        }
        rx.receive(last)
    }

    #[test]
    fn rejects_plaintext_that_is_not_an_object() {
        for raw in [
            &b"[]"[..],
            b"\"x\"",
            b"1",
            b"null",
            b"{",
            b"\xef\xbb\xbf{\"t\":\"ping\"}",
        ] {
            let (mut device, mut gateway) = pair();
            let fragments = device.seal(raw).unwrap();
            assert!(deliver(&mut gateway, &fragments).is_err(), "{raw:?}");
        }
    }

    #[test]
    fn utf8_is_decoded_after_reassembly() {
        // "ö" is two bytes; put its first byte last in fragment one.
        let mut text = format!(
            "{{\"type\":\"output\",\"data\":\"{}",
            "x".repeat(MAX_FRAGMENT - 26)
        );
        text.push_str("öö\"}");
        let bytes = text.as_bytes();
        assert_eq!(bytes[MAX_FRAGMENT - 1], 0xc3);
        let (mut device, mut gateway) = pair();
        let fragments = device.seal(bytes).unwrap();
        assert_eq!(fragments.len(), 2);
        let value = deliver(&mut gateway, &fragments).unwrap().unwrap();
        assert!(value["data"].as_str().unwrap().ends_with("öö"));

        // A truncated character is invalid even when each fragment is "almost" UTF-8.
        let mut broken = bytes.to_vec();
        broken.remove(MAX_FRAGMENT);
        let fragments = device.seal(&broken).unwrap();
        assert!(deliver(&mut gateway, &fragments).is_err());
    }

    #[test]
    fn failure_poisons_both_directions() {
        let (mut device, mut gateway) = pair();
        let mut fragments = device.encode(&json!({"t": "ping"})).unwrap();
        fragments[0][5] ^= 1;
        assert!(gateway.receive(&fragments[0]).is_err());
        let good = device.encode(&json!({"t": "ping"})).unwrap();
        assert!(gateway.receive(&good[0]).is_err());
        assert!(gateway.encode(&json!({"t": "pong"})).is_err());
    }

    #[test]
    fn oversized_fragment_is_rejected_before_decryption() {
        let (_, mut gateway) = pair();
        let mut fragment = vec![0u8; MAX_FRAGMENT_WIRE + 1];
        fragment[0] = FLAG_FINAL;
        let err = gateway.receive(&fragment).unwrap_err();
        assert!(err.to_string().contains("too long"));
    }
}
