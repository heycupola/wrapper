//! A pseudo-terminal whose slave is the controlling terminal of a new
//! session, so the kernel line discipline delivers Ctrl+C, Ctrl+Z and Ctrl+\
//! to the foreground job exactly as in a real terminal.

use crate::size::Size;
use anyhow::{Context, Result};
use rustix::fs::{Mode, OFlags, fcntl_getfl, fcntl_setfl, open};
use rustix::io::{Errno, FdFlags, fcntl_setfd};
use rustix::process::{Pid, Signal, kill_process_group};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{
    LocalModes, OptionalActions, Termios, tcgetattr, tcgetpgrp, tcsetattr, tcsetwinsize,
};
use std::ffi::OsString;
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::process::Stdio;
use tokio::io::Interest;
use tokio::io::unix::AsyncFd;
use tokio::process::{Child, Command};

pub(crate) struct Pty {
    master: AsyncFd<OwnedFd>,
    /// Held open by the host so output written just before the child exits
    /// stays readable until drained, on macOS as on Linux.
    slave: OwnedFd,
    pid: Pid,
}

pub(crate) struct Spawn<'a> {
    pub argv: &'a [OsString],
    pub env: &'a [(OsString, OsString)],
    pub size: Size,
    /// The owner's cooked settings (erase key, IUTF8, ...), as `script` does.
    pub termios: Option<&'a Termios>,
}

impl Pty {
    pub fn spawn(spec: Spawn<'_>) -> Result<(Pty, Child)> {
        let (program, args) = spec.argv.split_first().context("empty command")?;
        let (master, slave) = open_pair()?;
        if let Some(termios) = spec.termios {
            tcsetattr(&slave, OptionalActions::Now, termios)?;
        } else {
            // Pipe/file input has no owner TTY. Do not leak input, including
            // the synthetic ^D at EOF, into stdout or a viewer's replay.
            let mut settings = tcgetattr(&slave)?;
            settings
                .local_modes
                .remove(LocalModes::ECHO | LocalModes::ECHONL);
            tcsetattr(&slave, OptionalActions::Now, &settings)?;
        }
        set_size(&master, &slave, spec.size)?;

        let mut cmd = Command::new(program);
        cmd.args(args)
            .envs(spec.env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::from(slave.try_clone()?))
            .stdout(Stdio::from(slave.try_clone()?))
            .stderr(Stdio::from(slave.try_clone()?))
            .kill_on_drop(false);
        // SAFETY: only async-signal-safe system calls run between fork and exec.
        unsafe {
            cmd.pre_exec(|| {
                rustix::process::setsid()?;
                rustix::process::ioctl_tiocsctty(BorrowedFd::borrow_raw(0))?;
                Ok(())
            });
        }
        let child = cmd
            .spawn()
            .with_context(|| format!("starting {}", program.to_string_lossy()))?;
        let pid = child
            .id()
            .and_then(|id| Pid::from_raw(id as i32))
            .context("child pid")?;

        set_nonblocking(&master)?;
        let master = crate::console::reactor(master, Interest::READABLE | Interest::WRITABLE)?;
        Ok((Pty { master, slave, pid }, child))
    }

    /// `Ok(0)` once the PTY is hung up.
    pub async fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            let mut guard = self.master.readable().await?;
            // A single burst can arrive as hundreds of tiny writes. Combine
            // only bytes already available, never wait to fill the buffer.
            // Bound the work per turn so typing still gets a chance.
            let mut used = 0;
            for _ in 0..16 {
                match guard.try_io(|fd| read_master(fd.get_ref(), &mut buf[used..])) {
                    Ok(Ok(0)) => return Ok(used),
                    Ok(Ok(n)) => {
                        used += n;
                        if used == buf.len() {
                            break;
                        }
                    }
                    Ok(Err(e)) if used == 0 => return Err(e),
                    Ok(Err(_)) | Err(_) => break,
                }
            }
            if used > 0 {
                return Ok(used);
            }
        }
    }

    /// Non-blocking; `Ok(None)` when nothing is buffered.
    pub fn try_read(&self, buf: &mut [u8]) -> io::Result<Option<usize>> {
        match read_master(self.master.get_ref(), buf) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(None),
            other => other.map(Some),
        }
    }

    /// Writes what fits without blocking.
    pub fn try_write(&self, buf: &[u8]) -> io::Result<usize> {
        match rustix::io::write(self.master.get_ref(), buf) {
            Err(Errno::AGAIN) => Ok(0),
            other => Ok(other?),
        }
    }

    pub async fn write(&self, buf: &[u8]) -> io::Result<usize> {
        loop {
            let mut guard = self.master.writable().await?;
            let result = guard.try_io(|fd| match rustix::io::write(fd.get_ref(), buf) {
                Err(Errno::AGAIN) => Err(io::ErrorKind::WouldBlock.into()),
                other => Ok(other?),
            });
            if let Ok(result) = result {
                return result;
            }
        }
    }

    pub fn resize(&self, size: Size) {
        let _ = set_size(self.master.get_ref(), &self.slave, size);
    }

    pub fn pid(&self) -> Pid {
        self.pid
    }

    pub fn foreground(&self) -> Option<Pid> {
        tcgetpgrp(self.master.get_ref())
            .or_else(|_| tcgetpgrp(&self.slave))
            .ok()
    }

    /// The shell itself is in the foreground: it sits at a prompt.
    pub fn idle(&self) -> bool {
        self.foreground() == Some(self.pid)
    }

    /// The program reads a line without showing it: a password prompt. A
    /// program that draws its own input turns off both modes, not only echo.
    pub fn hides_input(&self) -> bool {
        let modes = tcgetattr(self.master.get_ref()).or_else(|_| tcgetattr(&self.slave));
        modes.is_ok_and(|m| {
            m.local_modes.contains(LocalModes::ICANON) && !m.local_modes.contains(LocalModes::ECHO)
        })
    }

    /// Asks the foreground program to repaint, for a viewer that just joined.
    pub fn redraw(&self) {
        if let Some(pgrp) = self.foreground() {
            let _ = kill_process_group(pgrp, Signal::WINCH);
        }
    }

    /// Waits for the child, discarding its output: on macOS and the BSDs an
    /// exiting session leader blocks until its terminal output is read.
    pub async fn reap(&self, child: &mut Child) -> io::Result<std::process::ExitStatus> {
        let mut buf = [0u8; 4096];
        loop {
            tokio::select! {
                status = child.wait() => return status,
                read = self.read(&mut buf) => {
                    if !matches!(read, Ok(n) if n > 0) {
                        return child.wait().await;
                    }
                }
            }
        }
    }

    /// Hangs up the session like a closed terminal window would. Closing the
    /// master does the same once the host drops it.
    pub fn hangup(&self) {
        for pgrp in [Some(self.pid), self.foreground()].into_iter().flatten() {
            let _ = kill_process_group(pgrp, Signal::HUP);
            let _ = kill_process_group(pgrp, Signal::CONT);
        }
    }
}

/// A blocking master and a slave that is nobody's controlling terminal yet.
pub(crate) fn open_pair() -> Result<(OwnedFd, OwnedFd)> {
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).context("openpt")?;
    fcntl_setfd(&master, FdFlags::CLOEXEC)?;
    grantpt(&master).context("grantpt")?;
    unlockpt(&master).context("unlockpt")?;
    let path = ptsname(&master, Vec::new()).context("ptsname")?;
    let slave = open(
        path.as_c_str(),
        OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .context("opening the PTY slave")?;
    Ok((master, slave))
}

pub(crate) fn set_nonblocking(fd: impl AsFd) -> io::Result<()> {
    fcntl_setfl(&fd, fcntl_getfl(&fd)? | OFlags::NONBLOCK).map_err(Into::into)
}

fn read_master(fd: &OwnedFd, buf: &mut [u8]) -> io::Result<usize> {
    match rustix::io::read(fd, buf) {
        // Linux reports a hung-up PTY as EIO rather than end of file.
        Err(Errno::IO) => Ok(0),
        Err(Errno::AGAIN) => Err(io::ErrorKind::WouldBlock.into()),
        other => Ok(other?),
    }
}

fn set_size(master: impl AsFd, slave: impl AsFd, size: Size) -> io::Result<()> {
    tcsetwinsize(master, size.winsize())
        .or_else(|_| tcsetwinsize(slave, size.winsize()))
        .map_err(Into::into)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::time::timeout;

    pub(crate) fn argv(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    fn quiet_env() -> Vec<(OsString, OsString)> {
        [("ENV", ""), ("PS1", "$ "), ("HISTFILE", "/dev/null")]
            .iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect()
    }

    fn spawn(args: &[&str], size: Size) -> (Pty, Child) {
        Pty::spawn(Spawn {
            argv: &argv(args),
            env: &quiet_env(),
            size,
            termios: None,
        })
        .unwrap()
    }

    async fn read_until(pty: &Pty, seen: &mut String, needle: &str) {
        let mut buf = [0u8; 4096];
        timeout(Duration::from_secs(10), async {
            while !seen.contains(needle) {
                let n = pty.read(&mut buf).await.unwrap();
                assert!(n > 0, "PTY closed before {needle:?}; saw {seen:?}");
                seen.push_str(&String::from_utf8_lossy(&buf[..n]));
            }
        })
        .await
        .unwrap_or_else(|_| panic!("timed out waiting for {needle:?}; saw {seen:?}"));
    }

    fn write_all(pty: &Pty, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            let n = pty.try_write(bytes).unwrap();
            bytes = &bytes[n..];
        }
    }

    #[tokio::test]
    async fn child_gets_a_controlling_tty_with_the_size() {
        let (pty, mut child) = spawn(
            &[
                "/bin/sh",
                "-c",
                "trap 'echo WINCH' WINCH; echo \"A $(stty size) $(tty)\"; read x; echo \"B $(stty size)\"",
            ],
            Size {
                cols: 101,
                rows: 33,
            },
        );
        let mut seen = String::new();
        read_until(&pty, &mut seen, "A 33 101 /dev/").await;
        pty.resize(Size { cols: 70, rows: 20 });
        write_all(&pty, b"\n");
        read_until(&pty, &mut seen, "B 20 70").await;
        let status = timeout(Duration::from_secs(5), async {
            let mut buf = [0u8; 1024];
            loop {
                tokio::select! {
                    status = child.wait() => break status.unwrap(),
                    _ = pty.read(&mut buf) => {}
                }
            }
        })
        .await
        .unwrap();
        assert!(status.success());
    }

    #[tokio::test]
    async fn ctrl_c_reaches_the_foreground_job() {
        let (pty, mut child) = spawn(
            &[
                "/bin/sh",
                "-c",
                "trap 'echo GOT-INT; exit 7' INT; echo READY; while :; do sleep 0.05; done",
            ],
            Size::DEFAULT,
        );
        let mut seen = String::new();
        read_until(&pty, &mut seen, "READY").await;
        write_all(&pty, b"\x03");
        read_until(&pty, &mut seen, "GOT-INT").await;
        let status = timeout(Duration::from_secs(5), child.wait())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(status.code(), Some(7));
    }

    #[tokio::test]
    async fn interactive_shell_idle_and_busy() {
        let (pty, mut child) = spawn(&["/bin/sh", "-i"], Size::DEFAULT);
        let mut seen = String::new();
        write_all(&pty, b"echo MARK$((40+2))\n");
        read_until(&pty, &mut seen, "MARK42").await;
        timeout(Duration::from_secs(5), async {
            while !pty.idle() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("shell never idle");
        write_all(&pty, b"sleep 2\n");
        timeout(Duration::from_secs(5), async {
            while pty.idle() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("job never in the foreground");
        // Ctrl+Z stops the job and the shell takes the terminal back.
        write_all(&pty, b"\x1a");
        timeout(Duration::from_secs(5), async {
            while !pty.idle() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("Ctrl+Z did not return to the shell");
        pty.hangup();
        timeout(Duration::from_secs(5), pty.reap(&mut child))
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn output_written_before_exit_is_drained() {
        let (pty, mut child) = spawn(
            &[
                "/bin/sh",
                "-c",
                "i=0; while [ $i -lt 3000 ]; do echo line$i; i=$((i+1)); done",
            ],
            Size::DEFAULT,
        );
        let mut all = Vec::new();
        let mut buf = [0u8; 65536];
        timeout(Duration::from_secs(10), async {
            loop {
                tokio::select! {
                    _ = child.wait() => break,
                    n = pty.read(&mut buf) => all.extend_from_slice(&buf[..n.unwrap()]),
                }
            }
        })
        .await
        .unwrap();
        while let Some(n) = pty.try_read(&mut buf).unwrap() {
            if n == 0 {
                break;
            }
            all.extend_from_slice(&buf[..n]);
        }
        let text = String::from_utf8_lossy(&all);
        assert!(text.contains("line0\r\n") && text.contains("line2999\r\n"));
    }
}
