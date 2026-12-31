//! SYS-65: `b42 supervise` with fake `b42d` scripts in a temporary `B42_HOME`.

mod common;

use b42::release;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Arc, Mutex};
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
    command(home).spawn().unwrap()
}

fn command(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_b42"));
    command
        .arg("supervise")
        .env("B42_HOME", home)
        // No test of `b42 supervise` may reach the live database: a closed port, an absent item.
        .env("B42_DATABASE_URL", "postgres://x:x@127.0.0.1:1/none")
        .env("B42_DB_KEYCHAIN_ITEM", "bureau42-test-absent")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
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

/// A `b42 supervise` that does not end by itself: killed when the test ends.
struct Pane {
    child: Child,
    said: Arc<Mutex<String>>,
}

impl Pane {
    /// Reads the pane while the process runs.
    fn new(mut child: Child) -> Self {
        let said = Arc::new(Mutex::new(String::new()));
        let into = said.clone();
        let stderr = BufReader::new(child.stderr.take().unwrap());
        std::thread::spawn(move || {
            for line in stderr.lines().map_while(Result::ok) {
                let mut said = into.lock().unwrap();
                said.push_str(&line);
                said.push('\n');
            }
        });
        Pane { child, said }
    }

    fn said(&self) -> String {
        self.said.lock().unwrap().clone()
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Bug #198: a test that panics leaves nothing running, also not a `b42d` that ignores SIGTERM.
#[test]
fn bug198_a_failed_supervise_test_leaves_no_fake_daemon() {
    let home = home("trap '' TERM; echo >>$dir/starts; while :; do sleep 0.1; done");
    let failed = std::panic::catch_unwind(|| {
        let _pane = Pane::new(supervise(home.path()));
        wait_for(|| starts(home.path()) == 1);
        assert!(!common::under(home.path()).is_empty(), "no daemon seen");
        panic!("the test fails here");
    });
    let why = failed.unwrap_err();
    assert_eq!(why.downcast_ref(), Some(&"the test fails here"));
    common::assert_none_left(home.path());
}

/// Bug #380: a killed test binary runs no `Drop`.
#[test]
fn bug380_a_killed_supervise_test_leaves_nothing_running() {
    if let Some(home) = common::helper_home() {
        let pane = Pane::new(supervise(&home));
        common::stay(&home, pane.child.id());
    }
    let home = home("echo >>$dir/starts; while :; do sleep 0.1; done");
    common::assert_ends_with_its_test(
        "bug380_a_killed_supervise_test_leaves_nothing_running",
        home.path(),
    );
}

#[test]
fn sys65_after_three_crashes_it_stops_and_says_why() {
    let at = Instant::now();
    let mut panes = ["-TERM", "-INT", "-HUP"].map(|signal| {
        let home = home("echo >>$dir/starts; echo 'cannot bind' >&2; exit 3");
        let pane = Pane::new(supervise(home.path()));
        (signal, home, pane)
    });
    for (_, _, pane) in &panes {
        wait_for(|| pane.said().contains("crashed 3 times"));
    }
    // Pauses of 1 s and 4 s.
    assert!(at.elapsed() >= Duration::from_secs(5));

    // Longer than a third pause would be (16 s): no fourth start, and it keeps running.
    std::thread::sleep(Duration::from_secs(17));
    for (signal, home, pane) in &mut panes {
        assert_eq!(pane.child.try_wait().unwrap(), None, "{signal}");
        assert_eq!(starts(home.path()), 3, "{signal}");
        let said = pane.said();
        assert!(said.contains("exit status: 3"), "{said}");
        let log = std::fs::read_to_string(home.path().join("daemon.log")).unwrap();
        assert_eq!(log.matches("cannot bind").count(), 3, "{log}");
    }

    for (signal, home, pane) in &mut panes {
        let pid = pane.child.id().to_string();
        assert!(
            Command::new("kill")
                .args([*signal, &pid])
                .status()
                .unwrap()
                .success()
        );
        let asked = Instant::now();
        let status = loop {
            if let Some(status) = pane.child.try_wait().unwrap() {
                break status;
            }
            assert!(asked.elapsed() < Duration::from_secs(20), "{signal}");
            std::thread::sleep(Duration::from_millis(50));
        };
        assert_eq!(status.code(), Some(1), "{signal}");
        assert_eq!(starts(home.path()), 3, "{signal}");
    }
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

/// Bug #242: `b42d`, and so the agent CLIs it starts, must not take the daemon pane for theirs.
#[test]
fn bug242_the_daemon_is_started_without_the_herdr_variables_of_its_pane() {
    let home = home("env >$dir/env");
    let mut command = command(home.path());
    for v in b42_herdr::HERDR_VARS {
        command.env(v, "from-the-pane");
    }
    let out = command.spawn().unwrap().wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let env = std::fs::read_to_string(home.path().join("env")).unwrap();
    assert!(env.contains("B42_SUPERVISED="), "{env}");
    for v in b42_herdr::HERDR_VARS {
        assert!(!env.contains(&format!("{v}=")), "{v}: {env}");
    }
}
