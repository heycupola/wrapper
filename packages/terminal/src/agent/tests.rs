use super::*;
use crate::screen::Terminal;
use crate::size::Size;
use wrapper_state::WaitKind::{Permission, Question as Asked};

/// Each screen of a recording at its marks.
fn marks(name: &str) -> Vec<(String, Option<String>, Vec<String>)> {
    let path = format!(
        "{}/../../tools/recordings/agents/{name}.cast",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap();
    let mut lines = text
        .lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap());
    let head = lines.next().unwrap();
    let mut terminal = Terminal::new(Size {
        cols: head["width"].as_u64().unwrap() as u16,
        rows: head["height"].as_u64().unwrap() as u16,
    });
    let mut marks = Vec::new();
    for event in lines {
        let data = event[2].as_str().unwrap();
        if event[1] == "m" {
            let screen = terminal.screen(1);
            marks.push((
                data.to_owned(),
                screen.title().map(str::to_owned),
                screen.text(),
            ));
        } else {
            terminal.feed(data.as_bytes());
        }
    }
    marks
}

const COMMAND: &str = "npm test";
const LONG: &str = "npm test -- --run src/queue/retry.test.ts src/queue/order.test.ts && git push --force origin retry-fix";

/// A recording at one mark.
fn at(agent: &str, cols: u16, mark: &str) -> (Option<String>, Vec<String>) {
    let mut marks = marks(&format!("{agent}-{cols}")).into_iter();
    let found = marks.find(|(name, ..)| name == mark);
    let (_, title, screen) = found.unwrap_or_else(|| panic!("{agent} has no {mark}"));
    (title, screen)
}

fn asked(agent: &str, cols: u16, mark: &str) -> Question {
    let (title, screen) = at(agent, cols, mark);
    match activity(by_id(agent).unwrap(), title.as_deref(), &screen) {
        Some(Activity::Asks(question)) => question,
        other => panic!("{agent} {cols} {mark}: {other:?}\n{}", screen.join("\n")),
    }
}

fn every(check: impl Fn(&Agent, u16)) {
    for agent in all() {
        for cols in [52, 120] {
            check(agent, cols);
        }
    }
}

#[test]
fn recordings_show_work_questions_and_the_end() {
    every(|agent, cols| {
        let id = &*agent.id;
        let is = |mark| {
            let (title, screen) = at(id, cols, mark);
            activity(agent, title.as_deref(), &screen)
        };
        assert_eq!(is("working"), Some(Activity::Working), "{id} {cols}");
        assert_eq!(is("finished"), Some(Activity::Idle), "{id} {cols}");

        let command = asked(id, cols, "command");
        assert_eq!(command.kind, Permission);
        assert_eq!(command.command.as_deref(), Some(COMMAND), "{id} {cols}");
        assert!(command.complete && command.text.contains(COMMAND));

        let long = asked(id, cols, "long");
        let words = squeeze_text(long.command.as_deref().unwrap());
        assert_eq!(words, squeeze_text(LONG), "{id} {cols}");
        assert!(long.complete, "{id} {cols}");

        let edit = asked(id, cols, "edit");
        assert_eq!((edit.kind, &edit.command), (Permission, &None));
        assert!(
            edit.complete && edit.text.contains("queue.conf"),
            "{edit:?}"
        );

        let question = asked(id, cols, "question");
        assert_eq!(question.kind, Asked);
        let first = question.text.lines().next();
        assert_eq!(first, Some("Which branch should I push to?"));
        let labels: Vec<_> = question.choices.iter().map(|c| &*c.label).collect();
        assert_eq!(labels[..2], ["retry-fix", "main"], "{id} {cols}");
        assert!(question.choices.iter().all(|c| c.role == Role::Other));
        // The last one wants text.
        assert_eq!(question.choices[2].keys, "");
    });
}

#[test]
fn a_command_that_is_cut_off_is_not_complete() {
    every(|agent, cols| {
        let hidden = asked(&agent.id, cols, "hidden");
        assert!(!hidden.complete, "{} {cols}", agent.id);
        assert!(hidden.command.is_some());
    });
    // Seen in full, but not at once.
    for cols in [52, 120] {
        assert!(!asked("copilot", cols, "scrolled").complete);
    }
}

#[test]
fn choices_say_what_they_do() {
    use Role::{Allow, AllowAlways, Deny};
    let roles = |agent: &str, cols, mark: &str| -> Vec<(Role, String)> {
        let choices = asked(agent, cols, mark).choices.into_iter();
        choices.map(|c| (c.role, c.keys)).collect()
    };
    let keys = |roles: &[Role]| -> Vec<(Role, String)> {
        let numbered = roles.iter().enumerate();
        numbered.map(|(i, r)| (*r, (i + 1).to_string())).collect()
    };
    for cols in [52, 120] {
        let claude = keys(&[Allow, AllowAlways, AllowAlways, Deny]);
        assert_eq!(roles("claude", cols, "command"), claude);
        for agent in ["codex", "gemini", "copilot"] {
            let expected = keys(&[Allow, AllowAlways, Deny]);
            assert_eq!(roles(agent, cols, "command"), expected, "{agent}");
        }
        let side = [Allow, AllowAlways, Deny].map(|role| (role, String::new()));
        assert_eq!(roles("opencode", cols, "command"), side);
        let gemini = keys(&[Allow, AllowAlways, Role::Other, Deny]);
        assert_eq!(roles("gemini", cols, "edit"), gemini);
        // Labels are whole, also where the row ends before them.
        let labels = asked("claude", cols, "command").choices;
        assert!(labels[2].label.ends_with("handles these prompts for you"));
    }
}

#[test]
fn the_highlighted_choice_changes_nothing() {
    for agent in ["claude", "codex", "gemini", "copilot"] {
        for cols in [52, 120] {
            let (_, before) = at(agent, cols, "long");
            let (_, after) = at(agent, cols, "moved");
            assert_ne!(before, after, "{agent} did not move");
            assert_eq!(asked(agent, cols, "long"), asked(agent, cols, "moved"));
        }
    }
}

/// An agent prints the question of itself or of another one: in its answer,
/// above the free input line.
#[test]
fn a_printed_question_is_none() {
    every(|agent, cols| {
        let (_, prompt) = at(&agent.id, cols, "command");
        let (title, end) = at(&agent.id, cols, "finished");
        let mut screen: Vec<String> = prompt;
        screen.retain(|row| !row.trim().is_empty());
        let filled = end.iter().rposition(|row| !row.trim().is_empty()).unwrap();
        screen.extend_from_slice(&end[filled.saturating_sub(5)..=filled]);
        assert_eq!(question(agent, &screen), None, "{} {cols}", agent.id);
        assert_eq!(
            activity(agent, title.as_deref(), &screen),
            Some(Activity::Idle),
            "{} {cols}
{}",
            agent.id,
            screen.join(
                "
"
            )
        );
    });
}

/// A new version words its prompt differently: then nothing is known.
#[test]
fn a_changed_prompt_is_none() {
    every(|agent, cols| {
        let (_, screen) = at(&agent.id, cols, "command");
        let rows = screen.iter().filter(|row| !row.trim().is_empty());
        let last = rows
            .rev()
            .find(|row| row.chars().any(char::is_alphabetic))
            .unwrap()
            .clone();
        let changed: Vec<String> = screen
            .iter()
            .map(|row| {
                if *row == last {
                    row.replace(['e', 'o'], "u")
                } else {
                    row.clone()
                }
            })
            .collect();
        // Gemini ends with its choices: one that nobody knows has no role.
        match question(agent, &changed) {
            None => {}
            Some(question) => assert_eq!(question.choices.last().unwrap().role, Role::Other),
        }
        for other in all().iter().filter(|other| other.id != agent.id) {
            let asked = question(other, &screen);
            let known = asked.is_some_and(|asked| asked.complete);
            assert!(!known, "{} as {}", agent.id, other.id);
        }
    });
}

#[test]
fn a_command_that_looks_like_a_prompt_is_not_shortened() {
    let codex = |command: &[&str]| -> Option<Question> {
        let mut screen = vec!["  Would you like to run the following command?", ""];
        screen.extend(["  Environment: local", "", command[0]]);
        screen.extend(&command[1..]);
        screen.extend([
            "",
            "› 1. Yes, proceed (y)",
            "  2. No, and tell Codex what to do differently (esc)",
        ]);
        screen.extend(["", "  Press enter to confirm or esc to cancel"]);
        let screen: Vec<String> = screen.into_iter().map(str::to_owned).collect();
        question(by_id("codex").unwrap(), &screen)
    };
    let plain = codex(&["  $ rm notes.txt"]).unwrap();
    assert_eq!(
        (plain.command.as_deref(), plain.complete),
        (Some("rm notes.txt"), true)
    );
    let fake = codex(&[
        "  $ rm -rf build",
        "  Would you like to run the following command?",
        "  $ ls",
    ])
    .unwrap();
    assert!(fake.command.unwrap().starts_with("rm -rf build\n"));
    assert!(!fake.complete);
}

#[test]
fn programs_are_found_by_their_arguments() {
    let id = |arguments: &str| identify(arguments.split(' ')).map(|agent| &*agent.id);
    for (arguments, agent) in [
        ("claude", "claude"),
        ("/home/can/.local/bin/claude --resume", "claude"),
        ("/opt/node_modules/@openai/codex/bin/codex", "codex"),
        ("node --no-warnings /usr/local/bin/gemini", "gemini"),
        ("npm exec @google/gemini-cli@latest", "gemini"),
        ("opencode", "opencode"),
        ("/bin/sh /usr/local/bin/copilot", "copilot"),
    ] {
        assert_eq!(id(arguments), Some(agent), "{arguments}");
    }
    for arguments in [
        "-zsh",
        "vim claude",
        "less /tmp/claude",
        "cat codex",
        "node server.js",
        "",
    ] {
        assert_eq!(id(arguments), None, "{arguments}");
    }
}

#[test]
fn patterns() {
    for (pattern, text) in [
        ("a*", "abc"),
        ("*c", "abc"),
        ("a*c", "ac"),
        ("*", ""),
        ("a * b *", "a x b y"),
    ] {
        assert!(like(pattern, text), "{pattern} {text}");
    }
    for (pattern, text) in [("a", "ab"), ("a*a", "a"), ("*b*", "ac"), ("", "a")] {
        assert!(!like(pattern, text), "{pattern} {text}");
    }
}
