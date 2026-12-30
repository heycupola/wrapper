//! `wrapper setup claude`: the two Claude Code hooks that tell Wrapper when an
//! agent waits. The settings file belongs to Claude Code, so everything else
//! in it stays as it is, and a file that isn't a JSON object is never replaced.

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Map, Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::{env, fs};

/// Event, the notifications it listens for, and the command. Claude Code also
/// sends notifications that ask nothing of the person, such as a finished sign-in.
const HOOKS: [(&str, Option<&str>, &str); 2] = [
    (
        "Notification",
        Some("permission_prompt|idle_prompt|elicitation_dialog|agent_needs_input"),
        "wrapper notify --state waiting || true",
    ),
    (
        "UserPromptSubmit",
        None,
        "wrapper notify --state working || true",
    ),
];

fn settings() -> Result<PathBuf> {
    let dir = match env::var_os("CLAUDE_CONFIG_DIR").filter(|s| !s.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(
            env::var_os("HOME")
                .filter(|s| !s.is_empty())
                .context("HOME is not set")?,
        )
        .join(".claude"),
    };
    Ok(dir.join("settings.json"))
}

/// One of Wrapper's hooks: any command that reports this state to `wrapper notify`.
fn ours(entry: &Value, command: &str) -> bool {
    let state = command.split(" ||").next().unwrap_or(command);
    entry["hooks"].as_array().is_some_and(|hooks| {
        hooks
            .iter()
            .any(|hook| hook["command"].as_str().is_some_and(|c| c.contains(state)))
    })
}

/// Returns whether anything changed.
fn apply(root: &mut Map<String, Value>, remove: bool) -> Result<bool> {
    let mut changed = false;
    if remove {
        let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) else {
            return Ok(false);
        };
        for (event, _, command) in HOOKS {
            let Some(list) = hooks.get_mut(event).and_then(Value::as_array_mut) else {
                continue;
            };
            let before = list.len();
            list.retain(|entry| !ours(entry, command));
            changed |= list.len() != before;
            if list.is_empty() {
                hooks.remove(event);
            }
        }
        if hooks.is_empty() {
            root.remove("hooks");
        }
        return Ok(changed);
    }
    let hooks = root.entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().context("`hooks` is not an object")?;
    for (event, matcher, command) in HOOKS {
        let list = hooks.entry(event).or_insert_with(|| json!([]));
        let list = list
            .as_array_mut()
            .with_context(|| format!("`hooks.{event}` is not a list"))?;
        if !list.iter().any(|entry| ours(entry, command)) {
            let mut entry = Map::new();
            if let Some(matcher) = matcher {
                entry.insert("matcher".into(), matcher.into());
            }
            entry.insert(
                "hooks".into(),
                json!([{ "type": "command", "command": command }]),
            );
            list.push(Value::Object(entry));
            changed = true;
        }
    }
    Ok(changed)
}

fn edit(path: &Path, remove: bool) -> Result<bool> {
    let mut root = match fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => Map::new(),
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(root)) => root,
            _ => bail!("{} is not a JSON object; left unchanged", path.display()),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Map::new(),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    };
    if !apply(&mut root, remove)? {
        return Ok(false);
    }
    let dir = path.parent().context("no settings directory")?;
    fs::create_dir_all(dir)?;
    // Through a link, the file it points to is the one to replace.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let mut file = tempfile::NamedTempFile::new_in(target.parent().unwrap_or(dir))?;
    let mut text = serde_json::to_string_pretty(&root)?;
    text.push('\n');
    file.write_all(text.as_bytes())?;
    if let Ok(meta) = fs::metadata(&target) {
        file.as_file().set_permissions(meta.permissions())?;
    }
    file.persist(&target)?;
    Ok(true)
}

pub fn claude(remove: bool) -> Result<()> {
    let path = settings()?;
    ensure!(
        remove || path.parent().is_some_and(Path::exists),
        "{} does not exist. Start Claude Code once, then run this again.",
        path.parent().unwrap_or(&path).display()
    );
    let changed = edit(&path, remove)?;
    match (remove, changed) {
        (false, true) => println!(
            "Added two hooks to {}.\nClaude Code now tells Wrapper when it waits for you. Start a new Claude Code session to use them.",
            path.display()
        ),
        (false, false) => println!("The hooks are already in {}.", path.display()),
        (true, true) => println!("Removed Wrapper's hooks from {}.", path.display()),
        (true, false) => println!("No Wrapper hooks in {}.", path.display()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_once_keeps_the_rest_and_removes_only_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(
            &path,
            r#"{"model":"opus","hooks":{"Notification":[{"hooks":[{"type":"command","command":"say done"}]}],"Stop":[]},"z":1}"#,
        )
        .unwrap();
        assert!(edit(&path, false).unwrap());
        assert!(!edit(&path, false).unwrap());
        let text = fs::read_to_string(&path).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        // Key order survives, so the user's file reads as before.
        assert!(text.find("\"model\"").unwrap() < text.find("\"hooks\"").unwrap());
        assert!(text.find("\"hooks\"").unwrap() < text.find("\"z\"").unwrap());
        let notification = value["hooks"]["Notification"].as_array().unwrap();
        assert_eq!(notification.len(), 2);
        assert_eq!(notification[0]["hooks"][0]["command"], "say done");
        assert_eq!(
            notification[1],
            json!({
                "matcher": "permission_prompt|idle_prompt|elicitation_dialog|agent_needs_input",
                "hooks": [{ "type": "command", "command": "wrapper notify --state waiting || true" }],
            })
        );
        assert_eq!(
            value["hooks"]["UserPromptSubmit"][0]["hooks"][0]["command"],
            "wrapper notify --state working || true"
        );

        assert!(edit(&path, true).unwrap());
        assert!(!edit(&path, true).unwrap());
        let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            value,
            json!({"model":"opus","hooks":{"Notification":[{"hooks":[{"type":"command","command":"say done"}]}],"Stop":[]},"z":1})
        );
    }

    #[test]
    fn a_hand_written_hook_counts_and_a_broken_file_stays() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(
            &path,
            r#"{"hooks":{"Notification":[{"hooks":[{"type":"command","command":"wrapper notify --state waiting"}]}]}}"#,
        )
        .unwrap();
        assert!(edit(&path, false).unwrap());
        let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(value["hooks"]["Notification"].as_array().unwrap().len(), 1);

        for broken in ["{ // comment\n}", "[]", "{\"hooks\":[]}"] {
            fs::write(&path, broken).unwrap();
            assert!(edit(&path, false).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), broken);
        }

        let fresh = dir.path().join("new.json");
        assert!(edit(&fresh, false).unwrap());
        assert!(edit(&fresh, true).unwrap());
        assert_eq!(fs::read_to_string(&fresh).unwrap(), "{}\n");
        assert!(!edit(&dir.path().join("missing.json"), true).unwrap());
    }
}
