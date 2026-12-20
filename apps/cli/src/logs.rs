use crate::paths::Paths;
use anyhow::{Context, Result};
use rustix::fs::{Mode, OFlags};
use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, Write};
use std::os::unix::fs::MetadataExt;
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
    let file = path(paths);
    if file.starts_with(paths.state.join("logs")) {
        wrapper_state::private_dir(&paths.state)?;
        wrapper_state::private_dir(&paths.state.join("logs"))?;
    }
    let fd = rustix::fs::open(
        &file,
        OFlags::CREATE
            | OFlags::WRONLY
            | OFlags::APPEND
            | OFlags::CLOEXEC
            | OFlags::NOFOLLOW
            | OFlags::NONBLOCK,
        Mode::RUSR | Mode::WUSR,
    )
    .with_context(|| format!("opening {}", file.display()))?;
    let file = File::from(fd);
    let meta = file.metadata()?;
    anyhow::ensure!(
        meta.is_file()
            && meta.uid() == rustix::process::getuid().as_raw()
            && meta.mode() & 0o077 == 0,
        "gateway log must be private (0600)"
    );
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
