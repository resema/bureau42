//! `b42 supervise` (SYS-65): what runs in the daemon's pane. It starts `b42d`, starts it again
//! after a crash with a growing pause, and gives up after too many crashes: it then starts
//! nothing again, but keeps running until a signal ends it with exit code 1 (ADR-0023). A clean
//! stop (a signal, or `b42d` ending with success) starts nothing again. The observer runs
//! beside all of this, also after the give-up, until the process ends (SYS-77). A `b42d` whose
//! supervisor is killed is killed too, if it does not end by itself (#198). A supervisor that a
//! cargo test started stops as on a signal when that test binary is gone (#380).

use crate::{observer, release};
use anyhow::{Context, Result};
use b42_herdr::test_parent;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::signal::unix::{Signal, SignalKind, signal};

/// ASSUMPTION (G5 design): after this many crashes within [`CRASH_WINDOW`] it gives up.
pub const MAX_CRASHES: usize = 3;
/// ASSUMPTION (G5 design).
pub const CRASH_WINDOW: Duration = Duration::from_secs(10 * 60);
/// ASSUMPTION: the pause after the first crash; each further one is four times as long.
pub const FIRST_PAUSE: Duration = Duration::from_secs(1);
/// ASSUMPTION: how long `b42d` has to end after SIGTERM before it is killed.
const STOP_GRACE: Duration = Duration::from_secs(10);

/// ASSUMPTION: how long `b42d` has to end by itself after its supervisor is gone, before the
/// [`backstop`] kills it.
const ORPHAN_GRACE: Duration = Duration::from_secs(3);

/// A process that kills `pid` when the supervisor dies without stopping it, also by SIGKILL:
/// only the supervisor holds the other end of its input, which then closes. Dropping it ends
/// it, so drop it as soon as `pid` has been waited for. It has its own process group, so that
/// the pane's signals do not end it first.
fn backstop(pid: u32) -> std::io::Result<Child> {
    Command::new("/bin/sh")
        .args(["-c", r#"read -r _; sleep "$1"; kill -KILL "$2""#, "sh"])
        .args([ORPHAN_GRACE.as_secs().to_string(), pid.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
}

/// `current/b42d` resolved, else the `b42d` next to this binary.
fn b42d(home: &Path) -> Result<PathBuf> {
    if let Ok(path) = std::fs::canonicalize(release::current(home).join("b42d")) {
        return Ok(path);
    }
    let exe = std::env::current_exe()?;
    Ok(exe.with_file_name("b42d"))
}

/// A line for the pane, which may be gone already.
fn say(line: &str) {
    let _ = writeln!(std::io::stderr(), "b42 supervise: {line}");
}

/// What ends the supervisor: a signal, or the end of the cargo test it works for.
struct Stop {
    signals: [Signal; 3],
    test: Option<u32>,
}

impl Stop {
    async fn asked(&mut self) {
        let [a, b, c] = &mut self.signals;
        tokio::select! {
            _ = a.recv() => {},
            _ = b.recv() => {},
            _ = c.recv() => {},
            _ = gone(self.test) => {},
        }
    }
}

/// Returns when the test binary `test` is gone (bug #380); never without one.
async fn gone(test: Option<u32>) {
    let Some(pid) = test else {
        return std::future::pending().await;
    };
    while test_parent::runs(pid) {
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

pub async fn command() -> Result<i32> {
    let home = b42_herdr::home_dir();
    std::fs::create_dir_all(&home)?;
    let mut stop = Stop {
        signals: [
            signal(SignalKind::terminate())?,
            signal(SignalKind::interrupt())?,
            signal(SignalKind::hangup())?,
        ],
        test: test_parent::find(),
    };
    let log = home.join("daemon.log");
    std::fs::File::create(&log)?;
    if let Err(e) = observer::start() {
        say(&format!("cannot start the observer: {e:#}"));
    }
    let mut crashes: Vec<Instant> = Vec::new();
    loop {
        let path = b42d(&home)?;
        let mut command = Command::new(&path);
        // The daemon pane's herdr variables end here: an agent CLI that b42d starts would
        // report its session for this pane, and herdr would resume it there (bug #242).
        for v in b42_herdr::HERDR_VARS {
            command.env_remove(v);
        }
        let mut child = command
            .env("B42_SUPERVISED", std::process::id().to_string())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("cannot start {}", path.display()))?;
        let watch = child.id().map(backstop).transpose();
        if let Err(e) = &watch {
            say(&format!("b42d may outlive a killed supervisor: {e}"));
        }
        // b42d's errors go to the pane and, for a deploy that failed, to a file.
        let stderr = child.stderr.take().context("no stderr")?;
        let mut file = std::fs::OpenOptions::new().append(true).open(&log)?;
        let copy = tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = writeln!(std::io::stderr(), "{line}");
                let _ = writeln!(file, "{line}");
            }
        });
        let status = tokio::select! {
            status = child.wait() => status?,
            _ = stop.asked() => {
                if let Some(pid) = child.id() {
                    let _ = Command::new("kill").arg(pid.to_string()).status().await;
                }
                if tokio::time::timeout(STOP_GRACE, child.wait()).await.is_err() {
                    child.kill().await?;
                }
                return Ok(0);
            }
        };
        drop(watch);
        // A process b42d started may still hold the pipe: do not wait for it.
        let _ = tokio::time::timeout(Duration::from_secs(1), copy).await;
        if status.success() {
            return Ok(0);
        }
        crashes.retain(|t| t.elapsed() < CRASH_WINDOW);
        crashes.push(Instant::now());
        if crashes.len() >= MAX_CRASHES {
            say(&format!(
                "b42d crashed {} times within {} minutes, the last with {status}; not started \
                 again. Its errors are above and in {}. `b42 down` and `b42 up` start it again.",
                crashes.len(),
                CRASH_WINDOW.as_secs() / 60,
                log.display()
            ));
            // It stays in the pane until it is told to end (ADR-0023).
            stop.asked().await;
            return Ok(1);
        }
        let pause = FIRST_PAUSE * 4u32.pow(crashes.len() as u32 - 1);
        say(&format!(
            "b42d ended with {status}; starting it again in {} s",
            pause.as_secs()
        ));
        tokio::select! {
            _ = tokio::time::sleep(pause) => {}
            _ = stop.asked() => return Ok(0),
        }
    }
}
