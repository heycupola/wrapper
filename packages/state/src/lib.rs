//! Small, per-user files shared by independent `wrapper` processes.
//! A reader sees one complete snapshot. Only writers take the registry lock.

use anyhow::{Context, Result, ensure};
use rustix::fs::{Mode, OFlags, open};
use rustix::process::{Pid, getuid, test_kill_process};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::fs::{self, DirBuilder, File};
use std::io::{BufReader, BufWriter, ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::os::unix::net::UnixDatagram;
use std::path::Path;
use tempfile::NamedTempFile;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;

pub fn now() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .expect("UTC date")
}

/// Seconds since a time as [`now`] writes it. A clock that is a little ahead
/// on another computer makes no negative time.
pub fn seconds_since(time: &str) -> Option<u64> {
    let time = OffsetDateTime::parse(time, &Rfc3339).ok()?;
    let passed = (OffsetDateTime::now_utc() - time).whole_seconds();
    Some(u64::try_from(passed).unwrap_or(0))
}

/// Only use for directories dedicated to Wrapper, never an XDG root.
pub fn private_dir(path: &Path) -> Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(path)?;
    let meta = path.symlink_metadata()?;
    ensure!(
        meta.is_dir() && meta.uid() == getuid().as_raw(),
        "not a user-owned directory: {}",
        path.display()
    );
    if meta.mode() & 0o077 != 0 {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn private_file(path: &Path, flags: OFlags) -> std::io::Result<File> {
    let fd = open(
        path,
        flags | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
        Mode::RUSR | Mode::WUSR,
    )?;
    let file = File::from(fd);
    let meta = file.metadata()?;
    if !meta.is_file() || meta.uid() != getuid().as_raw() || meta.mode() & 0o077 != 0 {
        return Err(ErrorKind::PermissionDenied.into());
    }
    Ok(file)
}

/// Unlike missing files, corrupt or unsafe files are never silently replaced.
pub fn read_private<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    let file = match private_file(path, OFlags::RDONLY) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        other => other.with_context(|| format!("reading {}", path.display()))?,
    };
    ensure!(file.metadata()?.len() <= MAX_FILE_BYTES, "file too large");
    let reader = BufReader::new(file.take(MAX_FILE_BYTES));
    serde_json::from_reader(reader)
        .map(Some)
        .with_context(|| format!("invalid JSON in {}", path.display()))
}

/// The parent must already exist. NamedTempFile creates a 0600 file on Unix.
pub fn write_private<T: Serialize + ?Sized>(path: &Path, value: &T) -> Result<()> {
    let mut file = NamedTempFile::new_in(path.parent().context("missing parent directory")?)?;
    {
        let mut writer = BufWriter::new(&mut file);
        serde_json::to_writer(&mut writer, value)?;
        writer.flush()?;
    }
    ensure!(
        file.as_file().metadata()?.len() <= MAX_FILE_BYTES,
        "file too large"
    );
    file.persist(path)?;
    Ok(())
}

/// Keep the lock inode in place. The kernel releases the lock on crash or exit.
pub fn lock_file(path: &Path) -> Result<File> {
    Ok(private_file(path, OFlags::RDWR | OFlags::CREATE)?)
}

pub fn alive(pid: u32) -> bool {
    i32::try_from(pid)
        .ok()
        .and_then(Pid::from_raw)
        .is_some_and(|p| test_kill_process(p).is_ok())
}

/// Never expose this structure directly in device replies or logs.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRecord {
    pub id: String,
    pub pid: u32,
    pub port: u16,
    pub cwd: String,
    pub shell: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub created_at: String,
    pub shared: bool,
    #[serde(default)]
    pub guest_input: bool,
    /// The program said that it waits for a person.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub waiting: bool,
    /// What it waits for, when Wrapper knows. Never any text of the session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<Wait>,
    pub local_token: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wait {
    /// Like `created_at`.
    pub since: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<WaitKind>,
    /// The name of the agent that waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// The id of a question that the session's host holds in memory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WaitKind {
    /// It may not go on without a yes.
    Permission,
    Question,
    /// It has finished.
    Message,
}

impl WaitKind {
    pub fn as_str(self) -> &'static str {
        match self {
            WaitKind::Permission => "permission",
            WaitKind::Question => "question",
            WaitKind::Message => "message",
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Registry {
    version: u8,
    sessions: Vec<SessionRecord>,
}

/// Wrapper Classic owns `sessions.json` in the same directory (with live
/// share flags and optional tokens). Never read, write or migrate it here.
pub const REGISTRY_FILE: &str = "sessions-direct.json";
pub const REGISTRY_EVENTS: &str = "sessions.sock";

pub fn list_sessions(state_dir: &Path) -> Result<Vec<SessionRecord>> {
    let path = state_dir.join(REGISTRY_FILE);
    // Older CLIs created a zero-length registry before registering a session.
    if path
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() == 0)
    {
        return Ok(Vec::new());
    }
    let Some(mut registry) = read_private::<Registry>(&path)? else {
        return Ok(Vec::new());
    };
    ensure!(
        registry.version == 1,
        "unsupported session registry version"
    );
    registry.sessions.retain(|s| {
        !s.id.is_empty()
            && s.id.len() <= 64
            && s.port > 0
            && !s.local_token.is_empty()
            && s.local_token.len() <= 512
            && alive(s.pid)
    });
    Ok(registry.sessions)
}

fn edit(
    state_dir: &Path,
    change: impl FnOnce(&mut Vec<SessionRecord>) -> Result<()>,
) -> Result<()> {
    private_dir(state_dir)?;
    let lock = lock_file(&state_dir.join("sessions.lock"))?;
    lock.lock()?;
    let mut sessions = list_sessions(state_dir)?;
    change(&mut sessions)?;
    write_private(
        &state_dir.join(REGISTRY_FILE),
        &Registry {
            version: 1,
            sessions,
        },
    )?;
    // A hint, not a second source of truth. Never wait for a gateway (or
    // start one) on the host input path. Lost hints are covered by its stat.
    let socket = state_dir.join(REGISTRY_EVENTS);
    if socket.exists()
        && let Ok(tx) = UnixDatagram::unbound()
        && tx.set_nonblocking(true).is_ok()
    {
        let _ = tx.send_to(&[1], socket);
    }
    Ok(())
}

pub fn register(state_dir: &Path, record: SessionRecord) -> Result<()> {
    edit(state_dir, |sessions| {
        ensure!(
            !sessions.iter().any(|s| s.id == record.id),
            "duplicate session"
        );
        sessions.push(record);
        Ok(())
    })
}

pub fn set_share(state_dir: &Path, id: &str, shared: bool, guest_input: bool) -> Result<()> {
    edit(state_dir, |sessions| {
        let record = sessions
            .iter_mut()
            .find(|s| s.id == id)
            .context("session ended")?;
        record.shared = shared;
        record.guest_input = shared && guest_input;
        Ok(())
    })
}

/// What the program itself says. Writes nothing when it is known already.
pub fn set_waiting(state_dir: &Path, id: &str, waiting: bool) -> Result<()> {
    if record(state_dir, id)?.waiting == waiting {
        return Ok(());
    }
    let wait = waiting.then(|| Wait {
        since: now(),
        kind: None,
        agent: None,
        question: None,
    });
    set_wait(state_dir, id, wait)
}

/// What the session's host found out.
pub fn set_wait(state_dir: &Path, id: &str, wait: Option<Wait>) -> Result<()> {
    let current = record(state_dir, id)?;
    if current.waiting == wait.is_some() && current.wait == wait {
        return Ok(());
    }
    edit(state_dir, |sessions| {
        if let Some(record) = sessions.iter_mut().find(|s| s.id == id) {
            record.waiting = wait.is_some();
            record.wait = wait;
        }
        Ok(())
    })
}

fn record(state_dir: &Path, id: &str) -> Result<SessionRecord> {
    let mut sessions = list_sessions(state_dir)?.into_iter();
    sessions.find(|s| s.id == id).context("session ended")
}

/// Differs whenever the registry was written: it is replaced by rename.
pub type Stamp = (u64, u64, i64, i64);

pub fn stamp(state_dir: &Path) -> Option<Stamp> {
    let meta = state_dir.join(REGISTRY_FILE).symlink_metadata().ok()?;
    Some((meta.ino(), meta.len(), meta.mtime(), meta.mtime_nsec()))
}

pub fn unregister(state_dir: &Path, id: &str) -> Result<()> {
    edit(state_dir, |sessions| {
        sessions.retain(|s| s.id != id);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(n: u32) -> SessionRecord {
        SessionRecord {
            id: n.to_string(),
            pid: std::process::id(),
            port: 1000,
            cwd: "/".into(),
            shell: "sh".into(),
            label: None,
            created_at: now(),
            shared: false,
            guest_input: false,
            waiting: false,
            wait: None,
            local_token: "local".into(),
        }
    }

    #[test]
    fn simultaneous_hosts_do_not_lose_writes() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("wrapper");
        std::thread::scope(|scope| {
            for n in 0..12 {
                let dir = &dir;
                scope.spawn(move || {
                    register(dir, record(n)).unwrap();
                    set_share(dir, &n.to_string(), n % 2 == 0, true).unwrap();
                });
            }
        });
        let sessions = list_sessions(&dir).unwrap();
        assert_eq!(sessions.len(), 12);
        assert!(
            sessions.iter().all(|s| s.shared == s.guest_input
                && s.shared == (s.id.parse::<u32>().unwrap() % 2 == 0))
        );
        assert!(register(&dir, record(0)).is_err());
        assert_eq!(dir.metadata().unwrap().mode() & 0o777, 0o700);
        assert_eq!(
            dir.join(REGISTRY_FILE).metadata().unwrap().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn reject_symlinks_public_files_and_invalid_json_without_overwriting() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let file = dir.join(REGISTRY_FILE);
        let other = dir.join("other");
        write_private(&other, &42).unwrap();
        std::os::unix::fs::symlink(&other, &file).unwrap();
        assert!(register(dir, record(1)).is_err());
        assert!(file.is_symlink());
        assert_eq!(read_private::<u32>(&other).unwrap(), Some(42));
        fs::remove_file(&file).unwrap();
        fs::rename(&other, &file).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read_private::<u32>(&file).is_err());
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(register(dir, record(1)).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "42");
    }

    #[test]
    fn filters_dead_hosts_and_unshares_guest_access() {
        let dir = tempfile::tempdir().unwrap();
        let mut stale = record(0);
        stale.pid = 0;
        register(dir.path(), stale).unwrap();
        assert!(list_sessions(dir.path()).unwrap().is_empty());
        register(dir.path(), record(1)).unwrap();
        set_share(dir.path(), "1", true, true).unwrap();
        set_share(dir.path(), "1", false, true).unwrap();
        assert!(!list_sessions(dir.path()).unwrap()[0].guest_input);
        unregister(dir.path(), "1").unwrap();
        assert!(list_sessions(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn classic_registry_is_never_listed_or_rewritten() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let classic = dir.join("sessions.json");
        let pid = std::process::id();
        let bytes = format!(
            r#"{{"version":1,"sessions":[{{"id":"CLASSICAAAAA","pid":{pid},"port":4100,"cwd":"/","shell":"/bin/zsh","createdAt":"2026-01-01T00:00:00Z","shared":true,"guestInput":true,"localToken":"classic-token"}},{{"id":"CLASSICBBBBB","pid":{pid},"port":4101,"cwd":"/","shell":"/bin/zsh","createdAt":"2026-01-01T00:00:00Z","shared":true}}]}}"#
        );
        fs::write(&classic, &bytes).unwrap();
        fs::set_permissions(&classic, fs::Permissions::from_mode(0o600)).unwrap();
        let before = classic.symlink_metadata().unwrap();

        assert!(list_sessions(dir).unwrap().is_empty());
        assert!(set_share(dir, "CLASSICAAAAA", false, false).is_err());
        assert!(set_share(dir, "CLASSICBBBBB", false, false).is_err());
        register(dir, record(1)).unwrap();
        let ids: Vec<_> = list_sessions(dir)
            .unwrap()
            .into_iter()
            .map(|s| s.id)
            .collect();
        assert_eq!(ids, ["1"]);
        unregister(dir, "CLASSICAAAAA").unwrap();
        unregister(dir, "1").unwrap();
        assert!(list_sessions(dir).unwrap().is_empty());

        let after = classic.symlink_metadata().unwrap();
        assert_eq!(fs::read(&classic).unwrap(), bytes.as_bytes());
        assert_eq!(
            (after.ino(), after.mtime(), after.mtime_nsec(), after.mode()),
            (
                before.ino(),
                before.mtime(),
                before.mtime_nsec(),
                before.mode()
            )
        );
        assert!(!dir.join("sessions.json.lock").exists());
    }
}
