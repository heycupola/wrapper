//! Section 8: the CLI session registry, read through `wrapper_state`.

use std::os::unix::fs::MetadataExt;
use std::path::Path;
use wrapper_state::{SessionRecord, list_sessions};

use crate::util::{clip_utf16, log};

/// Live records (shared or not). A broken registry reads as empty: nothing is exposed.
pub(crate) fn load(state_dir: &Path) -> Vec<SessionRecord> {
    match list_sessions(state_dir) {
        Ok(records) => records,
        Err(e) => {
            log!("session registry unreadable: {e:#}");
            Vec::new()
        }
    }
}

/// Cheap change detector for `sessions.json` (it is replaced by rename).
pub(crate) fn stamp(state_dir: &Path) -> Option<(u64, u64, i64, i64)> {
    let meta = state_dir.join("sessions.json").symlink_metadata().ok()?;
    Some((meta.ino(), meta.len(), meta.mtime(), meta.mtime_nsec()))
}

/// Section 4.2: the label, else the basename of the shell or wrapped command.
pub(crate) fn title(record: &SessionRecord) -> String {
    if let Some(label) = record.label.as_deref().filter(|l| !l.trim().is_empty()) {
        return clip_utf16(label, 256);
    }
    let command = record.shell.split_whitespace().next().unwrap_or("");
    let base = command.rsplit('/').next().unwrap_or("");
    clip_utf16(if base.is_empty() { "shell" } else { base }, 256)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(label: Option<&str>, shell: &str) -> SessionRecord {
        SessionRecord {
            id: "A".into(),
            pid: 1,
            port: 1,
            cwd: "/".into(),
            shell: shell.into(),
            label: label.map(Into::into),
            created_at: "x".into(),
            shared: true,
            guest_input: false,
            local_token: "t".into(),
        }
    }

    #[test]
    fn titles() {
        assert_eq!(title(&record(Some("build"), "/bin/zsh")), "build");
        assert_eq!(title(&record(None, "/opt/homebrew/bin/fish -l")), "fish");
        assert_eq!(title(&record(Some("  "), "")), "shell");
    }
}
