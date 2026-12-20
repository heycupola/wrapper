use crate::paths::Paths;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{env, net::IpAddr};
use wrapper_protocol::{DEFAULT_DEV_PORT, DEFAULT_PORT, canonical_address, valid_name};
use wrapper_state::{lock_file, private_dir, read_private, write_private};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Remote {
    #[default]
    Ask,
    Off,
    Tunnel,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Gateway {
    pub port: Option<u16>,
    pub bind: Option<IpAddr>,
    pub hosts: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Config {
    prefix: Option<String>,
    pub remote: Remote,
    pub gateway: Gateway,
}

impl Config {
    pub fn load(paths: &Paths) -> Result<Self> {
        let path = paths.config.join("config.json");
        let mut config: Self = read_private(&path)
            .with_context(|| format!("check {} and its permissions (0600)", path.display()))?
            .unwrap_or_default();
        for address in &mut config.gateway.hosts {
            *address = canonical_address(address).context("invalid gateway.hosts entry")?;
        }
        Ok(config)
    }

    pub fn set_remote(paths: &Paths, remote: Remote) -> Result<()> {
        private_dir(&paths.config)?;
        let lock = lock_file(&paths.config.join("config.lock"))?;
        lock.lock()?;
        let path = paths.config.join("config.json");
        let mut all = read_private::<Map<String, Value>>(&path)?.unwrap_or_default();
        all.insert("remote".into(), serde_json::to_value(remote)?);
        write_private(&path, &all)
    }

    pub fn port(&self, dev: bool) -> Result<u16> {
        let port = match env::var("WRAPPER_GATEWAY_PORT") {
            Ok(s) => s.parse().context("invalid WRAPPER_GATEWAY_PORT")?,
            Err(_) => {
                self.gateway
                    .port
                    .unwrap_or(if dev { DEFAULT_DEV_PORT } else { DEFAULT_PORT })
            }
        };
        ensure!(port != 0, "gateway port must be between 1 and 65535");
        Ok(port)
    }

    pub fn prefix(&self) -> u8 {
        let raw = env::var("WRAPPER_PREFIX").ok();
        raw.as_deref()
            .and_then(parse_prefix)
            .or_else(|| self.prefix.as_deref().and_then(parse_prefix))
            .unwrap_or(0x1c)
    }
}

pub fn toggle(key: &str) -> bool {
    !matches!(
        env::var(key)
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "0" | "false" | "off"
    )
}

pub fn hostname() -> String {
    let name = rustix::system::uname();
    let name = name.nodename().to_string_lossy();
    let name = name.trim().trim_end_matches(".local");
    if valid_name(name) {
        name.into()
    } else {
        "wrapper".into()
    }
}

fn parse_prefix(input: &str) -> Option<u8> {
    let value = input.trim().to_ascii_lowercase();
    let byte = if let Some(hex) = value.strip_prefix("0x") {
        u8::from_str_radix(hex, 16).ok()?
    } else {
        let key = value
            .strip_prefix("ctrl+")
            .or_else(|| value.strip_prefix('^'))
            .unwrap_or(&value);
        match key.as_bytes() {
            [key @ (b'a'..=b'z' | b'\\'..=b'_')] => key & 31,
            [b'\\', b'\\'] => 0x1c,
            _ => return None,
        }
    };
    ((1..=31).contains(&byte) && !matches!(byte, 3 | 4 | 9 | 10 | 13 | 26 | 27)).then_some(byte)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn key_forms_and_reserved_keys() {
        for s in ["ctrl+G", "^G", "g", "0x07"] {
            assert_eq!(parse_prefix(s), Some(7));
        }
        for s in [
            "", "Ctrl+C", "^Z", "0x00", "0x1b", "ctrl+tab", "ctrl+d", "ctrl+1",
        ] {
            assert_eq!(parse_prefix(s), None);
        }
        assert_eq!(parse_prefix(r"ctrl+\"), Some(28));
    }

    #[test]
    fn opt_in_preserves_unrelated_preferences() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths {
            state: tmp.path().join("state"),
            config: tmp.path().join("config"),
            dev: true,
        };
        assert_eq!(Config::load(&paths).unwrap().remote, Remote::Ask);
        assert!(!paths.config.exists());
        private_dir(&paths.config).unwrap();
        let file = paths.config.join("config.json");
        write_private(
            &file,
            &json!({"gateway":{"hosts":["WS://box:80/"]}, "custom":true}),
        )
        .unwrap();
        Config::set_remote(&paths, Remote::Off).unwrap();
        let cfg = Config::load(&paths).unwrap();
        assert_eq!(cfg.gateway.hosts, ["ws://box"]);
        assert_eq!(cfg.remote, Remote::Off);
        assert_eq!(
            read_private::<Value>(&file).unwrap().unwrap()["custom"],
            true
        );
        write_private(&file, &json!({"remote":"auto"})).unwrap();
        assert!(Config::load(&paths).is_err());
    }
}
