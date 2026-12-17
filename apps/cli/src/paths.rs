use anyhow::{Context, Result};
use std::{env, path::PathBuf};

#[derive(Clone)]
pub struct Paths {
    pub state: PathBuf,
    pub config: PathBuf,
    pub dev: bool,
}

impl Paths {
    pub fn resolve() -> Result<Self> {
        let home = env::var_os("HOME")
            .filter(|s| !s.is_empty())
            .context("HOME is not set")?;
        let dev = matches!(
            env::var("WRAPPER_ENV").as_deref(),
            Ok("development" | "test")
        );
        let name = if dev { "wrapper-dev" } else { "wrapper" };
        let root = |key, fallback: &str| {
            env::var_os(key)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| PathBuf::from(&home).join(fallback))
                .join(name)
        };
        Ok(Self {
            state: root("XDG_STATE_HOME", ".local/state"),
            config: root("XDG_CONFIG_HOME", ".config"),
            dev,
        })
    }
}
