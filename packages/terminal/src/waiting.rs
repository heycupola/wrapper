//! When an agent waits for a person: [`crate::agent`] reads one screen, this
//! compares them over time. An agent repaints in pieces, so what it does
//! counts once it has shown the same for a moment.

use crate::agent::{self, Activity, Agent, Question};
use rustix::process::Pid;
use std::time::Duration;
use tokio::time::Instant;
use wrapper_state::{Wait, WaitKind, now};

/// Between two looks at a screen that keeps changing.
const LOOK: Duration = Duration::from_millis(150);
/// How long a screen has to say the same.
const SETTLE: Duration = Duration::from_millis(300);
/// The input line is also free between two steps of one task.
const SETTLE_IDLE: Duration = Duration::from_secs(1);
/// A shell starts another program under the same process id.
const IDENTIFY: Duration = Duration::from_millis(200);
const IDENTIFY_MAX: Duration = Duration::from_secs(60);

#[derive(Debug, PartialEq)]
pub(crate) enum Change {
    Waits(Wait),
    Over,
}

#[derive(Default)]
pub(crate) struct Waiting {
    foreground: Option<Pid>,
    agent: Option<&'static Agent>,
    identify: Option<Instant>,
    pause: Duration,

    look: Option<Instant>,
    /// What the screen says, since when.
    seen: Option<(Option<Activity>, Instant)>,
    /// What it said for long enough.
    settled: Option<Activity>,
    worked: bool,
    /// This told the registry that the program waits.
    told: bool,
    /// What is asked now, with the id under which it can be answered. The
    /// next key typed by anyone ends the id.
    question: Option<(String, Question)>,
    /// The last question and its start, for the time after a key that did not
    /// answer it.
    asked: Option<(Question, String)>,
}

impl Waiting {
    /// The program printed something.
    pub fn changed(&mut self, now: Instant) {
        self.look.get_or_insert(now + LOOK);
    }

    pub fn due(&self) -> Option<Instant> {
        self.look
    }

    /// Whether the process in the foreground should be identified now.
    pub fn identify(&mut self, foreground: Option<Pid>, now: Instant) -> Option<Pid> {
        if foreground != self.foreground {
            self.foreground = foreground;
            self.agent = None;
            self.identify = Some(now);
            self.pause = IDENTIFY;
        }
        if self.agent.is_some() || self.identify.is_none_or(|at| at > now) {
            return None;
        }
        self.identify = Some(now + self.pause);
        self.pause = (self.pause * 2).min(IDENTIFY_MAX);
        foreground
    }

    pub fn identified(&mut self, process: Pid, agent: Option<&'static Agent>, now: Instant) {
        if agent.is_some() && self.foreground == Some(process) {
            self.agent = agent;
            self.look = Some(now);
        }
    }

    pub fn agent(&self) -> Option<&'static Agent> {
        self.agent
    }

    pub fn question(&self) -> Option<&(String, Question)> {
        self.question.as_ref()
    }

    /// Someone typed: whatever was asked may be answered now.
    pub fn typed(&mut self, now: Instant) {
        self.told = false;
        if self.question.take().is_some() {
            self.settled = None;
            self.seen = None;
            self.look = Some(now + LOOK);
        }
    }

    /// Takes what the agent does by its screen, `None` for nothing known.
    pub fn look(&mut self, activity: Option<Activity>, at: Instant) -> Option<Change> {
        self.look = None;
        let since = match &self.seen {
            Some((seen, since)) if *seen == activity => *since,
            _ => {
                self.seen = Some((activity.clone(), at));
                at
            }
        };
        if activity == self.settled {
            return None;
        }
        let settle = match activity {
            Some(Activity::Idle) | None => SETTLE_IDLE,
            _ => SETTLE,
        };
        if at < since + settle {
            self.look = Some((since + settle).min(at + LOOK));
            return None;
        }
        self.settled = activity.clone();
        self.question = None;
        let told = std::mem::take(&mut self.told);
        let wait = |agent: &str, kind, since, question| {
            Change::Waits(Wait {
                since,
                kind: Some(kind),
                agent: agent::by_id(agent).map(|agent| agent.name.clone()),
                question,
            })
        };
        match activity {
            Some(Activity::Asks(question)) => {
                let since = match self.asked.take() {
                    Some((asked, since)) if asked == question => since,
                    _ => now(),
                };
                let id = crate::host::session_id();
                self.asked = Some((question.clone(), since.clone()));
                let change = wait(&question.agent, question.kind, since, Some(id.clone()));
                self.question = Some((id, question));
                (self.worked, self.told) = (true, true);
                Some(change)
            }
            Some(Activity::Working) => {
                self.worked = true;
                self.asked = None;
                Some(Change::Over)
            }
            Some(Activity::Idle) if std::mem::take(&mut self.worked) => {
                self.asked = None;
                self.told = true;
                let agent = self.agent.map_or("", |agent| &agent.id);
                Some(wait(agent, WaitKind::Message, now(), None))
            }
            // A hook may know more than the screen shows.
            Some(Activity::Idle) | None => told.then_some(Change::Over),
        }
    }
}

/// The agent that runs as `process`.
pub(crate) fn program(process: Pid) -> Option<&'static Agent> {
    let process = process.as_raw_nonzero();
    #[cfg(target_os = "linux")]
    let arguments = std::fs::read(format!("/proc/{process}/cmdline")).ok()?;
    #[cfg(not(target_os = "linux"))]
    let arguments = std::process::Command::new("/bin/ps")
        .args(["-ww", "-o", "args=", "-p", &process.to_string()])
        .output()
        .ok()?
        .stdout;
    let arguments = String::from_utf8_lossy(&arguments);
    agent::identify(arguments.split(['\0', ' ', '\n']).filter(|a| !a.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{Choice, Role};

    fn question(text: &str) -> Activity {
        Activity::Asks(Question {
            agent: "claude".into(),
            kind: WaitKind::Permission,
            text: text.into(),
            command: None,
            complete: true,
            choices: vec![Choice {
                label: "Yes".into(),
                role: Role::Allow,
                keys: "1".into(),
            }],
        })
    }

    struct Watch(Waiting, Instant);

    impl Watch {
        fn new() -> Watch {
            let waiting = Waiting {
                agent: agent::by_id("claude"),
                ..Waiting::default()
            };
            Watch(waiting, Instant::now())
        }

        /// The screen stays like this for a while.
        fn shows(&mut self, activity: Option<Activity>, millis: u64) -> Option<Change> {
            let mut change = None;
            self.0.changed(self.1);
            for _ in 0..millis / 50 {
                self.1 += Duration::from_millis(50);
                if self.0.due().is_some_and(|at| at <= self.1) {
                    change = self.0.look(activity.clone(), self.1).or(change);
                }
            }
            change
        }
    }

    fn waits(change: Option<Change>) -> Wait {
        match change {
            Some(Change::Waits(wait)) => wait,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_question_waits_until_it_is_gone() {
        let mut w = Watch::new();
        assert_eq!(w.shows(Some(Activity::Working), 1000), Some(Change::Over));
        let wait = waits(w.shows(Some(question("a")), 1000));
        assert_eq!(wait.kind, Some(WaitKind::Permission));
        assert_eq!(wait.agent.as_deref(), Some("Claude Code"));
        assert_eq!(wait.question.as_ref(), w.0.question().map(|q| &q.0));
        // Half a repaint is no change.
        assert_eq!(w.shows(None, 200), None);
        assert_eq!(w.shows(Some(question("a")), 1000), None);
        assert_eq!(wait.question.as_ref(), w.0.question().map(|q| &q.0));
        assert_eq!(w.shows(None, 2000), Some(Change::Over));
        assert!(w.0.question().is_none());
    }

    #[test]
    fn a_key_ends_the_id_but_not_the_wait() {
        let mut w = Watch::new();
        let first = waits(w.shows(Some(question("a")), 1000));
        w.0.typed(w.1);
        assert!(w.0.question().is_none());
        std::thread::sleep(Duration::from_millis(5));
        let again = waits(w.shows(Some(question("a")), 1000));
        assert_eq!(again.since, first.since);
        assert_ne!(again.question, first.question);
        w.0.typed(w.1);
        let other = waits(w.shows(Some(question("b")), 1000));
        assert_ne!(other.since, first.since);
    }

    #[test]
    fn only_work_can_be_finished() {
        let mut w = Watch::new();
        assert_eq!(w.shows(Some(Activity::Idle), 3000), None);
        w.shows(Some(Activity::Working), 1000);
        // Between two steps.
        assert_eq!(w.shows(Some(Activity::Idle), 500), None);
        assert_eq!(w.shows(Some(Activity::Working), 1000), None);
        let wait = waits(w.shows(Some(Activity::Idle), 2000));
        assert_eq!((wait.kind, wait.question), (Some(WaitKind::Message), None));
        // A draft is no work.
        w.0.typed(w.1);
        assert_eq!(w.shows(None, 2000), None);
        assert_eq!(w.shows(Some(Activity::Idle), 2000), None);
    }

    #[test]
    fn identifies_a_program_that_starts_late() {
        let mut w = Waiting::default();
        let (shell, now) = (Pid::from_raw(7), Instant::now());
        assert_eq!(w.identify(shell, now), shell);
        assert_eq!(w.identify(shell, now), None);
        w.identified(shell.unwrap(), None, now);
        assert_eq!(w.identify(shell, now + IDENTIFY), shell);
        w.identified(shell.unwrap(), agent::by_id("codex"), now);
        assert_eq!(w.identify(shell, now + IDENTIFY_MAX), None);
        assert_eq!(w.agent().unwrap().id, "codex");
        // An answer about a process that has left changes nothing.
        let next = Pid::from_raw(8);
        assert_eq!(w.identify(next, now), next);
        w.identified(shell.unwrap(), agent::by_id("codex"), now);
        assert!(w.agent().is_none());
    }
}
