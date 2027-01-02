//! Wire format shared by the gateway and the Rust device client. See GATEWAY.md.
//!
//! Everything here is pure: no sockets, no storage. Callers own the WebSocket
//! (binary messages only), feed each received message to [`Transport::receive`],
//! and tell control messages (`t`) from session frames (`type`) themselves:
//! exactly one of the two keys must be a string, otherwise close with `4002`.

mod address;
mod check;
mod control;
mod frame;
mod noise;
mod pairing;
mod push;
mod risk;
mod text;

#[cfg(test)]
mod tests;

pub use address::{canonical_address, private_address};
pub use control::parse_control;
pub use frame::valid_frame;
pub use noise::{Initiator, Transport, generate_keypair, initiate, respond};
pub use pairing::{Pairing, format_code, normalize_code};
pub use push::{open_push, seal_push};
pub use risk::{RISK_WORDS, Risk, risks};
pub use text::valid_name;

pub const NOISE_NAME: &str = "Noise_NK_25519_ChaChaPoly_SHA256";
pub const PROLOGUE: &[u8] = b"wrapper-gateway/1";
pub const MAX_FRAGMENT: usize = 32_768;
pub const MAX_MESSAGE: usize = 131_072;
/// What a program asks (section 4.2), in UTF-16 units.
pub const MAX_QUESTION_TEXT: usize = 8192;
pub const MAX_CHOICE_LABEL: usize = 512;
pub const MAX_CHOICES: usize = 20;
pub const CHANNEL_PATH: &str = "/v1/channel";
pub const CODE_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// `gateway.protocol` in `paired` and `ready`.
pub const PROTOCOL_VERSION: u64 = 1;
pub const DEFAULT_PORT: u16 = 9727;
pub const DEFAULT_DEV_PORT: u16 = 9728;
/// Both handshake messages: ephemeral key (32) plus tag (16), empty payload.
pub const HANDSHAKE_LEN: usize = 48;
pub const CODE_LENGTH: usize = 8;
pub const MAX_ADDRESSES: usize = 6;
pub const MAX_ADDRESS_LEN: usize = 255;
pub const MAX_NAME_CHARS: usize = 64;
pub const MAX_URI_LEN: usize = 2048;
/// `data` of `input`, `output` and `signal`, in UTF-16 code units.
pub const MAX_TERMINAL_DATA: usize = 65_536;
/// Lines one `screen.history` may ask for.
pub const MAX_HISTORY_LINES: u64 = 1000;
pub const ERROR_CODES: [&str; 9] = [
    "bad_request",
    "invalid_code",
    "expired_code",
    "unknown_device",
    "revoked",
    "rate_limited",
    "not_found",
    "forbidden",
    "stale",
];

/// `push.service` in `push.set` (section 4.5).
pub const PUSH_SERVICES: [&str; 2] = ["apns", "fcm"];
pub const MAX_PUSH_TOKEN: usize = 1024;
/// Associated data of a sealed notification.
pub const PUSH_AAD: &[u8] = b"wrapper-push/1";
/// A sealed notification before base64url: nonce, text and tag.
pub const MAX_PUSH_SEALED: usize = 1024;

pub const CLOSE_SHUTTING_DOWN: u16 = 1001;
pub const CLOSE_SESSION_ENDED: u16 = 4001;
pub const CLOSE_PROTOCOL_ERROR: u16 = 4002;
pub const CLOSE_UNAUTHORIZED: u16 = 4003;
pub const CLOSE_TIMEOUT: u16 = 4008;
pub const CLOSE_SESSION_UNSHARED: u16 = 4011;
pub const CLOSE_DEVICE_REVOKED: u16 = 4012;
