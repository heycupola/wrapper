use anyhow::{Context, Result, ensure};
use qrcode::{Color, QrCode};
use std::env;
use std::io::{self, IsTerminal, Write};
use wrapper_gateway::PairingTicket;

pub fn interactive() -> bool {
    io::stdin().is_terminal()
        && io::stderr().is_terminal()
        && env::var_os("CI").is_none_or(|v| v.is_empty())
}

fn color() -> bool {
    io::stdout().is_terminal()
        && env::var_os("NO_COLOR").is_none()
        && env::var("TERM").as_deref() != Ok("dumb")
}

pub fn banner() -> String {
    let amber = if !color() {
        ""
    } else if matches!(env::var("COLORTERM").as_deref(), Ok("truecolor" | "24bit")) {
        "\x1b[38;2;255;178;36m"
    } else {
        "\x1b[33m"
    };
    let reset = if amber.is_empty() { "" } else { "\x1b[0m" };
    format!(
        "████████\n██ {amber}▄▄▄▄▄{reset}  wrapper\n██ {amber}█████{reset}  Agents and terminals, on your phone.\n██ {amber}█████{reset}"
    )
}

pub fn ask(question: &str) -> Result<String> {
    ensure!(interactive(), "this action needs an interactive terminal");
    eprint!("{question} ");
    io::stderr().flush()?;
    let mut line = String::new();
    ensure!(io::stdin().read_line(&mut line)? > 0, "canceled");
    Ok(line.trim().into())
}

pub fn confirm(question: &str) -> Result<bool> {
    let answer = ask(&format!("{question} [y/N]"))?;
    Ok(matches!(answer.to_ascii_lowercase().as_str(), "y" | "yes"))
}

/// Terminal labels can include paths and titles received from another computer.
pub fn label(value: &str) -> String {
    value
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .collect()
}

pub fn select<'a, T>(
    sessions: &'a [T],
    id: Option<&str>,
    identify: impl Fn(&T) -> &str,
    describe: impl Fn(&T) -> String,
) -> Result<&'a T> {
    if let Some(id) = id {
        return sessions
            .iter()
            .find(|s| identify(s) == id)
            .context("session not found");
    }
    match sessions {
        [] => anyhow::bail!("no sessions available"),
        [session] => Ok(session),
        _ => {
            ensure!(interactive(), "multiple sessions; select one with --id");
            for (i, item) in sessions.iter().enumerate() {
                eprintln!(
                    "  {}. {}  {}",
                    i + 1,
                    label(identify(item)),
                    label(&describe(item))
                );
            }
            let answer = ask("Session number:")?;
            let index = answer
                .parse::<usize>()
                .context("expected a session number")?;
            sessions
                .get(index.wrapping_sub(1))
                .context("invalid session number")
        }
    }
}

pub fn show_ticket(ticket: &PairingTicket, uri_only: bool) -> Result<()> {
    let mut stdout = io::stdout().lock();
    if !uri_only {
        writeln!(
            stdout,
            "Pair a device · {} · expires in 5 minutes",
            ticket.role.as_str()
        )?;
        writeln!(
            stdout,
            "Keep this code private. Scan in Wrapper or paste the link."
        )?;
        let width = rustix::termios::tcgetwinsize(&stdout)
            .ok()
            .map(|s| s.ws_col as usize)
            .filter(|&n| n > 0)
            .unwrap_or(80);
        match qr(&ticket.uri, width, color()) {
            Some(image) => write!(stdout, "{image}")?,
            None => writeln!(stdout, "QR too wide for this terminal. Use the link below.")?,
        }
        writeln!(stdout, "Code: {}", ticket.formatted_code)?;
    }
    writeln!(stdout, "{}", ticket.uri)?;
    stdout.flush()?;
    Ok(())
}

// Two modules per row. The four-module quiet zone must stay light even on
// dark terminals; in monochrome mode use the terminal's default foreground.
fn qr(text: &str, width: usize, color: bool) -> Option<String> {
    let code = QrCode::new(text.as_bytes()).ok()?;
    let side = code.width() + 8;
    if side > width {
        return None;
    }
    let dark = |x, y| {
        (4..side - 4).contains(&x)
            && (4..side - 4).contains(&y)
            && code[(x - 4, y - 4)] == Color::Dark
    };
    let mut result = String::new();
    for y in (0..side).step_by(2) {
        if color {
            result.push_str("\x1b[97;40m");
        }
        for x in 0..side {
            result.push(match (dark(x, y), dark(x, y + 1)) {
                (true, true) => ' ',
                (true, false) => '▄',
                (false, true) => '▀',
                (false, false) => '█',
            });
        }
        if color {
            result.push_str("\x1b[0m");
        }
        result.push('\n');
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_terminals_get_the_link_instead_of_wrapping_a_qr() {
        assert!(qr("test", 20, false).is_none());
        let rendered = qr("test", 80, false).unwrap();
        assert!(!rendered.contains('\x1b'));
        assert!(
            rendered
                .lines()
                .all(|s| s.starts_with("████") && s.ends_with("████"))
        );
        assert_eq!(
            rendered.lines().count(),
            rendered.lines().next().unwrap().chars().count().div_ceil(2)
        );
    }
}
