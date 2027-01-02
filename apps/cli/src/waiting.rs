//! `wrapper waiting`: every program that waits for a person, on this computer
//! and on the computers that it is paired with.

use crate::{config, paths::Paths, remote, ui};
use anyhow::Result;
use futures_util::future::join_all;
use serde_json::{Value, json};
use wrapper_state::{SessionRecord, Wait, list_sessions, seconds_since};

/// What the registry says about a wait.
pub fn known(wait: &Wait) -> Value {
    let mut value = json!({ "since": wait.since });
    if let Some(kind) = wait.kind {
        value["kind"] = kind.as_str().into();
    }
    if let Some(agent) = &wait.agent {
        value["agent"] = agent.as_str().into();
    }
    value
}

pub async fn list(paths: &Paths, json: bool) -> Result<()> {
    let here = list_sessions(&paths.state)?.into_iter();
    let here = join_all(here.filter(|s| s.waiting).map(own));
    let (here, there) = tokio::join!(here, remote::sessions(paths));
    let name = config::hostname();
    let mut entries: Vec<Value> = here
        .into_iter()
        .map(|session| entry(&name, true, session))
        .collect();
    let mut unreachable = Vec::new();
    for (name, sessions) in there? {
        match sessions {
            Ok(sessions) => {
                let waiting = sessions.into_iter().filter(|s| s["waiting"] == true);
                entries.extend(waiting.map(|session| entry(&name, false, session)));
            }
            Err(e) => unreachable.push((name, e)),
        }
    }
    // An older computer does not say since when: last.
    entries.sort_by_key(|entry| std::cmp::Reverse(age(entry)));

    if json {
        let unreachable: Vec<_> = unreachable.iter().map(|(name, _)| name).collect();
        return crate::print_json(&json!({ "waiting": entries, "unreachable": unreachable }));
    }
    for (name, e) in &unreachable {
        eprintln!("{}: {}", ui::label(name), ui::label(&format!("{e:#}")));
    }
    if entries.is_empty() {
        println!("Nothing waits for you.");
    }
    for line in table(&entries) {
        println!("{line}");
    }
    Ok(())
}

/// A session of this computer in the form in which others send theirs.
async fn own(session: SessionRecord) -> Value {
    let mut value = json!({
        "id": session.id,
        "title": session.label.as_ref().unwrap_or(&session.shell),
        "cwd": session.cwd,
    });
    if let Some(wait) = &session.wait {
        value["wait"] = known(wait);
        if let Some(id) = &wait.question
            && let Some(question) = wrapper_gateway::question::fetch(&session, id).await
        {
            value["wait"]["question"] = question;
        }
    }
    value
}

fn entry(computer: &str, local: bool, session: Value) -> Value {
    let wait = &session["wait"];
    let mut entry = json!({
        "computer": computer,
        "local": local,
        "session": { "id": session["id"], "title": session["title"], "cwd": session["cwd"] },
    });
    for key in ["since", "kind", "agent"] {
        if let Some(value) = wait.get(key) {
            entry[key] = value.clone();
        }
    }
    if let Some(question) = wait.get("question") {
        let choices = question["choices"].as_array();
        let choices = choices.map(|c| c.iter().map(|c| c["label"].clone()).collect::<Vec<_>>());
        entry["question"] = json!({
            "text": question["text"],
            "command": question["command"],
            "complete": question["complete"],
            "choices": choices,
        });
    }
    entry
}

fn age(entry: &Value) -> Option<u64> {
    seconds_since(entry["since"].as_str()?)
}

fn table(entries: &[Value]) -> Vec<String> {
    let rows: Vec<[String; 4]> = entries
        .iter()
        .map(|entry| {
            let session = &entry["session"];
            let cwd = session["cwd"].as_str().unwrap_or_default();
            let folder = cwd.trim_end_matches('/').rsplit('/').next();
            let folder = folder.filter(|f| !f.is_empty()).unwrap_or("/");
            let computer = entry["computer"].as_str().unwrap_or_default();
            let agent = entry["agent"].as_str().or(session["title"].as_str());
            [
                age(entry).map_or_else(|| "?".into(), ago),
                agent.unwrap_or_default().to_owned(),
                format!("{folder} on {computer}"),
                what(entry),
            ]
            .map(|text| ui::label(&text))
        })
        .collect();
    let width = |i: usize| rows.iter().map(|row| row[i].chars().count()).max();
    let [age, agent, place] = [0, 1, 2].map(|i| width(i).unwrap_or(0));
    rows.iter()
        .map(|[a, b, c, d]| format!("{a:>age$}  {b:agent$}  {c:place$}  {d}"))
        .collect()
}

fn ago(seconds: u64) -> String {
    match seconds {
        0..60 => "now".into(),
        60..3600 => format!("{} min", seconds / 60),
        3600..86400 => format!("{} h", seconds / 3600),
        _ => format!("{} d", seconds / 86400),
    }
}

/// One line. A command is shown from its start, and as cut off when it is.
fn what(entry: &Value) -> String {
    const MAX: usize = 100;
    let question = &entry["question"];
    let one_line = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let (before, text) = match (question["command"].as_str(), question["text"].as_str()) {
        (Some(command), _) => ("run: ", one_line(command)),
        (None, Some(text)) => ("", one_line(text)),
        (None, None) => {
            return match entry["kind"].as_str() {
                Some("permission") => "asks for permission",
                Some("question") => "asks something",
                Some("message") => "has finished",
                _ => "waits",
            }
            .into();
        }
    };
    let cut = text.chars().count() > MAX || question["complete"] == false;
    let text: String = text.chars().take(MAX).collect();
    format!("{before}{text}{}", if cut { " …" } else { "" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_line_up() {
        let session = |agent: &str, cwd: &str, wait: Value| {
            let mut session = json!({ "id": "A", "title": "zsh", "cwd": cwd, "wait": wait });
            session["wait"]["agent"] = agent.into();
            entry("cans-macbook", true, session)
        };
        let now = wrapper_state::now();
        let entries = [
            session(
                "Claude Code",
                "/Users/can/dev/fono",
                json!({ "since": now, "kind": "permission", "question": {
                    "id": "Q", "text": "Run?\nnpm test", "command": "npm test --\n  --run", "complete": true,
                    "choices": [{ "label": "Yes", "role": "allow" }] } }),
            ),
            session("Codex", "/", json!({ "since": now, "kind": "message" })),
            entry(
                "studio",
                false,
                json!({ "id": "B", "title": "vim\u{1b}", "cwd": "/srv/relic/" }),
            ),
        ];
        assert_eq!(
            table(&entries),
            [
                "now  Claude Code  fono on cans-macbook  run: npm test -- --run",
                "now  Codex        / on cans-macbook     has finished",
                "  ?  vim          relic on studio       waits",
            ]
        );
        assert_eq!(entries[0]["question"]["choices"], json!(["Yes"]));
        assert!(entries[0]["question"].get("id").is_none());
    }

    #[test]
    fn a_cut_off_command_says_so() {
        let entry = json!({ "question": { "command": "cat", "text": "", "complete": false } });
        assert_eq!(what(&entry), "run: cat …");
    }

    #[test]
    fn ages() {
        for (seconds, text) in [
            (0, "now"),
            (59, "now"),
            (60, "1 min"),
            (7200, "2 h"),
            (200_000, "2 d"),
        ] {
            assert_eq!(ago(seconds), text);
        }
    }
}
