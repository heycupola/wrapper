//! What Wrapper shows besides program output: the window-title HUD, one-line
//! messages at an idle prompt, and desktop notifications. The title is used
//! for persistent state because full-screen programs leave it alone.

use std::process::Stdio;

pub(crate) const BEL: &[u8] = b"\x07";
pub(crate) const CLEAR_TITLE: &[u8] = b"\x1b]0;\x07";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    Host,
    Viewer,
}

pub(crate) struct Hud<'a> {
    pub role: Role,
    pub tag: &'a str,
    /// Host: `local` or `shared`. Viewer: `connecting`, `local`, `remote`.
    pub status: &'a str,
    /// Host: what guests may do. Viewer: whether this terminal may type.
    pub access: Option<&'a str>,
    pub armed: bool,
}

impl Hud<'_> {
    pub fn title(&self) -> Vec<u8> {
        let role = match self.role {
            Role::Host => "host",
            Role::Viewer => "viewer",
        };
        let access = self.access.map(|a| format!(" • {a}")).unwrap_or_default();
        let identity = format!("{role} • {} • {}{access}", self.tag, self.status);
        let text = if self.armed {
            let commands = match self.role {
                Role::Host => "s share • u unshare • w typing • ? status",
                Role::Viewer => "d detach • ? status",
            };
            format!("● {identity} | {commands}")
        } else {
            format!("wrapper • {identity}")
        };
        let mut out = b"\x1b]0;".to_vec();
        out.extend_from_slice(one_line(&text, 120).as_bytes());
        out.extend_from_slice(BEL);
        out
    }
}

pub(crate) fn controls_hint(role: Role, prefix: &str) -> String {
    match role {
        Role::Host => format!("controls: {prefix} then s share | u unshare | w typing | ? status"),
        Role::Viewer => format!("controls: {prefix} then d detach | ? status"),
    }
}

/// A line of its own below the cursor; only written at an idle prompt or
/// before a viewer has drawn anything, never over a full-screen program.
pub(crate) fn inline(text: &str) -> Vec<u8> {
    format!("\r\n\x1b[2m[wrapper]\x1b[22m {}\r\n", one_line(text, 240)).into_bytes()
}

/// First line only, without control characters, at most `max` characters,
/// so nothing can end an escape sequence early or move the cursor.
pub(crate) fn one_line(text: &str, max: usize) -> String {
    text.lines()
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| {
            !c.is_control()
                && !('\u{202A}'..='\u{202E}').contains(c)
                && !('\u{2066}'..='\u{2069}').contains(c)
        })
        .take(max)
        .collect()
}

/// Where desktop notifications go; tests record them instead.
#[derive(Clone)]
pub(crate) enum Notifier {
    Desktop,
    #[cfg(test)]
    Record(std::sync::Arc<std::sync::Mutex<Vec<String>>>),
}

impl Notifier {
    pub fn send(&self, body: &str) {
        match self {
            Notifier::Desktop => notify("wrapper", body),
            #[cfg(test)]
            Notifier::Record(sent) => sent.lock().unwrap().push(body.to_owned()),
        }
    }
}

/// Fire and forget. A missing notifier is not an error worth reporting.
fn notify(title: &str, body: &str) {
    let clean = |s: &str| one_line(s, 200).replace(['"', '\\'], "");
    let (title, body) = (clean(title), clean(body));
    let mut cmd = if cfg!(target_os = "macos") {
        let mut cmd = tokio::process::Command::new("osascript");
        cmd.arg("-e").arg(format!(
            "display notification \"{body}\" with title \"{title}\""
        ));
        cmd
    } else {
        let mut cmd = tokio::process::Command::new("notify-send");
        cmd.arg(title).arg(body);
        cmd
    };
    let _ = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles() {
        let hud = Hud {
            role: Role::Host,
            tag: "4J8K2P",
            status: "shared",
            access: Some("view"),
            armed: false,
        };
        assert_eq!(
            hud.title(),
            "\x1b]0;wrapper • host • 4J8K2P • shared • view\x07".as_bytes()
        );
        let armed = Hud {
            role: Role::Viewer,
            tag: "4J8K2P",
            status: "local",
            access: None,
            armed: true,
        };
        assert_eq!(
            armed.title(),
            "\x1b]0;● viewer • 4J8K2P • local | d detach • ? status\x07".as_bytes()
        );
    }

    #[test]
    fn one_line_strips_controls() {
        assert_eq!(one_line("ok\x07\x1b]0;x\nsecond", 50), "ok]0;x");
        assert_eq!(one_line("a\u{202E}b", 50), "ab");
        assert_eq!(one_line("abcdef", 3), "abc");
        assert_eq!(inline("hi"), b"\r\n\x1b[2m[wrapper]\x1b[22m hi\r\n");
    }
}
