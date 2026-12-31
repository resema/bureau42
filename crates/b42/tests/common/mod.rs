//! Bug #198: no process of a temporary `B42_HOME` may outlive the test that started it.
//! Bug #380: not even when the test binary is killed, so that no `Drop` runs.

// Not every test binary that has this module uses all of it.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Set in the helper process of [`assert_ends_with_its_test`]: the home it works in.
const HELPER_HOME: &str = "B42_TEST_HELPER_HOME";
/// Where the helper notes the pid of its `b42 supervise`, in that home.
const SUPERVISOR: &str = "supervisor.pid";

/// In the helper process: the home to start `b42 supervise` in.
pub fn helper_home() -> Option<PathBuf> {
    std::env::var_os(HELPER_HOME).map(PathBuf::from)
}

/// For the helper: notes its `b42 supervise`, then stays until it is killed.
pub fn stay(home: &Path, supervisor: u32) -> ! {
    let new = home.join("supervisor.new");
    std::fs::write(&new, supervisor.to_string()).unwrap();
    std::fs::rename(new, home.join(SUPERVISOR)).unwrap();
    // Not for good: the outer test kills the helper long before.
    std::thread::sleep(Duration::from_secs(60));
    panic!("the helper was not killed");
}

/// The test binary, killed when dropped.
struct Helper(Child);

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Whether `pid` runs; a zombie does not.
fn runs(pid: &str) -> bool {
    let out = Command::new("ps")
        .args(["-o", "stat=", "-p", pid])
        .output()
        .unwrap();
    let state = String::from_utf8_lossy(&out.stdout);
    !state.trim().is_empty() && !state.trim().starts_with('Z')
}

/// Runs the test `test` again as a helper process, which starts `b42 supervise` in `home` and
/// [`stay`]s. Kills the helper with SIGKILL once `b42d` runs, and fails if the supervisor or a
/// process under `home` is still there a few seconds later. It kills what it found before it
/// fails.
pub fn assert_ends_with_its_test(test: &str, home: &Path) {
    let mut helper = Helper(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test, "--nocapture"])
            .env(HELPER_HOME, home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let start = Instant::now();
    while !home.join(SUPERVISOR).exists() || under(home).is_empty() {
        assert_eq!(helper.0.try_wait().unwrap(), None, "the helper ended");
        assert!(start.elapsed() < Duration::from_secs(20), "no daemon seen");
        std::thread::sleep(Duration::from_millis(50));
    }
    let supervisor = std::fs::read_to_string(home.join(SUPERVISOR)).unwrap();
    assert!(runs(&supervisor), "no supervisor seen");

    // SIGKILL.
    drop(helper);
    let killed = Instant::now();
    while (runs(&supervisor) || !under(home).is_empty())
        && killed.elapsed() < Duration::from_secs(10)
    {
        std::thread::sleep(Duration::from_millis(50));
    }
    let supervised = runs(&supervisor);
    let left = under(home);
    // The supervisor first, so that it does not start `b42d` again.
    if supervised {
        let _ = Command::new("kill").args(["-KILL", &supervisor]).status();
    }
    for (pid, _) in &left {
        let _ = Command::new("kill").args(["-KILL", pid]).status();
    }
    assert!(
        !supervised && left.is_empty(),
        "still running after the test binary was killed: b42 supervise: {supervised}, {left:?}"
    );
}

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
