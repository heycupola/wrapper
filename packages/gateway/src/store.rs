//! `<data_dir>/identity.json` and `<data_dir>/devices.json` (section 7), both
//! 0600 and replaced atomically through `wrapper_state`.

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use wrapper_protocol::{MAX_NAME_CHARS, generate_keypair, initiate, respond, valid_name};
use wrapper_state::{read_private, write_private};

use crate::api::{DeviceInfo, Role};
use crate::util::{b64, b64_32, ct_eq, iso, log, prefixed_id, random, random_id, sha256_hex};

pub(crate) const MAX_DEVICES: usize = 100;
/// `lastSeenAt` reaches the disk at most this often per device; memory is always current.
const LAST_SEEN_PERSIST: Duration = Duration::from_secs(600);

pub(crate) struct Identity {
    pub id: String,
    pub name: String,
    pub private: [u8; 32],
    pub public_b64: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IdentityFile {
    version: u8,
    gateway_id: String,
    name: String,
    private_key: String,
    public_key: String,
    created_at: String,
}

/// Hostname-derived names may carry characters the name rules refuse.
pub(crate) fn sanitize_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|&c| {
            !matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .collect();
    let clipped: String = cleaned.trim().chars().take(MAX_NAME_CHARS).collect();
    if valid_name(&clipped) {
        clipped
    } else {
        "wrapper".to_owned()
    }
}

/// A full handshake against ourselves succeeds only if the two keys belong together.
fn keys_match(private: &[u8; 32], public: &[u8; 32]) -> bool {
    let Ok((initiator, first)) = initiate(public) else {
        return false;
    };
    let Ok((_, reply)) = respond(private, &first) else {
        return false;
    };
    initiator.finish(&reply).is_ok()
}

/// Created on first start and never replaced implicitly: a rotated key would
/// make every paired device reject the gateway. The display name follows `name`.
pub(crate) fn load_identity(dir: &Path, name: &str) -> Result<Identity> {
    let path = dir.join("identity.json");
    let name = sanitize_name(name);
    let existing = read_private::<Value>(&path)
        .with_context(|| format!("refusing to replace the gateway key in {}", path.display()))?;
    let Some(json) = existing else {
        let (private, public) = generate_keypair()?;
        let file = IdentityFile {
            version: 1,
            gateway_id: random_id("gw_"),
            name,
            private_key: b64(&private),
            public_key: b64(&public),
            created_at: iso(SystemTime::now()),
        };
        write_private(&path, &file)?;
        return Ok(Identity {
            id: file.gateway_id,
            name: file.name,
            private,
            public_b64: file.public_key,
        });
    };
    let mut file: IdentityFile = serde_json::from_value(json).with_context(|| {
        format!(
            "{} is invalid; refusing to replace the gateway key",
            path.display()
        )
    })?;
    ensure!(file.version == 1, "{}: unsupported version", path.display());
    ensure!(
        prefixed_id(&file.gateway_id, "gw_"),
        "{}: invalid gatewayId",
        path.display()
    );
    let (Some(private), Some(public)) = (b64_32(&file.private_key), b64_32(&file.public_key))
    else {
        bail!("{}: invalid key encoding", path.display());
    };
    ensure!(
        b64(&public) == file.public_key && keys_match(&private, &public),
        "{}: public key does not match its private key",
        path.display()
    );
    if file.name != name {
        file.name = name;
        write_private(&path, &file)?;
    }
    Ok(Identity {
        id: file.gateway_id,
        name: file.name,
        private,
        public_b64: file.public_key,
    })
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeviceRecord {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub role: Role,
    pub token_hash: String,
    pub created_at: String,
    pub last_seen_at: Option<String>,
    /// Where the device wants its notifications (section 4.5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push: Option<PushTarget>,
}

/// A device's notification token and the key that seals what it is sent.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PushTarget {
    pub service: String,
    pub token: String,
    pub key: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sandbox: bool,
}

impl PushTarget {
    /// From a `push` object that `parse_control` accepted.
    pub fn from_message(push: &Value) -> Option<PushTarget> {
        let target: PushTarget = serde_json::from_value(push.clone()).ok()?;
        target.valid().then_some(target)
    }

    fn valid(&self) -> bool {
        wrapper_protocol::PUSH_SERVICES.contains(&&*self.service)
            && (1..=wrapper_protocol::MAX_PUSH_TOKEN).contains(&self.token.len())
            && b64_32(&self.key).is_some()
    }
}

impl DeviceRecord {
    fn valid(&self) -> bool {
        prefixed_id(&self.id, "dev_")
            && valid_name(&self.name)
            && valid_platform(&self.platform)
            && self.token_hash.len() == 64
            && self
                .token_hash
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            && (1..=64).contains(&self.created_at.len())
            && self.last_seen_at.as_ref().is_none_or(|s| s.len() <= 64)
            && self.push.as_ref().is_none_or(PushTarget::valid)
    }

    pub fn info(&self, channels: usize) -> DeviceInfo {
        DeviceInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            platform: self.platform.clone(),
            role: self.role,
            created_at: self.created_at.clone(),
            last_seen_at: self.last_seen_at.clone(),
            channels,
            push: self.push.is_some(),
        }
    }
}

pub(crate) fn valid_platform(platform: &str) -> bool {
    let bytes = platform.as_bytes();
    (1..=16).contains(&bytes.len())
        && bytes[0].is_ascii_lowercase()
        && bytes[1..]
            .iter()
            .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[derive(Serialize, Deserialize)]
struct DevicesFile {
    version: u8,
    devices: Vec<Value>,
}

/// The gateway is the only writer; the CLI goes through the control API.
/// Invalid records are skipped and an unreadable file counts as empty and is
/// moved aside before the next write: an empty list fails closed.
pub(crate) struct DeviceStore {
    path: PathBuf,
    devices: Vec<DeviceRecord>,
    persisted: HashMap<String, Instant>,
    corrupt: bool,
    dirty: bool,
}

impl DeviceStore {
    pub fn load(dir: &Path) -> DeviceStore {
        let path = dir.join("devices.json");
        let mut store = DeviceStore {
            path,
            devices: Vec::new(),
            persisted: HashMap::new(),
            corrupt: false,
            dirty: false,
        };
        match read_private::<DevicesFile>(&store.path) {
            Ok(None) => {}
            Ok(Some(file)) if file.version == 1 => {
                for item in file.devices.into_iter().take(MAX_DEVICES) {
                    match serde_json::from_value::<DeviceRecord>(item) {
                        Ok(record)
                            if record.valid()
                                && !store.devices.iter().any(|d| d.id == record.id) =>
                        {
                            store.devices.push(record);
                        }
                        _ => log!("skipping an invalid device record"),
                    }
                }
            }
            Ok(Some(_)) => {
                log!("devices.json has an unknown version; treating it as empty");
                store.corrupt = true;
            }
            Err(e) => {
                log!("devices.json is unreadable ({e:#}); treating it as empty");
                store.corrupt = true;
            }
        }
        store
    }

    fn save(&mut self) -> Result<()> {
        if self.corrupt {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis());
            let aside = self
                .path
                .with_file_name(format!("devices.json.corrupt-{stamp}"));
            if let Err(e) = std::fs::rename(&self.path, aside) {
                log!("could not move the corrupt devices file aside: {e}");
            }
            self.corrupt = false;
        }
        let file = serde_json::json!({ "version": 1, "devices": self.devices });
        write_private(&self.path, &file)?;
        let now = Instant::now();
        for d in &self.devices {
            self.persisted.insert(d.id.clone(), now);
        }
        self.dirty = false;
        Ok(())
    }

    pub fn list(&self) -> &[DeviceRecord] {
        &self.devices
    }

    /// The token exists only in the return value.
    pub fn create(
        &mut self,
        name: &str,
        platform: &str,
        role: Role,
    ) -> Result<(DeviceRecord, String)> {
        ensure!(self.devices.len() < MAX_DEVICES, "too many paired devices");
        ensure!(
            valid_name(name) && valid_platform(platform),
            "invalid device"
        );
        let id = loop {
            let id = random_id("dev_");
            if !self.devices.iter().any(|d| d.id == id) {
                break id;
            }
        };
        let token = b64(&random::<32>());
        let now = iso(SystemTime::now());
        let record = DeviceRecord {
            id,
            name: name.to_owned(),
            platform: platform.to_owned(),
            role,
            token_hash: sha256_hex(&token),
            created_at: now.clone(),
            last_seen_at: Some(now),
            push: None,
        };
        self.devices.push(record.clone());
        if let Err(e) = self.save() {
            self.devices.pop();
            return Err(e);
        }
        Ok((record, token))
    }

    /// Constant time in the token. An unknown id does the same work as a wrong token.
    pub fn verify(&self, id: &str, token: &str) -> Option<DeviceRecord> {
        let presented = Sha256::digest(token.as_bytes());
        let record = self.devices.iter().find(|d| d.id == id);
        let expected = record
            .and_then(|r| decode_hex32(&r.token_hash))
            .unwrap_or([0u8; 32]);
        let ok = ct_eq(&presented, &expected);
        record.filter(|_| ok).cloned()
    }

    pub fn touch(&mut self, id: &str) {
        let Some(record) = self.devices.iter_mut().find(|d| d.id == id) else {
            return;
        };
        record.last_seen_at = Some(iso(SystemTime::now()));
        self.dirty = true;
        let stale = self
            .persisted
            .get(id)
            .is_none_or(|at| at.elapsed() >= LAST_SEEN_PERSIST);
        if stale && let Err(e) = self.save() {
            log!("could not record lastSeenAt: {e:#}");
        }
    }

    pub fn flush(&mut self) -> Result<()> {
        if self.dirty { self.save() } else { Ok(()) }
    }

    /// Removes the device in memory even when the write fails, so the
    /// revocation takes effect for this run; the error is still reported.
    pub fn revoke(&mut self, id: &str) -> Option<(String, Result<()>)> {
        let index = self.devices.iter().position(|d| d.id == id)?;
        let record = self.devices.remove(index);
        self.persisted.remove(id);
        Some((record.token_hash, self.save()))
    }

    /// `false` when there is no such device. The old value stays when the write fails.
    pub fn set_push(&mut self, id: &str, push: Option<PushTarget>) -> Result<bool> {
        let Some(record) = self.devices.iter_mut().find(|d| d.id == id) else {
            return Ok(false);
        };
        if record.push == push {
            return Ok(true);
        }
        let previous = std::mem::replace(&mut record.push, push);
        if let Err(e) = self.save() {
            if let Some(record) = self.devices.iter_mut().find(|d| d.id == id) {
                record.push = previous;
            }
            return Err(e);
        }
        Ok(true)
    }

    pub fn rename(&mut self, id: &str, name: &str) -> Result<bool> {
        ensure!(valid_name(name), "invalid name");
        let Some(record) = self.devices.iter_mut().find(|d| d.id == id) else {
            return Ok(false);
        };
        let previous = std::mem::replace(&mut record.name, name.to_owned());
        if let Err(e) = self.save() {
            if let Some(record) = self.devices.iter_mut().find(|d| d.id == id) {
                record.name = previous;
            }
            return Err(e);
        }
        Ok(true)
    }
}

pub(crate) fn decode_hex32(hex: &str) -> Option<[u8; 32]> {
    let bytes = hex.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, pair) in bytes.chunks(2).enumerate() {
        let text = std::str::from_utf8(pair).ok()?;
        out[i] = u8::from_str_radix(text, 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    fn dir() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        wrapper_state::private_dir(dir.path()).unwrap();
        dir
    }

    #[test]
    fn identity_is_created_once_and_follows_the_name() {
        let dir = dir();
        let a = load_identity(dir.path(), "box").unwrap();
        assert!(prefixed_id(&a.id, "gw_"));
        assert_eq!(a.public_b64.len(), 43);
        assert_eq!(mode(&dir.path().join("identity.json")), 0o600);
        let b = load_identity(dir.path(), "renamed").unwrap();
        assert_eq!(
            (b.id, b.public_b64, b.private),
            (a.id, a.public_b64, a.private)
        );
        assert_eq!(b.name, "renamed");
    }

    #[test]
    fn corrupt_or_mismatched_identity_is_refused_and_kept() {
        let dir = dir();
        let path = dir.path().join("identity.json");
        write_private(&path, &serde_json::json!({ "oops": true })).unwrap();
        assert!(load_identity(dir.path(), "box").is_err());
        assert!(std::fs::read_to_string(&path).unwrap().contains("oops"));

        std::fs::remove_file(&path).unwrap();
        load_identity(dir.path(), "box").unwrap();
        let mut json: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let (_, other) = generate_keypair().unwrap();
        json["publicKey"] = b64(&other).into();
        write_private(&path, &json).unwrap();
        let err = load_identity(dir.path(), "box").err().unwrap();
        assert!(err.to_string().contains("does not match"));
    }

    #[test]
    fn names_are_sanitised() {
        assert_eq!(sanitize_name("cans-macbook.local"), "cans-macbook.local");
        assert_eq!(sanitize_name("\u{1b}[31mred"), "[31mred");
        assert_eq!(sanitize_name(""), "wrapper");
        assert_eq!(sanitize_name(&"x".repeat(100)).chars().count(), 64);
    }

    #[test]
    fn devices_store_hashes_and_verify_in_constant_shape() {
        let dir = dir();
        let mut store = DeviceStore::load(dir.path());
        let (device, token) = store.create("Phone", "ios", Role::Owner).unwrap();
        let path = dir.path().join("devices.json");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains(&token));
        assert!(text.contains(&sha256_hex(&token)));
        assert_eq!(mode(&path), 0o600);
        assert!(store.verify(&device.id, &token).is_some());
        // One token in sixteen already ends in `A`.
        let last = if token.ends_with('A') { 'B' } else { 'A' };
        assert!(
            store
                .verify(&device.id, &format!("{}{last}", &token[..42]))
                .is_none()
        );
        assert!(store.verify("dev_AAAAAAAAAAAA", &token).is_none());
        let reloaded = DeviceStore::load(dir.path());
        assert_eq!(
            reloaded.verify(&device.id, &token).unwrap().role,
            Role::Owner
        );

        assert!(store.rename(&device.id, "Tablet").unwrap());
        assert!(store.rename(&device.id, "bad\u{7}").is_err());
        assert_eq!(DeviceStore::load(dir.path()).list()[0].name, "Tablet");
        let (hash, saved) = store.revoke(&device.id).unwrap();
        saved.unwrap();
        assert_eq!(hash, sha256_hex(&token));
        assert!(store.revoke(&device.id).is_none());
        assert!(DeviceStore::load(dir.path()).list().is_empty());
    }

    #[test]
    fn invalid_records_are_skipped_and_corrupt_files_moved_aside() {
        let dir = dir();
        let mut store = DeviceStore::load(dir.path());
        let (device, token) = store.create("Phone", "ios", Role::Owner).unwrap();
        let path = dir.path().join("devices.json");
        let mut json: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let mut evil = json["devices"][0].clone();
        evil["name"] = "\u{1b}".into();
        json["devices"]
            .as_array_mut()
            .unwrap()
            .extend([serde_json::json!({ "id": "garbage" }), evil]);
        write_private(&path, &json).unwrap();
        let ids: Vec<_> = DeviceStore::load(dir.path())
            .list()
            .iter()
            .map(|d| d.id.clone())
            .collect();
        assert_eq!(ids, std::slice::from_ref(&device.id));

        std::fs::write(&path, "not json").unwrap();
        let mut broken = DeviceStore::load(dir.path());
        assert!(broken.verify(&device.id, &token).is_none());
        broken.create("New", "cli", Role::Owner).unwrap();
        let names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.iter().any(|n| n.starts_with("devices.json.corrupt-")));
        assert_eq!(DeviceStore::load(dir.path()).list().len(), 1);
    }
}
