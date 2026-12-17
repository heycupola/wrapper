//! Wire format shared by the gateway and the Rust device client. See GATEWAY.md.

pub const NOISE_NAME: &str = "Noise_NK_25519_ChaChaPoly_SHA256";
pub const PROLOGUE: &[u8] = b"wrapper-gateway/1";
pub const MAX_FRAGMENT: usize = 32_768;
pub const MAX_MESSAGE: usize = 131_072;
pub const CHANNEL_PATH: &str = "/v1/channel";
pub const CODE_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

pub struct Pairing {
    pub public_key: [u8; 32],
    pub code: String,
    pub name: String,
    pub addresses: Vec<String>,
}
