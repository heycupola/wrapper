//! Sealed notifications (GATEWAY.md section 4.5). The relay and the
//! notification service carry them and cannot read them.

use anyhow::{Result, anyhow, ensure};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};

use crate::{MAX_PUSH_SEALED, PUSH_AAD};

const NONCE: usize = 12;
const TAG: usize = 16;

/// `nonce || ciphertext || tag`. The nonce must be new for every call with the same key.
pub fn seal_push(key: &[u8; 32], nonce: &[u8; NONCE], plaintext: &[u8]) -> Result<Vec<u8>> {
    ensure!(
        NONCE + plaintext.len() + TAG <= MAX_PUSH_SEALED,
        "notification too long"
    );
    let sealed = ChaCha20Poly1305::new(&Key::from(*key))
        .encrypt(
            &Nonce::from(*nonce),
            Payload {
                msg: plaintext,
                aad: PUSH_AAD,
            },
        )
        .map_err(|_| anyhow!("could not seal the notification"))?;
    Ok([nonce.as_slice(), &sealed].concat())
}

/// `None` for anything that was not sealed with this key.
pub fn open_push(key: &[u8; 32], sealed: &[u8]) -> Option<Vec<u8>> {
    if !(NONCE + TAG..=MAX_PUSH_SEALED).contains(&sealed.len()) {
        return None;
    }
    let (nonce, rest) = sealed.split_at(NONCE);
    let nonce = <[u8; NONCE]>::try_from(nonce).ok()?;
    ChaCha20Poly1305::new(&Key::from(*key))
        .decrypt(
            &Nonce::from(nonce),
            Payload {
                msg: rest,
                aad: PUSH_AAD,
            },
        )
        .ok()
}
