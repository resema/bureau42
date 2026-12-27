//! Bug #154: a `gh` call that does not end is killed at its limit.
//!
//! The short limit comes from `B42_GH_TIMEOUT_S`, so this file compiles before
//! there is a limit at all.

use b42_gh::{Gh, GhError};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Once, mpsc};
use std::time::{Duration, Instant};

/// How long a test waits for a call whose limit is 2 s.
const DEADLINE: Duration = Duration::from_secs(20);

/// Set once, before either test starts a process.
fn short_limit() {
    static SET: Once = Once::new();
    // SAFETY: every test of this file calls this first, so none of them reads
    // the environment while it is written.
    SET.call_once(|| unsafe { std::env::set_var("B42_GH_TIMEOUT_S", "2") });
}

/// A `gh` that starts a child and waits for it; both pids go to `gh.pids`.
fn hanging() -> (tempfile::TempDir, Gh, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let bin = d.path().join("gh");
    std::fs::write(
        &bin,
        "#!/bin/sh\nsleep 60 &\necho \"$$ $!\" > \"$0.pids\"\nwait\n",
    )
    .unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let gh = Gh::with_bin(bin.display().to_string());
    let pids = d.path().join("gh.pids");
    (d, gh, pids)
}

/// A zombie is gone too: it only waits to be reaped.
fn alive(pid: &str) -> bool {
    let out = Command::new("ps")
        .args(["-o", "stat=", "-p", pid])
        .output()
        .expect("cannot run ps");
    let stat = String::from_utf8_lossy(&out.stdout);
    !stat.trim().is_empty() && !stat.trim().starts_with('Z')
}

/// The processes of the fake still running after a grace time; they are killed
/// so that a failing test leaves nothing behind.
fn left_over(pids: &PathBuf) -> Vec<String> {
    let text = std::fs::read_to_string(pids).expect("the fake gh did not run");
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let left: Vec<String> = text
            .split_whitespace()
            .filter(|p| alive(p))
            .map(String::from)
            .collect();
        if left.is_empty() || Instant::now() > end {
            for p in &left {
                let _ = Command::new("kill").args(["-9", p]).status();
            }
            return left;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn check(result: Option<Result<String, GhError>>, pids: &PathBuf) {
    let left = left_over(pids);
    let error = result
        .expect("the call did not return: it has no time limit")
        .expect_err("a killed call fails")
        .to_string();
    assert!(error.contains("api repos/o/r"), "no command in: {error}");
    assert!(error.contains("limit"), "no limit in: {error}");
    assert!(left.is_empty(), "still running: {left:?}");
}

fn args() -> Vec<String> {
    ["api", "repos/o/r"].map(String::from).into()
}

#[tokio::test]
async fn bug154_a_hung_gh_call_is_killed_with_its_children() {
    short_limit();
    let (_d, gh, pids) = hanging();
    let result = tokio::time::timeout(DEADLINE, gh.output(&args())).await;
    check(result.ok(), &pids);
}

#[test]
fn bug154_a_hung_blocking_gh_call_is_killed_with_its_children() {
    short_limit();
    let (_d, gh, pids) = hanging();
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || send.send(gh.output_blocking(&args())));
    check(receive.recv_timeout(DEADLINE).ok(), &pids);
}
