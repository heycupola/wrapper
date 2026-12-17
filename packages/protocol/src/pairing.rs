use anyhow::{Context, Result, bail, ensure};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use crate::text::{js_space, js_trim, utf16_len, valid_name};
use crate::{CODE_ALPHABET, CODE_LENGTH, MAX_ADDRESSES, MAX_URI_LEN, canonical_address};

const PREFIX: &str = "wrapper://pair?";

/// A parsed `wrapper://pair` URI (section 6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pairing {
    pub public_key: [u8; 32],
    /// Canonical 8-character code.
    pub code: String,
    pub name: String,
    /// Canonical addresses in preference order, 1 to 6, no duplicates.
    pub addresses: Vec<String>,
}

impl Pairing {
    /// Accepts exactly a v1 pairing URI. `+` is a literal plus, unknown
    /// parameters are ignored and repeated single-valued parameters are refused.
    pub fn parse(uri: &str) -> Result<Pairing> {
        ensure!(
            utf16_len(uri) <= MAX_URI_LEN,
            "pairing URI is longer than {MAX_URI_LEN} characters"
        );
        let text = js_trim(uri);
        let query = text
            .get(..PREFIX.len())
            .filter(|head| head.eq_ignore_ascii_case(PREFIX))
            .map(|_| &text[PREFIX.len()..])
            .context("not a wrapper://pair URI")?;
        ensure!(!query.contains('#'), "pairing URI must not have a fragment");

        let (mut version, mut key, mut code, mut name) = (None, None, None, None);
        let mut raw_addresses = Vec::new();
        for part in query.split('&') {
            let (param, value) = part
                .split_once('=')
                .filter(|(param, _)| !param.is_empty())
                .context("pairing URI has a malformed parameter")?;
            let value = percent_decode(value)?;
            let slot = match param {
                "a" => {
                    raw_addresses.push(value);
                    continue;
                }
                "v" => &mut version,
                "k" => &mut key,
                "c" => &mut code,
                "n" => &mut name,
                _ => continue,
            };
            ensure!(slot.is_none(), "pairing URI repeats `{param}`");
            *slot = Some(value);
        }

        ensure!(
            version.as_deref() == Some("1"),
            "unsupported pairing URI version"
        );
        let public_key = decode_key(key.as_deref().context("pairing URI has no key")?)?;
        let code = code.context("pairing URI has no code")?;
        ensure!(
            valid_code(&code),
            "pairing URI code is not 8 alphabet characters"
        );
        let name = name.context("pairing URI has no name")?;
        ensure!(valid_name(&name), "pairing URI name is invalid");
        ensure!(
            (1..=MAX_ADDRESSES).contains(&raw_addresses.len()),
            "pairing URI needs 1 to {MAX_ADDRESSES} addresses"
        );
        let mut addresses: Vec<String> = Vec::with_capacity(raw_addresses.len());
        for raw in &raw_addresses {
            let address = canonical_address(raw)?;
            if !addresses.contains(&address) {
                addresses.push(address);
            }
        }
        Ok(Pairing {
            public_key,
            code,
            name,
            addresses,
        })
    }

    /// Encodes the URI the gateway shows as a QR code. Fails on invalid fields.
    pub fn uri(&self) -> Result<String> {
        let code = normalize_code(&self.code).context("invalid pairing code")?;
        ensure!(valid_name(&self.name), "invalid gateway name");
        ensure!(
            (1..=MAX_ADDRESSES).contains(&self.addresses.len()),
            "a pairing URI needs 1 to {MAX_ADDRESSES} addresses"
        );
        let mut uri = format!(
            "{PREFIX}v=1&k={}&c={code}&n={}",
            URL_SAFE_NO_PAD.encode(self.public_key),
            encode_component(&self.name)
        );
        for address in &self.addresses {
            uri.push_str("&a=");
            uri.push_str(&encode_component(&canonical_address(address)?));
        }
        ensure!(
            uri.len() <= MAX_URI_LEN,
            "pairing URI is longer than {MAX_URI_LEN} characters"
        );
        Ok(uri)
    }
}

fn valid_code(code: &str) -> bool {
    code.len() == CODE_LENGTH && code.bytes().all(|b| CODE_ALPHABET.contains(&b))
}

/// Canonical form of a typed pairing code. Case, dashes and spaces are ignored.
pub fn normalize_code(input: &str) -> Option<String> {
    if utf16_len(input) > 32 {
        return None;
    }
    let code = input
        .chars()
        .filter(|&c| c != '-' && !js_space(c))
        .collect::<String>()
        .to_uppercase();
    valid_code(&code).then_some(code)
}

/// `XXXX-XXXX` for display.
pub fn format_code(input: &str) -> Option<String> {
    normalize_code(input).map(|code| format!("{}-{}", &code[..4], &code[4..]))
}

/// 32 bytes as canonical base64url without padding (exactly 43 characters).
fn decode_key(text: &str) -> Result<[u8; 32]> {
    ensure!(
        text.len() == 43,
        "gateway key must be 43 base64url characters"
    );
    let bytes = URL_SAFE_NO_PAD
        .decode(text)
        .context("gateway key is not canonical base64url")?;
    bytes
        .try_into()
        .ok()
        .context("gateway key must be 32 bytes")
}

/// `decodeURIComponent`: escapes must be well formed and decode to UTF-8.
fn percent_decode(value: &str) -> Result<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let (Some(&hi), Some(&lo)) = (bytes.get(i + 1), bytes.get(i + 2)) else {
                bail!("malformed percent escape");
            };
            ensure!(
                hi.is_ascii_hexdigit() && lo.is_ascii_hexdigit(),
                "malformed percent escape"
            );
            out.push((hex_value(hi) << 4) | hex_value(lo));
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).context("percent escapes are not UTF-8")
}

fn hex_value(digit: u8) -> u8 {
    match digit {
        b'0'..=b'9' => digit - b'0',
        b'a'..=b'f' => digit - b'a' + 10,
        _ => digit - b'A' + 10,
    }
}

/// `encodeURIComponent`: spaces become `%20`, never `+`.
fn encode_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for &b in value.as_bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
