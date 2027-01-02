//! Which commands need a second look before they are allowed (GATEWAY.md
//! section 4.7). Plain rules over the words of a command: nothing is executed,
//! looked up or sent anywhere. They would rather warn once too often, and they
//! can still miss something, so the whole command is always shown as well.
//!
//! The iPhone app has the same rules. `fixtures/risk-v1.json` holds the tables
//! below and the cases that keep the two alike.

/// Why a command needs the app instead of a notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Risk {
    /// Deletes files, data or work that was not committed.
    Delete,
    /// Replaces history that others may already have.
    ForcePush,
    /// Changes what runs in production or is published.
    Production,
    /// Sends data to another computer.
    Send,
    /// What it does can't be read from its text.
    Unclear,
}

impl Risk {
    pub const ALL: [Risk; 5] = [
        Risk::Delete,
        Risk::ForcePush,
        Risk::Production,
        Risk::Send,
        Risk::Unclear,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Risk::Delete => "delete",
            Risk::ForcePush => "force-push",
            Risk::Production => "production",
            Risk::Send => "send",
            Risk::Unclear => "unclear",
        }
    }
}

/// The word lists, under their names in `fixtures/risk-v1.json`.
pub const RISK_WORDS: [(&str, &[&str]); 11] = [
    ("inert", INERT),
    ("shells", SHELLS),
    ("remote", REMOTE),
    ("interpreters", INTERPRETERS),
    ("delete", DELETE),
    ("deleteFlags", DELETE_FLAGS),
    ("sqlObjects", SQL_OBJECTS),
    ("production", PRODUCTION),
    ("productionParts", PRODUCTION_PARTS),
    ("productionTools", PRODUCTION_TOOLS),
    ("send", SEND),
];

/// Only print or look. Their arguments are text.
const INERT: &[&str] = &[
    "cat", "echo", "egrep", "fgrep", "file", "grep", "head", "less", "ls", "man", "more", "printf",
    "pwd", "rg", "stat", "tail", "tree", "type", "wc", "which",
];
/// Run their input, a file, or the word after `-c`.
const SHELLS: &[&str] = &["bash", "dash", "fish", "ksh", "sh", "su", "zsh"];
/// Run an argument that holds a whole command.
const REMOTE: &[&str] = &[
    "concurrently",
    "env",
    "hyperfine",
    "mosh",
    "parallel",
    "screen",
    "script",
    "ssh",
    "tmux",
    "watch",
];
const INTERPRETERS: &[&str] = &[
    "bun",
    "deno",
    "node",
    "osascript",
    "perl",
    "php",
    "python",
    "python2",
    "python3",
    "ruby",
    "tclsh",
];
const DELETE: &[&str] = &[
    "dd",
    "delete",
    "destroy",
    "diskutil",
    "drop",
    "dropdb",
    "fdisk",
    "filter-branch",
    "filter-repo",
    "flushall",
    "flushdb",
    "mkfs",
    "parted",
    "prune",
    "purge",
    "remove",
    "rimraf",
    "rm",
    "rmdir",
    "shred",
    "srm",
    "trash",
    "truncate",
    "unlink",
    "wipefs",
];
const DELETE_FLAGS: &[&str] = &[
    "--delete",
    "--delete-after",
    "--delete-before",
    "--delete-during",
    "--delete-excluded",
    "--prune",
    "--purge",
    "--remove-source-files",
    "-delete",
];
/// What SQL can `DROP`.
const SQL_OBJECTS: &[&str] = &[
    "column",
    "constraint",
    "database",
    "function",
    "index",
    "materialized",
    "policy",
    "role",
    "schema",
    "sequence",
    "table",
    "trigger",
    "type",
    "user",
    "view",
];
const PRODUCTION: &[&str] = &[
    "--live",
    "--prod",
    "--production",
    "promote",
    "publish",
    "release",
    "rollback",
];
/// Count inside a word too, as in `deploy.sh` or `api-prod`.
const PRODUCTION_PARTS: &[&str] = &["deploy", "prd", "prod", "production"];
/// A program and the words that make it change something that runs.
const PRODUCTION_TOOLS: &[&str] = &[
    "ansible-playbook",
    "fastlane",
    "gh pr merge",
    "gh workflow run",
    "helm install",
    "helm uninstall",
    "helm upgrade",
    "heroku config:set",
    "heroku ps:scale",
    "heroku restart",
    "heroku run",
    "kubectl annotate",
    "kubectl apply",
    "kubectl cordon",
    "kubectl create",
    "kubectl delete",
    "kubectl drain",
    "kubectl edit",
    "kubectl label",
    "kubectl patch",
    "kubectl replace",
    "kubectl rollout",
    "kubectl run",
    "kubectl scale",
    "kubectl set",
    "pulumi destroy",
    "pulumi up",
    "terraform apply",
    "terraform destroy",
    "terraform import",
    "tofu apply",
    "tofu destroy",
    "tofu import",
];
/// A program, or a program and the words that make it send something.
const SEND: &[&str] = &[
    "aws s3 cp",
    "aws s3 mv",
    "aws s3 sync",
    "aws s3api put-object",
    "az storage",
    "cloudflared",
    "docker push",
    "ftp",
    "gem push",
    "gh gist create",
    "gh gist edit",
    "gh issue comment",
    "gh issue create",
    "gh issue edit",
    "gh pr comment",
    "gh pr create",
    "gh pr edit",
    "gh pr review",
    "gh secret set",
    "git send-email",
    "gsutil cp",
    "gsutil mv",
    "gsutil rsync",
    "http",
    "https",
    "mail",
    "mailx",
    "msmtp",
    "nc",
    "ncat",
    "netcat",
    "ngrok",
    "podman push",
    "rclone",
    "scp",
    "sendmail",
    "sftp",
    "socat",
    "telnet",
    "twine",
    "xh",
];

const MAX_COMMAND: usize = 8 * 1024;
const MAX_DEPTH: usize = 6;
/// Row ends of a long command that are read as a broken word, one at a time.
const MAX_BROKEN: usize = 100;
/// Stand-ins inside a word. Control characters in the command itself are
/// refused before parsing, so neither can be written by hand.
const SUBSTITUTED: char = '\u{1}';
const VARIABLE: char = '\u{2}';

/// Empty when no rule matches. Sorted, without duplicates.
pub fn risks(command: &str) -> Vec<Risk> {
    let mut found = Found::default();
    if command.len() > MAX_COMMAND || command.chars().any(hidden) {
        found.add(Risk::Unclear);
    }
    for reading in readings(command) {
        judge(&reading, 0, &mut found);
        sql(&reading, &mut found);
    }
    found.0.sort_unstable();
    found.0
}

/// A command comes from a screen, so the end of a row can be a line break, the
/// space at which it was wrapped, or nothing in the middle of a word. A risk in
/// any of these readings counts. A few rows are read in every way, more only
/// with one broken word.
fn readings(command: &str) -> Vec<String> {
    const ENDS: [&str; 3] = ["\n", " ", ""];
    let rows: Vec<&str> = command.split('\n').collect();
    let ends = rows.len() - 1;
    let join = |end: &dyn Fn(usize) -> &'static str| {
        let mut text = String::with_capacity(command.len());
        for (i, row) in rows.iter().enumerate() {
            text.push_str(row);
            if i < ends {
                text.push_str(end(i));
            }
        }
        text
    };
    if ends <= 4 {
        let ways = 3usize.pow(ends as u32);
        return (0..ways)
            .map(|way| join(&|i| ENDS[way / 3usize.pow(i as u32) % 3]))
            .collect();
    }
    let mut all: Vec<String> = ENDS.iter().map(|end| join(&|_| end)).collect();
    if ends <= MAX_BROKEN {
        all.extend((0..ends).map(|broken| join(&|i| if i == broken { "" } else { " " })));
    }
    all
}

#[derive(Default)]
struct Found(Vec<Risk>);

impl Found {
    fn add(&mut self, risk: Risk) {
        if !self.0.contains(&risk) {
            self.0.push(risk);
        }
    }
}

/// Characters that make a command look different from what it is.
fn hidden(c: char) -> bool {
    (c.is_control() && !matches!(c, '\n' | '\t'))
        || matches!(c,
            '\u{ad}' | '\u{300}'..='\u{36f}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

#[derive(Default)]
struct Command {
    words: Vec<String>,
    /// Reads what the command before it prints.
    piped: bool,
    /// Reads text that stands in the command itself: `<<` or `<<<`.
    here: bool,
    /// Files and devices behind `<` and `>`.
    targets: Vec<String>,
}

/// Splits a command line into its simple commands, those inside `$(…)`,
/// backquotes and parentheses included.
struct Parser {
    chars: Vec<char>,
    at: usize,
    commands: Vec<Command>,
    /// A quote or parenthesis was never closed, or nesting is too deep.
    broken: bool,
}

impl Parser {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    fn nested(&mut self, skip: usize, until: char, piped: bool, depth: usize) {
        self.at += skip;
        if depth >= MAX_DEPTH {
            self.broken = true;
            self.at = self.chars.len();
            return;
        }
        self.list(Some(until), piped, depth + 1);
    }

    /// Reads commands up to `until`, which it consumes.
    fn list(&mut self, until: Option<char>, piped: bool, depth: usize) {
        let mut now = Command {
            piped,
            ..Command::default()
        };
        let mut word: Option<String> = None;
        let mut target = false;
        let mut quoted = false;
        loop {
            let Some(c) = self.peek(0) else {
                self.broken |= quoted || until.is_some();
                break;
            };
            if !quoted && until == Some(c) {
                self.at += 1;
                break;
            }
            match c {
                '\\' => {
                    if let Some(next) = self.peek(1).filter(|&n| n != '\n') {
                        let text = word.get_or_insert_default();
                        if quoted && !matches!(next, '"' | '\\' | '$' | '`') {
                            text.push('\\');
                        }
                        text.push(next);
                    }
                    self.at += 2;
                }
                '"' => {
                    quoted = !quoted;
                    word.get_or_insert_default();
                    self.at += 1;
                }
                '`' => {
                    word.get_or_insert_default().push(SUBSTITUTED);
                    self.nested(1, '`', false, depth);
                }
                '$' if self.peek(1) == Some('(') => {
                    word.get_or_insert_default().push(SUBSTITUTED);
                    self.nested(2, ')', false, depth);
                }
                '$' if !quoted && self.peek(1) == Some('\'') => {
                    // Escapes such as `$'\x72\x6d'` can spell anything.
                    word.get_or_insert_default().push(SUBSTITUTED);
                    self.at += 1;
                }
                '$' => {
                    word.get_or_insert_default().push(VARIABLE);
                    self.at += 1;
                }
                _ if quoted => {
                    word.get_or_insert_default().push(c);
                    self.at += 1;
                }
                '\'' => {
                    let text = word.get_or_insert_default();
                    self.at += 1;
                    while let Some(&c) = self.chars.get(self.at).filter(|&&c| c != '\'') {
                        text.push(c);
                        self.at += 1;
                    }
                    self.broken |= self.at >= self.chars.len();
                    self.at += 1;
                }
                '<' | '>' if self.peek(1) == Some('(') => {
                    word.get_or_insert_default().push(SUBSTITUTED);
                    self.nested(2, ')', false, depth);
                }
                '<' | '>' => {
                    // `2>` and `2>&1`: the number belongs to the redirection.
                    if word
                        .as_deref()
                        .is_some_and(|w| w.chars().all(|c| c.is_ascii_digit()))
                    {
                        word = None;
                    }
                    now.end_word(&mut word, &mut target);
                    now.here |= c == '<' && self.peek(1) == Some('<');
                    while matches!(self.peek(0), Some('<' | '>' | '&' | '|')) {
                        self.at += 1;
                    }
                    target = true;
                }
                '&' if self.peek(1) == Some('>') => {
                    now.end_word(&mut word, &mut target);
                    self.at += 1;
                }
                ' ' | '\t' => {
                    now.end_word(&mut word, &mut target);
                    self.at += 1;
                }
                '|' | '&' | ';' | '\n' | '(' | ')' => {
                    now.end_word(&mut word, &mut target);
                    let pipe = c == '|' && self.peek(1) != Some('|');
                    let before = std::mem::take(&mut now);
                    let piped = before.piped && before.words.is_empty();
                    self.commands.push(before);
                    if c == '(' {
                        self.nested(1, ')', piped, depth);
                        continue;
                    }
                    self.at += if pipe {
                        1
                    } else {
                        1 + usize::from(self.peek(1) == Some(c))
                    };
                    if pipe && self.peek(0) == Some('&') {
                        self.at += 1;
                    }
                    now.piped = pipe;
                }
                _ => {
                    word.get_or_insert_default().push(c);
                    self.at += 1;
                }
            }
        }
        now.end_word(&mut word, &mut target);
        self.commands.push(now);
    }
}

impl Command {
    fn end_word(&mut self, word: &mut Option<String>, target: &mut bool) {
        if let Some(word) = word.take() {
            if std::mem::take(target) {
                self.targets.push(word);
            } else {
                self.words.push(word);
            }
        }
    }
}

fn judge(text: &str, depth: usize, found: &mut Found) {
    if depth > MAX_DEPTH {
        return found.add(Risk::Unclear);
    }
    let mut parser = Parser {
        chars: text.chars().take(MAX_COMMAND).collect(),
        at: 0,
        commands: Vec::new(),
        broken: false,
    };
    parser.list(None, false, 0);
    if parser.broken {
        found.add(Risk::Unclear);
    }
    for command in &parser.commands {
        simple(command, depth, found);
    }
}

/// `/bin/RM` is `rm`. The end of an address is not a program.
fn name(word: &str) -> String {
    let base = match word.contains("://") {
        true => word,
        false => word.rsplit('/').next().unwrap_or(word),
    };
    base.to_lowercase()
}

fn has(list: &[&str], word: &str) -> bool {
    list.contains(&word)
}

fn assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(key, _)| {
        !key.is_empty()
            && !key.starts_with(|c: char| c.is_ascii_digit())
            && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// A cluster of short options, such as `-rf`.
fn short(word: &str, letter: char) -> bool {
    word.starts_with('-') && !word.starts_with("--") && word.contains(letter)
}

fn simple(command: &Command, depth: usize, found: &mut Found) {
    for target in &command.targets {
        if target.starts_with("/dev/tcp/") || target.starts_with("/dev/udp/") {
            found.add(Risk::Send);
        }
        if [
            "/dev/sd",
            "/dev/disk",
            "/dev/rdisk",
            "/dev/nvme",
            "/dev/hd",
            "/dev/vd",
        ]
        .iter()
        .any(|device| target.starts_with(device))
        {
            found.add(Risk::Delete);
        }
    }
    let first = command.words.iter().position(|word| !assignment(word));
    let Some(first) = first else {
        return;
    };
    let words: Vec<String> = command.words.iter().map(|word| name(word)).collect();
    if words[first].contains([SUBSTITUTED, VARIABLE]) {
        found.add(Risk::Unclear);
    }
    if has(INERT, &words[first]) {
        return;
    }
    // `sudo`, `xargs`, `find -exec`, `docker exec` and many more run a program
    // that is named later. So every word may be one.
    let mut inner = Vec::new();
    for at in first..words.len() {
        program(command, &words, at, &mut inner, found);
    }
    // Once each, however many words could run them.
    inner.sort_unstable();
    inner.dedup();
    for at in inner {
        judge(&command.words[at], depth + 1, found);
    }
    production_parts(&command.words, found);
}

/// Judges the command as if it began at word `at`. Words that are commands
/// themselves go to `inner`.
fn program(
    command: &Command,
    words: &[String],
    at: usize,
    inner: &mut Vec<usize>,
    found: &mut Found,
) {
    let raw = &command.words[at..];
    let word = words[at].as_str();
    let rest = &words[at + 1..];
    let git = words[..at].iter().any(|w| w == "git");

    for part in word.split(':') {
        if has(DELETE, part) || part.starts_with("mkfs.") {
            found.add(Risk::Delete);
        }
    }
    if raw[0]
        .to_lowercase()
        .split(':')
        .any(|part| has(PRODUCTION, part))
    {
        found.add(Risk::Production);
    }
    if has(DELETE_FLAGS, word) {
        found.add(Risk::Delete);
    }
    if word.split(':').any(|part| part == "reset") && at > 0 && !git {
        // `prisma migrate reset`, `supabase db reset`, `rake db:reset`.
        found.add(Risk::Delete);
    }
    let listed = |list: &[&str]| {
        list.iter().any(|entry| {
            let mut parts = entry.split(' ');
            parts.next() == Some(word) && parts.all(|part| rest.iter().any(|w| w == part))
        })
    };
    if listed(PRODUCTION_TOOLS) {
        found.add(Risk::Production);
    }
    if listed(SEND) {
        found.add(Risk::Send);
    }

    match word {
        "git" => git_command(&raw[1..], found),
        "curl" => curl(&raw[1..], found),
        "wget" => {
            let sends = |w: &String| {
                ["--post", "--body", "--method"]
                    .iter()
                    .any(|flag| w.starts_with(flag))
                    || w.contains([SUBSTITUTED, VARIABLE])
            };
            if raw[1..].iter().any(sends) {
                found.add(Risk::Send);
            }
        }
        // `host:path`, as opposed to a copy on this computer.
        "rsync" if raw[1..].iter().any(|w| w.contains(':')) => found.add(Risk::Send),
        "ssh" if command.piped => found.add(Risk::Send),
        "gh" if rest.iter().any(|w| w == "api") => {
            let sends = |w: &String| {
                [
                    "-f",
                    "-F",
                    "-X",
                    "--field",
                    "--raw-field",
                    "--input",
                    "--method",
                ]
                .iter()
                .any(|flag| w.starts_with(flag))
            };
            if raw[1..].iter().any(sends) {
                found.add(Risk::Send);
            }
        }
        "eval" => found.add(Risk::Unclear),
        "source" | "." if at == 0 && raw[1..].iter().any(|w| w.contains(SUBSTITUTED)) => {
            found.add(Risk::Unclear);
        }
        "awk" | "gawk" | "mawk" if raw[1..].iter().any(|w| w.contains("system(")) => {
            found.add(Risk::Unclear);
        }
        _ => {}
    }

    let options = raw[1..].iter().take_while(|w| w.starts_with('-'));
    if has(INTERPRETERS, word) || has(SHELLS, word) {
        // Runs text that this command only passes through.
        let file = raw[1..]
            .iter()
            .any(|w| !w.starts_with('-') && w != "/dev/stdin");
        let reads = !file || options.clone().any(|w| w == "-s" || w == "-");
        if (command.piped || command.here) && reads {
            found.add(Risk::Unclear);
        }
    }
    if has(INTERPRETERS, word) {
        // Code on the command line, as in `python3 -c`, `node -e` and `perl -pe`.
        let inline = |w: &String| {
            ["--eval", "--print"].iter().any(|flag| w.starts_with(flag))
                || (!w.starts_with("--") && w.ends_with(['c', 'e', 'p']))
                || (word == "perl" && w.ends_with('E'))
                || (word == "php" && w.ends_with('r'))
        };
        if options.clone().any(inline) {
            found.add(Risk::Unclear);
        }
    }
    if has(SHELLS, word) {
        if raw[1..].iter().any(|w| w.starts_with(SUBSTITUTED)) {
            found.add(Risk::Unclear);
        }
        if let Some(flag) = raw[1..].iter().position(|w| short(w, 'c'))
            && flag + 2 < raw.len()
        {
            inner.push(at + flag + 2);
        }
    }
    if has(REMOTE, word) {
        let spaced = |&i: &usize| command.words[i].contains(char::is_whitespace);
        inner.extend((at + 1..command.words.len()).filter(spaced));
    }
}

fn git_command(args: &[String], found: &mut Found) {
    let any = |list: &[&str]| args.iter().any(|w| list.contains(&w.as_str()));
    if any(&["push"]) {
        let forced = |w: &String| {
            w.starts_with("--force") || w == "--mirror" || short(w, 'f') || w.starts_with('+')
        };
        if args.iter().any(forced) {
            found.add(Risk::ForcePush);
        }
        if args.iter().any(|w| w.starts_with(':') || short(w, 'd')) {
            found.add(Risk::Delete);
        }
        // To an address that is written out instead of a known remote.
        if args.iter().any(|w| w.contains("://") || w.contains('@')) {
            found.add(Risk::Send);
        }
    }
    let loses_work = any(&["clean", "restore"])
        || (any(&["reset"]) && any(&["--hard", "--merge", "--keep"]))
        || (any(&["checkout", "switch"])
            && args.iter().any(|w| {
                w == "--" || w == "." || w == "--force" || w == "--discard-changes" || short(w, 'f')
            }))
        || (any(&["branch", "tag", "update-ref"])
            && args.iter().any(|w| short(w, 'd') || short(w, 'D')))
        || (any(&["stash"]) && any(&["clear"]))
        || (any(&["reflog"]) && any(&["expire"]));
    if loses_work {
        found.add(Risk::Delete);
    }
}

fn curl(args: &[String], found: &mut Found) {
    let mut method = false;
    for word in args {
        if std::mem::take(&mut method) {
            if !matches!(word.to_uppercase().as_str(), "GET" | "HEAD" | "OPTIONS") {
                found.add(Risk::Send);
            }
            continue;
        }
        if word.contains([SUBSTITUTED, VARIABLE]) {
            // `https://example.com/?key=$(cat key)`
            found.add(Risk::Send);
        }
        if let Some(long) = word.strip_prefix("--") {
            if let Some(value) = long.strip_prefix("request=") {
                if !matches!(value.to_uppercase().as_str(), "GET" | "HEAD" | "OPTIONS") {
                    found.add(Risk::Send);
                }
            } else if long == "request" {
                method = true;
            } else if ["data", "form", "json", "upload-file", "url-query"]
                .iter()
                .any(|flag| long.starts_with(flag))
            {
                found.add(Risk::Send);
            }
        } else if let Some(letters) = word.strip_prefix('-') {
            for (at, letter) in letters.char_indices() {
                match letter {
                    'd' | 'F' | 'T' => {
                        found.add(Risk::Send);
                        break;
                    }
                    'X' => {
                        let value = &letters[at + 1..];
                        if value.is_empty() {
                            method = true;
                        } else if !matches!(
                            value.to_uppercase().as_str(),
                            "GET" | "HEAD" | "OPTIONS"
                        ) {
                            found.add(Risk::Send);
                        }
                        break;
                    }
                    // The rest of the word is this option's value.
                    'A' | 'b' | 'c' | 'C' | 'D' | 'e' | 'E' | 'H' | 'K' | 'm' | 'o' | 'P' | 'Q'
                    | 'r' | 't' | 'u' | 'U' | 'w' | 'x' | 'y' | 'Y' | 'z' => break,
                    _ => {}
                }
            }
        }
    }
}

/// `deploy.sh`, `api-prod`, `RAILS_ENV=production`. A word with spaces is a
/// message or a title, and `NODE_ENV=production` only builds.
fn production_parts(words: &[String], found: &mut Found) {
    for word in words {
        if word.contains(char::is_whitespace) || word.starts_with("NODE_ENV=") {
            continue;
        }
        let lower = word.to_lowercase();
        let mut parts = lower.split(|c: char| !c.is_alphanumeric());
        if parts.any(|part| has(PRODUCTION_PARTS, part)) {
            found.add(Risk::Production);
        }
    }
}

/// Anywhere, because SQL travels in quotes, pipes and here-documents.
fn sql(text: &str, found: &mut Found) {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|word| !word.is_empty())
        .collect();
    let hit = words.windows(2).any(|pair| match pair[0] {
        "drop" => has(SQL_OBJECTS, pair[1]),
        "delete" => pair[1] == "from",
        "truncate" => pair[1] == "table",
        _ => false,
    });
    if hit {
        found.add(Risk::Delete);
    }
}
