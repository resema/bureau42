//! Bug #198: no process of a temporary `B42_HOME` may outlive the test that started it.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// The processes whose command line names something under `home`, as `(pid, command line)`.
pub fn under(home: &Path) -> Vec<(String, String)> {
    let out = Command::new("ps")
        .args(["-A", "-ww", "-o", "pid=,args="])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let dir = format!("{}/", home.display());
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|line| line.contains(&dir))
        .filter_map(|line| line.trim().split_once(' '))
        .map(|(pid, args)| (pid.to_owned(), args.to_owned()))
        .collect()
}

/// Fails if a process under `home` is still there a moment after the test's cleanup. It kills
/// what it found before it fails, so that a red run leaves nothing behind either.
pub fn assert_none_left(home: &Path) {
    let start = Instant::now();
    let mut left = under(home);
    while !left.is_empty() && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(50));
        left = under(home);
    }
    for (pid, _) in &left {
        let _ = Command::new("kill").args(["-KILL", pid]).status();
    }
    assert!(left.is_empty(), "still running after the test: {left:?}");
}
