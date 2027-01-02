//! What a coding agent does, read from what it shows: whether it works, asks
//! something, or has finished. `agents.json` says how each agent looks in the
//! version that was tested. A screen that does not match is nobody's: then the
//! session is a plain terminal, never a guess.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::LazyLock;
use wrapper_protocol::MAX_CHOICES;
use wrapper_state::WaitKind;

/// Filled rows at the end of the screen in which an agent shows its state.
const STATUS_ROWS: usize = 8;

static AGENTS: LazyLock<Vec<Agent>> =
    LazyLock::new(|| serde_json::from_str(include_str!("agents.json")).expect("agents.json"));

/// How one agent looks. `*` in a pattern stands for any text.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agent {
    pub id: String,
    pub name: String,
    /// The version of the recordings.
    pub version: String,
    programs: Vec<String>,
    /// In front of the highlighted choice. Without one the highlight is only
    /// a color.
    marker: Option<char>,
    working: Working,
    /// The free input line, row by row.
    idle: Vec<String>,
    /// A row that stands for text that is not on the screen.
    hidden: Vec<String>,
    prompts: Vec<Prompt>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Working {
    #[serde(default)]
    title: Vec<String>,
    rows: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Prompt {
    kind: WaitKind,
    /// The row that begins it, or `block`: the first of the rows with a border.
    start: String,
    /// A row that must be there.
    ask: Option<String>,
    /// Heading that is not part of the question.
    #[serde(default)]
    skip: Vec<String>,
    /// All text below the choices.
    foot: String,
    /// In that text when the rest of the command is above or below.
    scrolls: Option<String>,
    command: Option<CommandPlace>,
    #[serde(default)]
    choices: Layout,
    /// What picks a choice: its number, or nothing that always works.
    keys: Option<Keys>,
    /// Choices that want text next, so no key answers them.
    #[serde(default)]
    typed: Vec<String>,
    #[serde(default)]
    roles: BTreeMap<String, Role>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CommandPlace {
    /// How the prompt begins when it is about a command.
    head: String,
    r#in: Place,
    /// The whole command is also in the conversation above. This agent cuts
    /// a long one without a sign.
    #[serde(default)]
    echoed: bool,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Place {
    /// Between two dashed rules.
    Rules,
    /// From `$ ` to the choices.
    Dollar,
    /// In a box inside the prompt.
    Box,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Layout {
    #[default]
    Numbered,
    /// One below the other, without numbers.
    List,
    /// Side by side.
    Row,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Keys {
    Digit,
}

/// What a choice means for the agent's request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    Allow,
    /// Also later requests.
    AllowAlways,
    Deny,
    Other,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Allow => "allow",
            Role::AllowAlways => "allow-always",
            Role::Deny => "deny",
            Role::Other => "other",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub label: String,
    pub role: Role,
    /// What picks it, whatever is highlighted. Empty when nothing does.
    pub keys: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// [`Agent::id`]
    pub agent: String,
    pub kind: WaitKind,
    /// Everything that is asked, as shown.
    pub text: String,
    /// The command it wants to run, row by row as shown. The end of a row can
    /// be a line break of the command or only the edge of the screen.
    pub command: Option<String>,
    /// False when a part is not on the screen or was shortened.
    pub complete: bool,
    pub choices: Vec<Choice>,
}

/// What an agent does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Activity {
    Working,
    Asks(Question),
    /// The input line is free.
    Idle,
}

/// The agent that a process is, by its arguments.
pub fn identify<'a>(arguments: impl IntoIterator<Item = &'a str>) -> Option<&'static Agent> {
    const LAUNCHERS: [&str; 9] = [
        "node", "bun", "deno", "npm", "npx", "pnpm", "bash", "sh", "zsh",
    ];
    let mut arguments = arguments.into_iter();
    let first = arguments.next()?;
    let first = base(first.trim_start_matches('-'));
    if !LAUNCHERS.contains(&first) {
        return by_program(first);
    }
    // `node /usr/bin/gemini`, `npm exec @google/gemini-cli`
    arguments
        .filter(|a| !a.starts_with('-'))
        .take(2)
        .find_map(|argument| by_program(argument).or_else(|| by_program(base(argument))))
}

fn base(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn by_program(name: &str) -> Option<&'static Agent> {
    let name = match name.rfind('@') {
        Some(at) if at > 0 => &name[..at],
        _ => name,
    };
    AGENTS
        .iter()
        .find(|agent| agent.programs.iter().any(|p| p == name))
}

pub fn by_id(id: &str) -> Option<&'static Agent> {
    AGENTS.iter().find(|agent| agent.id == id)
}

/// All agents Wrapper knows.
pub fn all() -> &'static [Agent] {
    &AGENTS
}

/// What `agent` does, or `None` when its screen says nothing known.
pub fn activity(agent: &Agent, title: Option<&str>, screen: &[String]) -> Option<Activity> {
    if let Some(question) = question(agent, screen) {
        return Some(Activity::Asks(question));
    }
    let any = |patterns: &[String], text: &str| patterns.iter().any(|p| like(p, text));
    let rows: Vec<&str> = screen
        .iter()
        .rev()
        .map(|row| row.trim())
        .filter(|row| !row.is_empty())
        .take(STATUS_ROWS)
        .collect();
    if title.is_some_and(|title| any(&agent.working.title, title.trim_start()))
        || rows.iter().any(|row| any(&agent.working.rows, row))
    {
        return Some(Activity::Working);
    }
    let rows: Vec<&str> = rows.into_iter().rev().collect();
    let free = agent.idle.iter().any(|pattern| {
        let pattern: Vec<&str> = pattern.split('\n').collect();
        let mut places = rows.windows(pattern.len());
        places.any(|rows| rows.iter().zip(&pattern).all(|(row, p)| like(p, row)))
    });
    free.then_some(Activity::Idle)
}

/// What `agent` asks right now. The prompt has to be the last thing on the
/// screen, so text that an agent or a file prints is no question.
pub fn question(agent: &Agent, screen: &[String]) -> Option<Question> {
    let rows: Vec<Row> = screen.iter().map(|row| Row::new(row)).collect();
    agent
        .prompts
        .iter()
        .find_map(|prompt| ask(agent, prompt, &rows))
}

fn ask(agent: &Agent, prompt: &Prompt, rows: &[Row]) -> Option<Question> {
    let list = match prompt.choices {
        Layout::Numbered => numbered(agent, prompt, rows)?,
        Layout::List => unnumbered(agent, rows)?,
        Layout::Row => side_by_side(prompt, rows)?,
    };
    if list.labels.len() < 2 || list.labels.len() > MAX_CHOICES {
        return None;
    }
    let hidden = |row: &Row| agent.hidden.iter().any(|p| like(p, row.text.trim()));
    let mut complete = true;
    let mut foot = vec![list.rest.as_str()];
    for row in rows[list.end..].iter().filter(|row| !row.rule) {
        if hidden(row) {
            complete = false;
        } else {
            foot.push(row.text.trim());
        }
    }
    foot.retain(|text| !text.is_empty());
    let foot = foot.join(" ");
    if !like(&prompt.foot, &foot) {
        return None;
    }
    complete &= !prompt.scrolls.as_ref().is_some_and(|p| like(p, &foot));

    let above = &rows[..list.start];
    let begins = |row: &Row| like(&prompt.start, row.raw.trim_start());
    let start = if prompt.start == "block" {
        above.iter().rposition(|row| row.depth == 0).map(|i| i + 1)
    } else if prompt.start.starts_with(is_line) {
        above.iter().rposition(begins)
    } else {
        // Were it there twice, one of them could be in the text it asks about.
        complete &= above.iter().filter(|row| begins(row)).count() == 1;
        above.iter().position(begins)
    };
    complete &= start.is_some();
    let start = start.unwrap_or(0);
    let body = &above[start..];
    complete &= !body.iter().any(hidden);
    if let Some(pattern) = &prompt.ask {
        body.iter().rfind(|row| like(pattern, row.text.trim()))?;
    }

    let filled = || body.iter().filter(|row| !row.rule && !row.blank());
    let text: Vec<&str> = filled()
        .filter(|row| !prompt.skip.iter().any(|p| like(p, row.text.trim())))
        .map(|row| match row.depth {
            // Beside a border, other rows begin one further to the right.
            0 => row.text.strip_prefix(' ').unwrap_or(&row.text),
            _ => &row.text,
        })
        .collect();
    let head = filled().map(|row| row.text.trim());
    let head = head.take(3).collect::<Vec<_>>().join(" ");
    let mut command = None;
    if let Some(place) = prompt.command.as_ref() {
        // Without its beginning nobody knows what it is about.
        if like(&place.head, &head) || !complete {
            command = self::command(place.r#in, body, hidden);
            let named = place.head != "*" && like(&place.head, &head);
            complete &= command.is_some() || !named;
        }
        if let (true, Some(command)) = (place.echoed, &command) {
            let before = squeeze(
                rows[..start]
                    .iter()
                    .filter(|row| !like("▣*", row.text.trim())),
            );
            complete &= before.ends_with(&squeeze_text(&format!("$ {command}")));
        }
        complete &= command
            .as_ref()
            .is_none_or(|c| !c.lines().any(|line| line.ends_with('…')));
    }

    let choices = list.labels.into_iter().enumerate().map(|(i, label)| {
        let typed = prompt.typed.iter().any(|p| like(p, &label));
        // A list with boxes to tick takes more than one key.
        let ticked = ["[ ]", "[x]", "[✓]", "[✔]", "☐", "☑", "☒"];
        let direct = !typed && i < 9 && !ticked.iter().any(|t| label.starts_with(t));
        Choice {
            role: role(prompt, &label),
            keys: match prompt.keys {
                Some(Keys::Digit) if direct => (i + 1).to_string(),
                _ => String::new(),
            },
            label,
        }
    });
    Some(Question {
        agent: agent.id.clone(),
        kind: prompt.kind,
        text: outdent(&text),
        command,
        complete,
        choices: choices.collect(),
    })
}

/// The longest pattern wins, so `Yes` is not `Yes, and *`.
fn role(prompt: &Prompt, label: &str) -> Role {
    let fits = prompt.roles.iter().filter(|(p, _)| like(p, label));
    fits.max_by_key(|(p, _)| p.len())
        .map_or(Role::Other, |(_, role)| *role)
}

fn command(place: Place, body: &[Row], hidden: impl Fn(&Row) -> bool) -> Option<String> {
    let rows = match place {
        Place::Rules => {
            let dashed = |row: &Row| row.rule && row.raw.contains('╌');
            let end = body.iter().rposition(dashed)?;
            let start = body[..end].iter().position(dashed).map_or(0, |i| i + 1);
            &body[start..end]
        }
        Place::Dollar => {
            let first = |row: &Row| row.text.trim_start().starts_with("$ ");
            let start = body.iter().position(first)?;
            &body[start..]
        }
        Place::Box => body,
    };
    let boxed = matches!(place, Place::Box);
    let rows = rows.iter().filter(|row| !hidden(row));
    let rows = rows.filter(|row| !boxed || row.depth > 1 && !row.rule);
    let rows: Vec<&str> = rows.map(|row| &*row.text).collect();
    let text = outdent(&rows);
    let text = match place {
        Place::Dollar => text.trim().trim_start_matches("$ ").to_owned(),
        _ => text,
    };
    (!text.trim().is_empty()).then_some(text)
}

/// Joins rows without the indent they share and without empty ends.
fn outdent(rows: &[&str]) -> String {
    let indent = |row: &&&str| row.len() - row.trim_start_matches(' ').len();
    let filled = rows.iter().filter(|row| !row.trim().is_empty());
    let shared = filled.map(|row| indent(&row)).min().unwrap_or(0);
    let rows = rows
        .iter()
        .map(|row| row.get(shared..).unwrap_or("").trim_end());
    rows.collect::<Vec<_>>()
        .join("\n")
        .trim_matches('\n')
        .to_owned()
}

fn squeeze<'a>(rows: impl Iterator<Item = &'a Row<'a>>) -> String {
    rows.map(|row| squeeze_text(&row.text)).collect()
}

fn squeeze_text(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// The choices, and what is around them.
struct List {
    start: usize,
    end: usize,
    labels: Vec<String>,
    /// Text in the same row, behind the last one.
    rest: String,
}

/// The number that begins a row, its column, and the text behind it.
fn number<'a>(agent: &Agent, row: &'a Row) -> Option<(usize, usize, &'a str, bool)> {
    let text = row.text.trim_start();
    let marked = agent.marker.is_some_and(|marker| text.starts_with(marker));
    let text = if marked {
        text.trim_start_matches(|c| Some(c) == agent.marker)
            .trim_start()
    } else {
        text
    };
    let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let number = text[..digits].parse().ok()?;
    let label = text[digits..].strip_prefix(". ")?;
    let column = row.text.chars().count() - text.chars().count();
    Some((number, column, label.trim(), marked))
}

fn numbered(agent: &Agent, prompt: &Prompt, rows: &[Row]) -> Option<List> {
    let found: Vec<_> = rows.iter().map(|row| number(agent, row)).collect();
    // From the last "1." up: a description can begin with a number as well,
    // but never as far left as the choice that it describes.
    let last = found.iter().rposition(|f| matches!(f, Some((1, ..))))?;
    let top = rows[..last]
        .iter()
        .rposition(Row::blank)
        .map_or(0, |i| i + 1);
    let ones = (top..=last).filter(|i| matches!(found[*i], Some((1, ..))));
    let start = ones
        .rev()
        .min_by_key(|i| found[*i].map_or(usize::MAX, |f| f.1))?;
    let (_, column, ..) = found[start]?;

    let mut labels: Vec<String> = Vec::new();
    let mut marked = false;
    let mut end = start;
    let width = rows[start..].iter().map(Row::columns).max().unwrap_or(0);
    let described = prompt.kind == WaitKind::Question;
    // Without room there is no empty row between the choices and the foot.
    let foot = |i: usize| {
        let rest = rows[i..].iter().filter(|row| !row.rule && !row.blank());
        let rest: Vec<&str> = rest.map(|row| row.text.trim()).collect();
        !prompt.foot.starts_with('*') && like(&prompt.foot, &rest.join(" "))
    };
    let mut full = false;
    for (i, row) in rows.iter().enumerate().skip(start) {
        match found[i] {
            Some((n, at, label, mark)) if at == column && n == labels.len() + 1 => {
                marked |= mark;
                // A description in a second column.
                let label = label.split("   ").next().unwrap_or(label);
                let (label, aside) = match label.split_once("  ") {
                    Some((label, _)) => (label, true),
                    None => (label, false),
                };
                labels.push(label.trim().to_owned());
                full = !aside && !found[i]?.2.contains("   ");
            }
            _ if row.blank() || row.rule || row.indent() < column || foot(i) => break,
            _ => {
                // The rest of a label that did not fit, or a description.
                let next = row.text.trim();
                let word = next.split(' ').next().unwrap_or(next).chars().count();
                full &= !described || rows[i - 1].columns() + 1 + word > width;
                if full {
                    let label = labels.last_mut()?;
                    label.push(' ');
                    label.push_str(next);
                }
            }
        }
        end = i + 1;
    }
    if agent.marker.is_some() && !marked || labels.iter().any(|label| label.contains(is_line)) {
        return None;
    }
    Some(List {
        start,
        end,
        labels,
        rest: String::new(),
    })
}

fn unnumbered(agent: &Agent, rows: &[Row]) -> Option<List> {
    let marker = agent.marker?;
    let marked = |row: &Row| row.text.trim_start().starts_with(marker);
    let at = rows.iter().rposition(marked)?;
    let column = rows[at].text.find(marker)? + 2;
    let ends = |row: &Row| row.blank() || row.rule || row.indent() < column && !marked(row);
    let start = rows[..at].iter().rposition(ends).map_or(0, |i| i + 1);
    let end = rows[at..]
        .iter()
        .position(ends)
        .map_or(rows.len(), |i| at + i);
    let labels = rows[start..end].iter().map(|row| {
        let text = row.text.trim_start();
        text.strip_prefix(marker).unwrap_or(text).trim().to_owned()
    });
    Some(List {
        start,
        end,
        labels: labels.collect(),
        rest: String::new(),
    })
}

fn side_by_side(prompt: &Prompt, rows: &[Row]) -> Option<List> {
    let known = |label: &str| prompt.roles.contains_key(label);
    let split = |row: &Row| -> Vec<String> {
        let parts = row.text.split("   ").map(str::trim);
        parts.filter(|p| !p.is_empty()).map(str::to_owned).collect()
    };
    let at = rows
        .iter()
        .rposition(|row| split(row).first().is_some_and(|label| known(label)))?;
    let mut labels = split(&rows[at]);
    let count = labels.iter().take_while(|label| known(label)).count();
    let rest = labels.split_off(count).join(" ");
    // One that is not known could mean anything.
    (labels.len() == prompt.roles.len()).then_some(List {
        start: at,
        end: at + 1,
        labels,
        rest,
    })
}

/// One row without the borders around it.
struct Row<'a> {
    raw: &'a str,
    text: String,
    /// Borders on its left.
    depth: usize,
    /// Only lines are drawn here.
    rule: bool,
}

impl<'a> Row<'a> {
    fn new(raw: &'a str) -> Row<'a> {
        let border = ['│', '┃'];
        let mut text = raw;
        let mut depth = 0;
        while depth < 2 {
            let Some(inner) = text.trim_start().strip_prefix(border) else {
                break;
            };
            depth += 1;
            text = inner.strip_prefix(' ').unwrap_or(inner);
            if let Some(inner) = text.trim_end().strip_suffix(border) {
                text = inner;
            }
        }
        let text = text.trim_end().to_owned();
        Row {
            raw,
            rule: !text.trim().is_empty() && text.chars().all(|c| c == ' ' || is_line(c)),
            text,
            depth,
        }
    }

    fn blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    fn columns(&self) -> usize {
        self.text.chars().count()
    }

    fn indent(&self) -> usize {
        self.text.chars().take_while(|c| *c == ' ').count()
    }
}

/// Lines and blocks that frame a prompt.
fn is_line(c: char) -> bool {
    matches!(c, '\u{2500}'..='\u{259F}')
}

/// Whether `text` is `pattern`, where `*` stands for any text.
fn like(pattern: &str, text: &str) -> bool {
    let Some((first, rest)) = pattern.split_once('*') else {
        return pattern == text;
    };
    let Some(mut text) = text.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<&str> = rest.split('*').collect();
    let last = parts.pop().unwrap_or_default();
    for part in parts {
        let Some(at) = text.find(part) else {
            return false;
        };
        text = &text[at + part.len()..];
    }
    text.ends_with(last)
}

#[cfg(test)]
mod tests;
