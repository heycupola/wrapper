//! Notifications for devices that are not connected (GATEWAY.md section 4.5).
//! The gateway seals what the notification says with the device's key and
//! hands it to a relay, which passes it to Apple or Google unread.

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use wrapper_protocol::{risks, seal_push};

use crate::gateway::Shared;
use crate::store::PushTarget;
use crate::util::{b64, b64_32, log, random};

const TIMEOUT: Duration = Duration::from_secs(10);

/// One notification for one device.
pub(crate) struct Job {
    pub device_id: String,
    pub target: PushTarget,
    /// The JSON the device opens with its key.
    pub text: String,
}

/// Longer commands are for the app: a notification shows a few lines.
const MAX_COMMAND: usize = 256;
const MAX_COMMAND_LINES: usize = 4;

/// A question that can be answered from a notification.
pub(crate) struct Ask<'a> {
    pub id: &'a str,
    /// The whole command.
    pub command: &'a str,
    /// The choices that allow it once, and that refuse it.
    pub allow: usize,
    pub deny: usize,
}

impl<'a> Ask<'a> {
    /// `None` when `question` (section 4.2) is not a whole command with a
    /// choice for each button.
    pub fn of(question: &'a Value) -> Option<Ask<'a>> {
        let choices = question["choices"].as_array()?;
        let choice = |role: &str| {
            let fits = |c: &Value| c["role"] == role && c["terminal"] != true;
            choices.iter().position(fits)
        };
        (question["complete"] == true).then_some(())?;
        Some(Ask {
            id: question["id"].as_str()?,
            command: question["command"].as_str()?,
            allow: choice("allow")?,
            deny: choice("deny")?,
        })
    }
}

/// Adds the question to what the notification says, or nothing when the
/// person has to open the app: for a command with a risk (section 4.7), and
/// for one that does not fit. It is never shortened.
pub(crate) fn add_question(text: &mut Value, ask: &Ask<'_>, max: usize) {
    let short = ask.command.encode_utf16().count() <= MAX_COMMAND
        && ask.command.lines().count() <= MAX_COMMAND_LINES;
    if ask.command.trim().is_empty() || !short || !risks(ask.command).is_empty() {
        return;
    }
    text["question"] = json!({
        "id": ask.id, "command": ask.command, "allow": ask.allow, "deny": ask.deny,
    });
    if text.to_string().len() > max
        && let Some(text) = text.as_object_mut()
    {
        text.remove("question");
    }
}

/// The relay, or an error that says why this address cannot be one.
pub(crate) fn relay(url: &str) -> Result<reqwest::Url> {
    let parsed = reqwest::Url::parse(url).context("the notification relay is not a URL")?;
    let host = parsed.host_str().unwrap_or_default();
    let local = matches!(host, "localhost" | "127.0.0.1" | "[::1]");
    ensure!(
        parsed.scheme() == "https" || (parsed.scheme() == "http" && local),
        "the notification relay must use https"
    );
    ensure!(
        parsed.username().is_empty() && parsed.password().is_none(),
        "the notification relay must not carry a password"
    );
    Ok(parsed)
}

pub(crate) async fn run(
    shared: Arc<Shared>,
    url: reqwest::Url,
    mut jobs: mpsc::UnboundedReceiver<Job>,
) {
    let client = match reqwest::Client::builder().timeout(TIMEOUT).build() {
        Ok(client) => client,
        Err(e) => {
            log!(1; "notifications are unavailable: {e}");
            return;
        }
    };
    while let Some(job) = jobs.recv().await {
        match send(&client, &url, &job).await {
            Ok(Sent::Delivered) => log!(3; "notified {}", job.device_id),
            Ok(Sent::Gone) => {
                log!("{} no longer accepts notifications", job.device_id);
                shared.forget_push(&job.device_id, &job.target);
            }
            Err(e) => log!("could not notify {}: {e:#}", job.device_id),
        }
    }
}

enum Sent {
    Delivered,
    /// The notification service no longer knows the token.
    Gone,
}

async fn send(client: &reqwest::Client, url: &reqwest::Url, job: &Job) -> Result<Sent> {
    let key = b64_32(&job.target.key).context("invalid key")?;
    let sealed = seal_push(&key, &random::<12>(), job.text.as_bytes())?;
    let mut body = json!({
        "v": 1,
        "service": job.target.service,
        "token": job.target.token,
        "data": b64(&sealed),
    });
    if job.target.sandbox {
        body["sandbox"] = true.into();
    }
    let status = client.post(url.clone()).json(&body).send().await?.status();
    match status.as_u16() {
        200..=299 => Ok(Sent::Delivered),
        410 => Ok(Sent::Gone),
        code => bail!("the relay answered {code}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_short_command_without_a_risk_travels() {
        let text = |command: &str, max| {
            let mut text = json!({ "v": 1, "state": "waiting" });
            let ask = Ask {
                id: "q1",
                command,
                allow: 0,
                deny: 2,
            };
            add_question(&mut text, &ask, max);
            text.get("question").cloned()
        };
        assert_eq!(
            text("cargo test", 996),
            Some(json!({ "id": "q1", "command": "cargo test", "allow": 0, "deny": 2 }))
        );
        let long = format!("echo {}", "a".repeat(252));
        for command in [
            "rm -rf build",
            "git push --force",
            " ",
            &long,
            "a\nb\nc\nd\ne",
        ] {
            assert_eq!(text(command, 996), None, "{command}");
        }
        assert!(text(&long[..256], 996).is_some());
        // Quotes and other scripts take more room than they have characters.
        assert_eq!(text(&"語".repeat(250), 700), None);
    }

    #[test]
    fn relay_addresses() {
        assert!(relay("https://wrapper.sh/api/push").is_ok());
        assert!(relay("http://127.0.0.1:8080/push").is_ok());
        assert!(relay("http://localhost/push").is_ok());
        for bad in [
            "http://wrapper.sh/api/push",
            "https://user:secret@wrapper.sh/api/push",
            "ftp://wrapper.sh",
            "wrapper.sh/api/push",
            "",
        ] {
            assert!(relay(bad).is_err(), "{bad}");
        }
    }
}
