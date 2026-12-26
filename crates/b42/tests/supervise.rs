//! SYS-65: `b42 supervise` with fake `b42d` scripts in a temporary `B42_HOME`.

use b42::release;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

/// A home whose current release has `b42d` as its daemon; `$dir` in it is the home.
fn home(b42d: &str) -> tempfile::TempDir {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let from = tempfile::tempdir().unwrap();
    std::fs::write(from.path().join("b42"), "").unwrap();
    let text = format!("#!/bin/sh\ndir={}\n{b42d}\n", home.path().display());
    let daemon = from.path().join("b42d");
    std::fs::write(&daemon, text).unwrap();
    std::fs::set_permissions(&daemon, std::fs::Permissions::from_mode(0o755)).unwrap();
    release::install(home.path(), "abc", from.path()).unwrap();
    release::switch(home.path(), "abc").unwrap();
    home
}

fn supervise(home: &Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_b42"))
        .arg("supervise")
        .env("B42_HOME", home)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn starts(home: &Path) -> usize {
    std::fs::read_to_string(home.join("starts"))
        .unwrap_or_default()
        .lines()
        .count()
}

fn wait_for(what: impl Fn() -> bool) {
    let start = Instant::now();
    while !what() {
        assert!(start.elapsed() < Duration::from_secs(20), "timed out");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn text(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn sys65_after_three_crashes_it_stops_and_says_why() {
    let home = home("echo >>$dir/starts; echo 'cannot bind' >&2; exit 3");
    let at = Instant::now();
    let out = supervise(home.path()).wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(starts(home.path()), 3);
    // Pauses of 1 s and 4 s.
    assert!(at.elapsed() >= Duration::from_secs(5));
    let said = text(&out);
    assert!(
        said.contains("crashed 3 times") && said.contains("exit status: 3"),
        "{said}"
    );
    let log = std::fs::read_to_string(home.path().join("daemon.log")).unwrap();
    assert_eq!(log.matches("cannot bind").count(), 3);
}

#[test]
fn sys65_a_crash_is_restarted_and_a_clean_end_is_not() {
    let home = home("echo >>$dir/starts; [ $(wc -l <$dir/starts) -gt 1 ]");
    let out = supervise(home.path()).wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert_eq!(starts(home.path()), 2);
}

#[test]
fn sys65_a_signal_reaches_the_daemon_and_nothing_starts_again() {
    for signal in ["-TERM", "-INT", "-HUP"] {
        let home = home(
            "echo $$ >>$dir/starts; trap 'echo >$dir/stopped; exit 0' TERM\n\
             while :; do sleep 0.1; done",
        );
        let mut child = supervise(home.path());
        wait_for(|| starts(home.path()) == 1);
        let pid = child.id().to_string();
        assert!(
            Command::new("kill")
                .args([signal, &pid])
                .status()
                .unwrap()
                .success()
        );
        assert_eq!(child.wait().unwrap().code(), Some(0), "{signal}");
        assert!(home.path().join("stopped").exists(), "{signal}");
        assert_eq!(starts(home.path()), 1, "{signal}");
    }
}
