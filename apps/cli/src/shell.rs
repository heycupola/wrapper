//! Optional shell integration. Only these two explicit commands edit profiles.

use crate::{paths::Paths, ui};
use anyhow::{Context, Result, bail, ensure};
use clap::{Args, ValueEnum};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, io};

const START: &str = "# >>> wrapper init >>>";
const END: &str = "# <<< wrapper init <<<";

/// clap_complete also offers hidden subcommands, which are internal here.
fn visible(cmd: &clap::Command) -> clap::Command {
    clap::Command::new(cmd.get_name().to_owned())
        .about(cmd.get_about().cloned().unwrap_or_default())
        .args(cmd.get_arguments())
        .subcommands(
            cmd.get_subcommands()
                .filter(|c| !c.is_hide_set())
                .map(visible),
        )
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
}

impl Shell {
    fn name(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::Zsh => "zsh",
            Self::Fish => "fish",
        }
    }

    fn file(self, paths: &Paths) -> Result<PathBuf> {
        let home = PathBuf::from(env::var_os("HOME").context("missing HOME")?);
        if paths.dev {
            let filename = match self {
                Self::Bash => ".bashrc",
                Self::Zsh => ".zshrc",
                Self::Fish => "config.fish",
            };
            return Ok(paths.state.join("fake-rc").join(filename));
        }
        let dir = |var: &str, fallback: PathBuf| {
            env::var_os(var)
                .map(PathBuf::from)
                .filter(|s| s.is_absolute())
                .unwrap_or(fallback)
        };
        Ok(match self {
            Self::Bash => home.join(".bashrc"),
            Self::Zsh => dir("ZDOTDIR", home).join(".zshrc"),
            Self::Fish => dir("XDG_CONFIG_HOME", home.join(".config")).join("fish/config.fish"),
        })
    }

    pub fn completions(self, cmd: &clap::Command) -> Vec<u8> {
        let shell = match self {
            Self::Bash => clap_complete::Shell::Bash,
            Self::Zsh => clap_complete::Shell::Zsh,
            Self::Fish => clap_complete::Shell::Fish,
        };
        let mut script = Vec::new();
        clap_complete::generate(shell, &mut visible(cmd), "wrapper", &mut script);
        script
    }

    pub fn snippet(self) -> String {
        match self {
            Self::Fish => "if status is-interactive; and isatty stdin; and isatty stdout; and not set -q WRAPPER_WRAPPED; and not set -q WRAPPER_DISABLE\n  exec wrapper shell-host --shell fish\nend".into(),
            _ => format!("if [ -t 0 ] && [ -t 1 ] && [ -z \"$WRAPPER_WRAPPED\" ] && [ -z \"$WRAPPER_DISABLE\" ]; then\n  case $- in *i*) exec wrapper shell-host --shell {} ;; esac\nfi", self.name()),
        }
    }

    fn block(self, dev: bool) -> String {
        let env = if dev { "WRAPPER_ENV=development " } else { "" };
        let cmd = format!("{env}wrapper init {}", self.name());
        let line = if self == Self::Fish {
            format!("if type -q wrapper; {cmd} | source; end")
        } else {
            format!("if command -v wrapper >/dev/null 2>&1; then eval \"$({cmd})\"; fi")
        };
        format!("{START}\n# Managed by `wrapper install`. Do not edit manually.\n{line}\n{END}\n")
    }
}

#[derive(Args)]
pub struct Options {
    /// Comma-separated shells: bash,zsh,fish.
    #[arg(short, long = "shell", value_delimiter = ',', conflicts_with = "all")]
    pub shells: Vec<Shell>,
    /// Use all detected supported shells.
    #[arg(long)]
    all: bool,
    /// Choose shells interactively.
    #[arg(short, long, conflicts_with_all = ["shells", "all"])]
    interactive: bool,
    /// Confirm the displayed changes.
    #[arg(short, long)]
    yes: bool,
    /// Preview changes without writing files.
    #[arg(long)]
    dry_run: bool,
}

fn selected(paths: &Paths, opts: &Options, remove: bool) -> Result<Vec<Shell>> {
    if !opts.shells.is_empty() {
        return Ok(opts.shells.clone());
    }
    let current = env::var_os("SHELL").map(PathBuf::from);
    let dirs = env::var_os("PATH").unwrap_or_default();
    let mut shells = Vec::new();
    for &shell in Shell::value_variants() {
        let active = current
            .as_ref()
            .and_then(|p| p.file_name())
            .is_some_and(|n| n == shell.name());
        let supported = active || env::split_paths(&dirs).any(|p| p.join(shell.name()).is_file());
        if opts.interactive && supported {
            if ui::confirm(&format!("Include {}?", shell.name()))? {
                shells.push(shell);
            }
        } else if !opts.interactive
            && ((opts.all && supported)
                || (!opts.all && active)
                || (remove && shell.file(paths)?.is_file()))
        {
            shells.push(shell);
        }
    }
    if !opts.interactive && shells.is_empty() {
        bail!("choose a supported shell with --shell bash, --shell zsh or --shell fish");
    }
    Ok(shells)
}

fn replace_block(input: &str, block: &str) -> Result<String> {
    let mut lines = input.split_inclusive('\n');
    let mut output = String::new();
    let mut replaced = false;
    while let Some(line) = lines.next() {
        match line.trim_end() {
            START => {
                ensure!(!replaced, "multiple Wrapper blocks; inspect the file first");
                loop {
                    match lines
                        .next()
                        .context("missing Wrapper end marker")?
                        .trim_end()
                    {
                        END => break,
                        START => bail!("nested Wrapper blocks; inspect the file first"),
                        _ => {}
                    }
                }
                output.push_str(block);
                replaced = true;
            }
            END => bail!("unmatched Wrapper end marker"),
            _ => output.push_str(line),
        }
    }
    if !replaced && !block.is_empty() {
        if !output.is_empty() && !output.ends_with('\n') {
            output.push('\n');
        }
        output.push_str(block);
    }
    Ok(output)
}

fn patch(path: &Path, block: &str) -> Result<()> {
    let target = match path.symlink_metadata() {
        Ok(_) => fs::canonicalize(path)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound && block.is_empty() => return Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => path.to_owned(),
        Err(e) => return Err(e.into()),
    };
    let before = if target.try_exists()? {
        ensure!(target.is_file(), "expected an ordinary shell profile");
        fs::read_to_string(&target)?
    } else {
        String::new()
    };
    let after = replace_block(&before, block)?;
    if after == before {
        return Ok(());
    }
    let parent = target.parent().context("missing profile directory")?;
    fs::create_dir_all(parent)?;
    if !before.is_empty() && !before.lines().any(|line| line.trim_end() == START) {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
        let mut name = target.as_os_str().to_owned();
        name.push(format!(".wrapper-backup-{stamp}"));
        let backup = PathBuf::from(name);
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&backup)?
            .write_all(before.as_bytes())?;
        println!("Backup: {}", backup.display());
    }
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(after.as_bytes())?;
    if let Ok(meta) = target.metadata() {
        file.as_file().set_permissions(meta.permissions())?;
    }
    file.persist(target)?;
    Ok(())
}

pub fn edit(paths: &Paths, options: Options, remove: bool) -> Result<()> {
    let mut edits = Vec::new();
    for shell in selected(paths, &options, remove)? {
        let file = shell.file(paths)?;
        let block = if remove {
            String::new()
        } else {
            shell.block(paths.dev)
        };
        println!(
            "{}: {}",
            if remove {
                "Remove Wrapper block"
            } else {
                "Wrap interactive shells"
            },
            file.display()
        );
        if options.dry_run {
            print!("{block}");
        }
        edits.push((file, block));
    }
    if options.dry_run || edits.is_empty() {
        return Ok(());
    }
    if !options.yes && !ui::confirm("Apply these profile changes?")? {
        return Ok(());
    }
    for (file, block) in edits {
        patch(&file, &block).with_context(|| format!("editing {}", file.display()))?;
    }
    println!("Open a new terminal for the change to take effect.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reversible_and_idempotent() {
        for shell in Shell::value_variants() {
            let input = "export EDITOR=vi\n\n";
            let block = shell.block(false);
            let next = replace_block(input, &block).unwrap();
            assert_eq!(replace_block(&next, &block).unwrap(), next);
            assert_eq!(replace_block(&next, "").unwrap(), input);
            assert!(shell.snippet().contains("WRAPPER_DISABLE"));
        }
        assert!(replace_block(START, "").is_err());
    }

    #[test]
    fn leaves_symlink_in_place_and_keeps_the_backup() {
        let dir = tempfile::tempdir().unwrap();
        let (file, link) = (dir.path().join("profile"), dir.path().join(".zshrc"));
        fs::write(&file, "alias ll='ls -l'\n").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        patch(&link, &Shell::Zsh.block(false)).unwrap();
        patch(&link, "").unwrap();
        assert!(link.is_symlink());
        assert_eq!(fs::read_to_string(&file).unwrap(), "alias ll='ls -l'\n");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
    }
}
