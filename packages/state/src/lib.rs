//! Small, per-user files shared by independent `wrapper` processes.
//! A reader sees one complete snapshot. Only writers take the registry lock.

use anyhow::{Context, Result, ensure};
use rustix::fs::{Mode, OFlags, open};
use rustix::process::{Pid, getuid, test_kill_process};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::fs::{self, DirBuilder, File};
use std::io::{BufReader, BufWriter, ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::Path;
use tempfile::NamedTempFile;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;

pub fn now() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .expect("UTC date")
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
    pub local_token: String,
}

#[derive(Serialize, Deserialize)]
struct Registry {
    version: u8,
    sessions: Vec<SessionRecord>,
}

pub fn list_sessions(state_dir: &Path) -> Result<Vec<SessionRecord>> {
    let path = state_dir.join("sessions.json");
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
        &state_dir.join("sessions.json"),
        &Registry {
            version: 1,
            sessions,
        },
    )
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

pub fn unregister(state_dir: &Path, id: &str) -> Result<()> {
    edit(state_dir, |sessions| {
        sessions.retain(|s| s.id != id);
        Ok(())
    })
}
