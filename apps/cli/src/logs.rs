use crate::paths::Paths;
use anyhow::{Context, Result};
use rustix::fs::{Mode, OFlags};
use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use std::{env, fs};

fn path(paths: &Paths) -> PathBuf {
    env::var_os("WRAPPER_LOG_FILE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            paths.state.join("logs").join(if paths.dev {
                "debug.log"
            } else {
                "wrapper.log"
            })
        })
}

/// Only the detached gateway's diagnostics are persisted. The PTY, pairing
/// link, and responses from the local control API never go through this file.
pub fn sink(paths: &Paths) -> Result<Stdio> {
    if env::var("WRAPPER_LOG").as_deref() == Ok("off") {
        return Ok(Stdio::null());
    }
    let path = path(paths);
    let own = path.starts_with(paths.state.join("logs"));
    if own {
        wrapper_state::private_dir(&paths.state)?;
        wrapper_state::private_dir(&paths.state.join("logs"))?;
    }
    let fd = rustix::fs::open(
        &path,
        OFlags::CREATE
            | OFlags::WRONLY
            | OFlags::APPEND
            | OFlags::CLOEXEC
            | OFlags::NOFOLLOW
            | OFlags::NONBLOCK,
        Mode::RUSR | Mode::WUSR,
    )
    .with_context(|| format!("opening {}", path.display()))?;
    let file = File::from(fd);
    let meta = file.metadata()?;
    anyhow::ensure!(
        meta.is_file() && meta.uid() == rustix::process::getuid().as_raw(),
        "gateway log must be a regular file that you own: {}",
        path.display()
    );
    if meta.mode() & 0o077 != 0 {
        // An existing log keeps the mode it was created with. Repair Wrapper's
        // own file, but never change one the user chose with WRAPPER_LOG_FILE.
        anyhow::ensure!(
            own,
            "gateway log must be private: run chmod 600 on {}",
            path.display()
        );
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    Ok(Stdio::from(file))
}

pub async fn show(paths: &Paths, lines: usize, follow: bool) -> Result<()> {
    let path = path(paths);
    if !path.try_exists()? {
        eprintln!("No log file yet at {}", path.display());
        return Ok(());
    }
    let mut input = BufReader::new(File::open(&path)?);
    let mut tail = VecDeque::new();
    for line in input.by_ref().lines() {
        tail.push_back(line?);
        if tail.len() > lines {
            tail.pop_front();
        }
    }
    for line in tail {
        println!("{line}");
    }
    if !follow {
        return Ok(());
    }
    loop {
        tokio::select! {
            result = tokio::signal::ctrl_c() => return Ok(result?),
            _ = tokio::time::sleep(Duration::from_millis(250)) => {}
        }
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if meta.ino() != input.get_ref().metadata()?.ino()
            || meta.len() < input.stream_position()?
        {
            input = BufReader::new(File::open(&path)?);
        }
        io::copy(&mut input, &mut io::stdout())?;
        io::stdout().flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repairs_the_mode_of_an_existing_log() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths {
            state: dir.path().join("wrapper"),
            config: dir.path().join("config"),
            dev: false,
        };
        let log = paths.state.join("logs/wrapper.log");
        fs::create_dir_all(log.parent().unwrap()).unwrap();
        fs::write(&log, "old\n").unwrap();
        fs::set_permissions(&log, fs::Permissions::from_mode(0o644)).unwrap();
        sink(&paths).unwrap();
        assert_eq!(log.metadata().unwrap().mode() & 0o777, 0o600);
        assert_eq!(fs::read_to_string(&log).unwrap(), "old\n");
    }
}
