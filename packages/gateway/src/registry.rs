//! Section 8: the CLI session registry, read through `wrapper_state`.

use std::os::unix::fs::MetadataExt;
use std::path::Path;
use wrapper_state::{REGISTRY_FILE, SessionRecord, list_sessions};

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

/// Cheap change detector for the registry file (it is replaced by rename).
pub(crate) fn stamp(state_dir: &Path) -> Option<(u64, u64, i64, i64)> {
    let meta = state_dir.join(REGISTRY_FILE).symlink_metadata().ok()?;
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

    #[test]
    fn ignores_classic_registry() {
        let dir = tempfile::tempdir().unwrap();
        let pid = std::process::id();
        let classic = dir.path().join("sessions.json");
        std::fs::write(
            &classic,
            format!(
                r#"{{"version":1,"sessions":[{{"id":"CLASSICAAAAA","pid":{pid},"port":4100,"cwd":"/","shell":"sh","createdAt":"x","shared":true,"localToken":"t"}}]}}"#
            ),
        )
        .unwrap();
        std::fs::set_permissions(
            &classic,
            std::os::unix::fs::PermissionsExt::from_mode(0o600),
        )
        .unwrap();
        assert!(stamp(dir.path()).is_none());
        assert!(load(dir.path()).is_empty());

        let mut native = record(None, "sh");
        native.pid = pid;
        wrapper_state::register(dir.path(), native).unwrap();
        assert!(stamp(dir.path()).is_some());
        let ids: Vec<_> = load(dir.path()).into_iter().map(|r| r.id).collect();
        assert_eq!(ids, ["A"]);
    }
}
