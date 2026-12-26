//! SYS-65: never two daemons, and none without its supervisor.

use b42_testdb::TestSchema;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn b42d(home: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_b42d"));
    c.env("B42_HOME", home)
        .current_dir(home)
        .env_remove("B42_CONFIG")
        .env_remove("B42_SELF_REPO")
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    c
}

#[test]
fn sys65_a_second_daemon_of_the_same_home_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let held = std::fs::File::create(home.path().join("daemon.lock")).unwrap();
    held.lock().unwrap();
    let out = b42d(home.path()).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && said.contains("another b42d"),
        "{said}"
    );
}

#[tokio::test]
async fn sys65_a_daemon_whose_supervisor_is_gone_stops() {
    let db = TestSchema::create("b42d").await;
    let home = tempfile::tempdir().unwrap();
    // Not our process id: this daemon's supervisor is not its parent any more.
    let mut child = b42d(home.path())
        .env("B42_DATABASE_URL", &db.url)
        .env("B42_SUPERVISED", "1")
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > Duration::from_secs(60) {
            child.kill().unwrap();
            panic!("the daemon did not stop");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert!(status.success());
}
