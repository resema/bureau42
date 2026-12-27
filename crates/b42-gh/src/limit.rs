//! Time limits for `gh` and `git` (bug #154). A call that does not end within
//! its limit is killed, together with the processes it started.
//!
//! Each call runs in its own process group. At the limit the group gets
//! SIGTERM, so `git` can remove its lock files and half-made clones, and
//! after a short grace SIGKILL.

use anyhow::{Context, Result, anyhow};
use std::io::{self, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// `ASSUMPTION`: the limit of one `gh` call.
const GH_LIMIT_S: u64 = 120;
/// `ASSUMPTION`: the limit of one `git` call.
const GIT_LIMIT_S: u64 = 600;
/// How long a process group has to end after SIGTERM, and again after SIGKILL.
const GRACE: Duration = Duration::from_secs(2);

/// Spawn attempts when the binary is briefly busy (see `is_text_file_busy`).
const SPAWN_TRIES: u32 = 5;
const SPAWN_RETRY_PAUSE: Duration = Duration::from_millis(20);

/// The variable, in whole seconds, overrides the default (tests set it).
fn limit(variable: &str, default_s: u64) -> Duration {
    let set = std::env::var(variable).ok().and_then(|v| v.parse().ok());
    Duration::from_secs(set.filter(|s| *s > 0).unwrap_or(default_s))
}

pub fn gh_limit() -> Duration {
    limit("B42_GH_TIMEOUT_S", GH_LIMIT_S)
}

pub fn git_limit() -> Duration {
    limit("B42_GIT_TIMEOUT_S", GIT_LIMIT_S)
}

/// ETXTBSY: on Linux, exec of a file fails while any process still holds it
/// open for writing. A script written and run at once can hit this when a
/// concurrent fork (another thread) briefly inherits the write fd before its
/// own exec closes it. It clears within milliseconds, so spawn is retried.
pub fn is_text_file_busy(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::ExecutableFileBusy
}

/// The error of a killed call. It holds no output of the call, so no token.
fn timed_out(limit: Duration) -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        format!(
            "killed: not done within the time limit of {} s",
            limit.as_secs()
        ),
    )
}

/// Output is piped; stdin is closed unless there is something to write.
fn prepare(cmd: &mut Command, stdin: bool) {
    cmd.stdin(if stdin { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
}

fn signal_group(leader: u32, signal: libc::c_int) {
    if let Ok(group) = libc::pid_t::try_from(leader) {
        // SAFETY: `kill` takes two integers. A negative pid names the group
        // the child leads; 0 and 1 cannot be the id of a child.
        unsafe { libc::kill(-group, signal) };
    }
}

fn spawn(cmd: &mut Command) -> io::Result<Child> {
    let mut tries = 1;
    loop {
        match cmd.spawn() {
            Err(e) if is_text_file_busy(&e) && tries < SPAWN_TRIES => {
                tries += 1;
                std::thread::sleep(SPAWN_RETRY_PAUSE);
            }
            result => return result,
        }
    }
}

/// `Command::output` with a time limit. A killed call fails with
/// `ErrorKind::TimedOut`.
pub fn output(cmd: &mut Command, limit: Duration, stdin: Option<&str>) -> io::Result<Output> {
    prepare(cmd, stdin.is_some());
    let mut child = spawn(cmd)?;
    let leader = child.id();
    // Written from a thread: a child that does not read must not block us.
    let writer = child.stdin.take().zip(stdin).map(|(mut pipe, text)| {
        let text = text.to_owned();
        std::thread::spawn(move || pipe.write_all(text.as_bytes()))
    });
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || send.send(child.wait_with_output()));
    let Ok(out) = receive.recv_timeout(limit) else {
        signal_group(leader, libc::SIGTERM);
        let _ = receive.recv_timeout(GRACE);
        signal_group(leader, libc::SIGKILL);
        // Waits for the reaping; a process that left the group may hold the
        // pipes open, so not forever.
        let _ = receive.recv_timeout(GRACE);
        return Err(timed_out(limit));
    };
    let out = out?;
    if let Some(writer) = writer {
        let written = writer.join().unwrap_or(Ok(()));
        // A failed call says more than the broken pipe it left behind.
        if out.status.success() {
            written?;
        }
    }
    Ok(out)
}

/// `output` for async callers: the runtime is not blocked while it waits.
pub async fn output_async(cmd: Command, limit: Duration) -> io::Result<Output> {
    let mut cmd = tokio::process::Command::from(cmd);
    prepare(cmd.as_std_mut(), false);
    let mut tries = 1;
    let child = loop {
        match cmd.spawn() {
            Err(e) if is_text_file_busy(&e) && tries < SPAWN_TRIES => {
                tries += 1;
                tokio::time::sleep(SPAWN_RETRY_PAUSE).await;
            }
            result => break result?,
        }
    };
    let leader = child.id();
    let wait = child.wait_with_output();
    tokio::pin!(wait);
    if let Ok(out) = tokio::time::timeout(limit, &mut wait).await {
        return out;
    }
    if let Some(leader) = leader {
        signal_group(leader, libc::SIGTERM);
        let ended = tokio::time::timeout(GRACE, &mut wait).await.is_ok();
        signal_group(leader, libc::SIGKILL);
        if !ended {
            let _ = tokio::time::timeout(GRACE, &mut wait).await;
        }
    }
    Err(timed_out(limit))
}

fn git_result(out: io::Result<Output>, what: &str) -> Result<Output> {
    match out {
        Err(e) if e.kind() == io::ErrorKind::TimedOut => Err(anyhow!("git {what} failed: {e}")),
        out => out.context("cannot run git"),
    }
}

/// A `git` call under the `git` limit; `what` names it in the error.
pub fn git_output(cmd: &mut Command, what: &str, stdin: Option<&str>) -> Result<Output> {
    git_result(output(cmd, git_limit(), stdin), what)
}

/// `git_output` for async callers.
pub async fn git_output_async(cmd: Command, what: &str) -> Result<Output> {
    git_result(output_async(cmd, git_limit()).await, what)
}
