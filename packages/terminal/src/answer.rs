//! Answers from a device (GATEWAY.md section 4.6). The rule is here, without
//! a terminal; the host calls it in the same step in which it types.

use crate::agent::Question;
use std::time::Duration;

/// Nobody else may have typed this recently: the program may not have
/// reacted yet, and the keys would land in whatever it shows next.
pub(crate) const QUIET: Duration = Duration::from_millis(if cfg!(test) { 120 } else { 500 });

/// What the host says to an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Typed,
    /// Not the question on the screen, or no longer.
    Stale,
    /// The program is in the middle of drawing. Ask again shortly.
    Drawing,
}

/// The keys to type, if the answer is for the question that is on the screen
/// right now. `known` is the question the id was made for.
pub(crate) fn keys<'a>(
    known: Option<&'a (String, Question)>,
    screen: Option<&Question>,
    id: &str,
    choice: usize,
) -> Option<&'a str> {
    let (known_id, question) = known?;
    let same = known_id == id && screen == Some(question);
    let choice = question.choices.get(choice)?;
    (same && question.complete && !choice.keys.is_empty()).then_some(&*choice.keys)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{Choice, Role};

    fn ask(command: &str) -> Question {
        let choice = |label: &str, role, keys: &str| Choice {
            label: label.into(),
            role,
            keys: keys.into(),
        };
        Question {
            agent: "claude".into(),
            kind: wrapper_state::WaitKind::Permission,
            text: format!("{command}\nDo you want to proceed?"),
            command: Some(command.into()),
            complete: true,
            choices: vec![
                choice("Yes", Role::Allow, "1"),
                choice("No", Role::Deny, "2"),
                choice("Something else", Role::Other, ""),
            ],
        }
    }

    #[test]
    fn only_the_question_on_the_screen_takes_an_answer() {
        let known = ("q1".to_owned(), ask("ls"));
        let now = ask("ls");
        assert_eq!(keys(Some(&known), Some(&now), "q1", 0), Some("1"));
        assert_eq!(keys(Some(&known), Some(&now), "q1", 1), Some("2"));
        assert_eq!(
            keys(Some(&known), Some(&now), "q1", 2),
            None,
            "no key picks it"
        );
        assert_eq!(keys(Some(&known), Some(&now), "q1", 3), None);
        assert_eq!(keys(Some(&known), Some(&now), "q0", 0), None);
        assert_eq!(keys(None, Some(&now), "q1", 0), None);
        assert_eq!(keys(Some(&known), None, "q1", 0), None);
        assert_eq!(keys(Some(&known), Some(&ask("ls -a")), "q1", 0), None);
        let mut swapped = ask("ls");
        swapped.choices.swap(0, 1);
        assert_eq!(keys(Some(&known), Some(&swapped), "q1", 0), None);
    }

    #[test]
    fn a_question_that_is_cut_off_takes_none() {
        let mut known = ("q1".to_owned(), ask("rm -r build && …"));
        known.1.complete = false;
        let now = known.1.clone();
        assert_eq!(keys(Some(&known), Some(&now), "q1", 0), None);
    }
}
