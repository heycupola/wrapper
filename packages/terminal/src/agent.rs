//! STAND-IN until the agent detection of step 1 is merged. Same types, one
//! made-up format: `Allow: <command>` above numbered choices.

/// What a program on the screen asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Question {
    pub text: String,
    pub command: Option<String>,
    /// False when any of it is cut off or off the screen.
    pub complete: bool,
    pub choices: Vec<Choice>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Allow,
    Deny,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Choice {
    pub label: String,
    pub role: Answer,
    /// What to type for it. Never leaves the computer.
    pub keys: String,
}

pub(crate) fn question(screen: &[String]) -> Option<Question> {
    let at = screen.iter().rposition(|l| l.starts_with("Allow: "))?;
    let command = screen[at]["Allow: ".len()..].to_owned();
    let choices: Vec<Choice> = screen[at + 1..]
        .iter()
        .map_while(|l| {
            let (key, label) = l.trim_start_matches(['>', ' ']).split_once(". ")?;
            let role = if label.starts_with("Yes") {
                Answer::Allow
            } else {
                Answer::Deny
            };
            Some(Choice {
                label: label.to_owned(),
                role,
                keys: key.to_owned(),
            })
        })
        .collect();
    (choices.len() > 1).then(|| Question {
        text: screen[at].clone(),
        complete: !command.ends_with('…'),
        command: Some(command),
        choices,
    })
}
