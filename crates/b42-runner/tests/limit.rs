//! Bug #154: a `git` clone that does not end is killed at its limit.
//!
//! The short limit comes from `B42_GIT_TIMEOUT_S`, so this file compiles before
//! there is a limit at all. It has one test: it changes `PATH`.

use b42_runner::workspace;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How long the test waits for a clone whose limit is 2 s.
const DEADLINE: Duration = Duration::from_secs(20);

/// A `git` that makes part of a clone, starts a child and waits for it.
const FAKE_GIT: &str = "#!/bin/sh
for dest; do :; done
mkdir -p \"$dest/.git\"
echo partial > \"$dest/.git/HEAD\"
sleep 60 &
echo \"$$ $!\" > \"$0.pids\"
wait
";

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
fn left_over(pids: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(pids).expect("the fake git did not run");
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

#[test]
fn bug154_a_hung_clone_is_killed_and_leaves_no_half_made_clone() {
    let d = tempfile::tempdir().unwrap();
    let bin = d.path().join("git");
    std::fs::write(&bin, FAKE_GIT).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var("PATH").unwrap();
    // SAFETY: the only test of this file, and it has started no thread yet.
    unsafe {
        std::env::set_var("PATH", format!("{}:{path}", d.path().display()));
        std::env::set_var("B42_GIT_TIMEOUT_S", "2");
    }

    let dest = d.path().join("work");
    let (send, receive) = mpsc::channel();
    let into = dest.clone();
    std::thread::spawn(move || {
        send.send(workspace::prepare("file:///no/such/remote", "main", &into))
    });
    let result = receive.recv_timeout(DEADLINE).ok();
    let left = left_over(&d.path().join("git.pids"));

    let error = result
        .expect("the clone did not return: it has no time limit")
        .expect_err("a killed clone fails");
    let error = format!("{error:#}");
    assert!(error.contains("clone"), "no command in: {error}");
    assert!(error.contains("limit"), "no limit in: {error}");
    assert!(left.is_empty(), "still running: {left:?}");
    // git clones into a missing or an empty directory only.
    let entries = std::fs::read_dir(&dest).map_or(0, |e| e.count());
    assert_eq!(
        entries,
        0,
        "a half-made clone is left in {}",
        dest.display()
    );
}
