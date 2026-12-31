//! The observer inside `b42 supervise` (SYS-77, ADR-0023): the built binary with a fake `b42d`,
//! a fake `herdr`, a fake `security` and a private test schema. It never reaches a live
//! database. The observer's minute is [`EVERY`] here (`$B42_OBSERVER_EVERY_S`); a unit test
//! holds the production default.

mod common;

use b42::release;
use sqlx::PgPool;
use std::os::unix::net::UnixDatagram;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The time from one pass of the observer to the next.
const EVERY: Duration = Duration::from_secs(3);
/// Enough for one more pass of the observer, with room for a slow host.
const PASS: Duration = Duration::from_secs(15);
/// What "at once" means: far below `STOP_GRACE` and the pauses of the hanging fakes.
const AT_ONCE: Duration = Duration::from_secs(5);

/// A daemon that stays until it is told to end.
const STAYS: &str = "echo >>$dir/starts; echo 'fake b42d runs' >&2\n\
                     trap 'exit 0' TERM\n\
                     while :; do sleep 0.1; done";

const SIGN: &str = "observer: alive at";
const UNREADABLE: &str = "observer: cannot read the database";

fn script(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, format!("#!/bin/sh\n{text}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A home whose current release has `b42d` as its daemon (`$dir` in it is the home), with a
/// running herdr (its socket is there) whose `herdr` notes each call in `toasts`.
fn home(b42d: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().display().to_string();
    let from = tempfile::tempdir().unwrap();
    std::fs::write(from.path().join("b42"), "").unwrap();
    script(&from.path().join("b42d"), &format!("dir={dir}\n{b42d}"));
    release::install(home.path(), "abc", from.path()).unwrap();
    release::switch(home.path(), "abc").unwrap();

    std::fs::create_dir_all(home.path().join("bin")).unwrap();
    script(
        &home.path().join("bin/herdr"),
        &format!("echo \"$*\" >>{dir}/toasts"),
    );
    std::fs::create_dir_all(home.path().join("herdr/herdr")).unwrap();
    std::fs::write(home.path().join("herdr/herdr/herdr.sock"), "").unwrap();
    home
}

fn read(home: &Path, file: &str) -> String {
    std::fs::read_to_string(home.join(file)).unwrap_or_default()
}

fn starts(home: &Path) -> usize {
    read(home, "starts").lines().count()
}

/// `b42 supervise` in `home`, on the database `url`; without one the password comes from the
/// fake `security` of the home, and the port is closed.
fn command(home: &Path, url: Option<&str>) -> Command {
    let path = std::env::var("PATH").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_b42"));
    command
        .arg("supervise")
        .env("B42_HOME", home)
        .env("B42_CONFIG", home.join("no-config.toml"))
        .env("PATH", format!("{}:{path}", home.join("bin").display()))
        .env("B42_DB_KEYCHAIN_ITEM", "bureau42-test-absent")
        .env("B42_DB_PORT", "1")
        .env("B42_OBSERVER_EVERY_S", EVERY.as_secs().to_string())
        .stdin(Stdio::null());
    match url {
        Some(url) => command.env("B42_DATABASE_URL", url),
        None => command.env_remove("B42_DATABASE_URL"),
    };
    command
}

/// A running `b42 supervise`, killed when the test ends. Its pane (stdout and stderr) is a
/// datagram socket, so that each `write` call is seen as one message.
struct Pane {
    child: Child,
    writes: Arc<Mutex<Vec<(Duration, String)>>>,
}

impl Pane {
    fn new(home: &Path, url: Option<&str>) -> Pane {
        let (ours, theirs) = UnixDatagram::pair().unwrap();
        let out = std::os::fd::OwnedFd::from(theirs.try_clone().unwrap());
        let err = std::os::fd::OwnedFd::from(theirs);
        let writes = Arc::new(Mutex::new(Vec::new()));
        let into = writes.clone();
        let started = Instant::now();
        std::thread::spawn(move || {
            let mut buf = vec![0; 64 * 1024];
            while let Ok(n) = ours.recv(&mut buf) {
                let text = String::from_utf8_lossy(&buf[..n]).into_owned();
                into.lock().unwrap().push((started.elapsed(), text));
            }
        });
        let child = command(home, url)
            .stdout(Stdio::from(out))
            .stderr(Stdio::from(err))
            .spawn()
            .unwrap();
        Pane { child, writes }
    }

    fn said(&self) -> String {
        let writes = self.writes.lock().unwrap();
        writes.iter().map(|(_, text)| text.as_str()).collect()
    }

    /// The writes that hold `what`, each checked to be exactly one whole line.
    fn lines(&self, what: &str) -> Vec<(Duration, String)> {
        let writes = self.writes.lock().unwrap();
        let found: Vec<(Duration, String)> = writes
            .iter()
            .filter(|(_, text)| text.contains(what))
            .cloned()
            .collect();
        for (_, text) in &found {
            assert!(
                text.ends_with('\n') && text.matches('\n').count() == 1,
                "not one line written in one call: {text:?}"
            );
        }
        found
    }

    /// Wait until the pane has `n` lines with `what`; returns when each was written.
    async fn wait_lines(&self, what: &str, n: usize, within: Duration) -> Vec<Duration> {
        let what_for = format!("{n} pane lines with {what:?}");
        wait_for(&what_for, within, async || {
            self.said().matches(what).count() >= n
        })
        .await
        .unwrap_or_else(|e| panic!("{e}; the pane says:\n{}", self.said()));
        // The rest of a line that was written in pieces would be there by now.
        tokio::time::sleep(Duration::from_millis(200)).await;
        let lines = self.lines(what);
        assert!(lines.len() >= n, "{what_for}:\n{}", self.said());
        lines.into_iter().map(|(at, _)| at).collect()
    }

    fn signal(&self, signal: &str) {
        let pid = self.child.id().to_string();
        let status = Command::new("kill").args([signal, &pid]).status().unwrap();
        assert!(status.success());
    }

    /// Wait for it to end by itself within [`AT_ONCE`]; returns its exit code.
    async fn ends(&mut self) -> Option<i32> {
        ends(&mut self.child).await
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        // SIGTERM first, so that the fake `b42d` ends with it.
        if let Ok(None) = self.child.try_wait() {
            let pid = self.child.id().to_string();
            let _ = Command::new("kill").arg(pid).status();
            for _ in 0..40 {
                if !matches!(self.child.try_wait(), Ok(None)) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

async fn ends(child: &mut Child) -> Option<i32> {
    let asked = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status.code();
        }
        assert!(asked.elapsed() < AT_ONCE, "it did not end at once");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn wait_for(
    what: &str,
    within: Duration,
    done: impl AsyncFn() -> bool,
) -> Result<(), String> {
    let start = Instant::now();
    while !done().await {
        if start.elapsed() >= within {
            return Err(format!("timed out waiting for {what}"));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Ok(())
}

/// A private, migrated schema.
struct Db {
    pool: PgPool,
    schema: b42_testdb::TestSchema,
}

impl Db {
    async fn new() -> Db {
        let schema = b42_testdb::TestSchema::create("supervised").await;
        let pool = b42_store::connect(&schema.url).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
        Db { pool, schema }
    }

    async fn exec(&self, sql: &str) {
        sqlx::raw_sql(sql).execute(&self.pool).await.unwrap();
    }

    async fn count(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    /// The daemon runs: a heartbeat now and every few seconds from now on.
    async fn beating(&self) {
        b42_store::heartbeat::beat(&self.pool).await.unwrap();
        let pool = self.pool.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(10)).await;
                let _ = b42_store::heartbeat::beat(&pool).await;
            }
        });
    }

    /// The daemon has said nothing for 4 minutes.
    async fn silent(&self) {
        b42_store::heartbeat::beat(&self.pool).await.unwrap();
        self.exec("update daemon_heartbeat set at = now() - interval '4 minutes'")
            .await;
    }

    /// The observer's items.
    async fn raised(&self) -> i64 {
        self.count("select count(*) from inbox_items where kind = 'stuck'")
            .await
    }

    /// The observer's open items about the daemon that offer only `ok`.
    async fn open_about_daemon(&self) -> i64 {
        self.count(
            "select count(*) from inbox_items where kind = 'stuck' and subject = 'daemon' \
             and answer is null and options = '{ok}'",
        )
        .await
    }

    /// The observer's items it closed as cleared.
    async fn closed(&self) -> i64 {
        self.count("select count(*) from inbox_items where kind = 'stuck' and answer = 'cleared'")
            .await
    }
}

/// `daemon.log` holds the daemon's own words and none of the observer's.
fn assert_log_without_observer(home: &Path, own: &str) {
    let log = read(home, "daemon.log");
    assert!(log.contains(own), "{log:?}");
    for word in ["observer", "no heartbeat", "cleared", "item unanswered"] {
        assert!(!log.contains(word), "{word:?} in daemon.log: {log}");
    }
}

/// Bug #198: the pane's cleanup also ends a `b42d` that ignores SIGTERM.
#[tokio::test]
async fn bug198_an_observer_pane_leaves_no_fake_daemon() {
    let home = home("trap '' TERM; echo >>$dir/starts; while :; do sleep 0.1; done");
    let pane = Pane::new(home.path(), Some("postgres://x:x@127.0.0.1:1/none"));
    wait_for("the first start", AT_ONCE, async || {
        starts(home.path()) == 1
    })
    .await
    .unwrap();
    assert!(!common::under(home.path()).is_empty(), "no daemon seen");

    drop(pane);
    common::assert_none_left(home.path());
}

/// Bug #380: a killed test binary runs no `Drop`.
#[test]
fn bug380_a_killed_observer_test_leaves_nothing_running() {
    if let Some(home) = common::helper_home() {
        let pane = Pane::new(&home, Some("postgres://x:x@127.0.0.1:1/none"));
        common::stay(&home, pane.child.id());
    }
    let home = home(STAYS);
    common::assert_ends_with_its_test(
        "bug380_a_killed_observer_test_leaves_nothing_running",
        home.path(),
    );
}

#[tokio::test]
async fn scenario_the_observer_shows_that_it_is_alive() {
    let db = Db::new().await;
    db.beating().await;
    let home = home(STAYS);
    let mut pane = Pane::new(home.path(), Some(&db.schema.url));

    let first = pane.wait_lines(SIGN, 1, PASS).await[0];
    assert!(
        first >= EVERY,
        "the first pass is after one interval, not after {first:?}"
    );
    let signs = pane.wait_lines(SIGN, 2, PASS).await;
    let between = signs[1] - signs[0];
    assert!(
        between >= EVERY - Duration::from_secs(1) && between <= 2 * EVERY - Duration::from_secs(1),
        "one pass an interval, not after {between:?}"
    );
    for (_, line) in pane.lines(SIGN) {
        assert!(line.contains("stuck: 0"), "{line:?}");
    }
    assert_eq!(db.raised().await, 0);
    assert_log_without_observer(home.path(), "fake b42d runs");

    // A signal still ends it at once.
    pane.signal("-TERM");
    assert_eq!(pane.ends().await, Some(0), "{}", pane.said());
}

#[tokio::test]
async fn scenario_a_hanging_daemon() {
    let db = Db::new().await;
    db.silent().await;
    let home = home(STAYS);
    let pane = Pane::new(home.path(), Some(&db.schema.url));

    pane.wait_lines("daemon: no heartbeat since", 1, PASS).await;
    pane.wait_lines(SIGN, 1, AT_ONCE).await;
    assert_eq!(db.open_about_daemon().await, 1);
    assert_eq!(db.raised().await, 1);
    // The herdr toast.
    let toasts = read(home.path(), "toasts");
    assert_eq!(toasts.matches("notification show").count(), 1, "{toasts:?}");
    assert!(toasts.contains("daemon"), "{toasts:?}");
    assert_log_without_observer(home.path(), "fake b42d runs");
}

#[tokio::test]
async fn scenario_the_daemon_comes_back() {
    let db = Db::new().await;
    db.silent().await;
    let home = home(STAYS);
    let pane = Pane::new(home.path(), Some(&db.schema.url));
    pane.wait_lines("daemon: no heartbeat since", 1, PASS).await;
    pane.wait_lines(SIGN, 1, AT_ONCE).await;
    assert_eq!(db.open_about_daemon().await, 1);

    db.beating().await;
    pane.wait_lines("daemon: cleared", 1, PASS).await;
    assert_eq!(db.closed().await, 1);
    assert_eq!(db.raised().await, 1);
    assert_log_without_observer(home.path(), "fake b42d runs");
}

#[tokio::test]
async fn scenario_a_daemon_that_keeps_crashing() {
    let db = Db::new().await;
    let home = home("echo >>$dir/starts; echo 'cannot bind' >&2; exit 3");
    let mut pane = Pane::new(home.path(), Some(&db.schema.url));
    wait_for("the give-up", Duration::from_secs(30), async || {
        pane.said().contains("crashed 3 times")
    })
    .await
    .unwrap();

    // The observer goes on after the give-up.
    pane.wait_lines("daemon: no heartbeat yet", 1, PASS).await;
    pane.wait_lines(SIGN, 1, AT_ONCE).await;
    assert_eq!(db.open_about_daemon().await, 1);
    assert_eq!(starts(home.path()), 3);
    assert_log_without_observer(home.path(), "cannot bind");

    pane.signal("-TERM");
    assert_eq!(pane.ends().await, Some(1), "{}", pane.said());
}

#[tokio::test]
async fn scenario_a_waiting_question_raises_no_second_item() {
    let db = Db::new().await;
    db.beating().await;
    db.exec(
        "insert into inbox_items (kind, subject, title, options, created_at) \
         values ('question', 'demo#99', 't', '{ok}', \
                 now() - interval '10 minutes' + interval '3 seconds')",
    )
    .await;
    let home = home(STAYS);
    let pane = Pane::new(home.path(), Some(&db.schema.url));

    // Two passes: the item is shown once, by the pass that found it.
    pane.wait_lines(SIGN, 1, PASS).await;
    pane.wait_lines(SIGN, 2, PASS).await;
    let lines = pane.lines("demo#99");
    assert_eq!(lines.len(), 1, "{}", pane.said());
    assert!(lines[0].1.contains("item unanswered"), "{lines:?}");
    assert_eq!(db.raised().await, 0);
    assert_eq!(read(home.path(), "toasts"), "");
    assert_log_without_observer(home.path(), "fake b42d runs");
}

#[tokio::test]
async fn scenario_the_observer_cannot_read_the_database() {
    let db = Db::new().await;
    db.silent().await;
    let home = home(STAYS);
    let pane = Pane::new(home.path(), Some(&db.schema.url));
    pane.wait_lines("daemon: no heartbeat since", 1, PASS).await;
    pane.wait_lines(SIGN, 1, AT_ONCE).await;

    // The next look fails.
    db.exec("alter table daemon_heartbeat rename to gone").await;
    pane.wait_lines(UNREADABLE, 1, PASS).await;
    assert!(!pane.said().contains("cleared"), "{}", pane.said());
    assert_eq!(db.open_about_daemon().await, 1);
    assert_log_without_observer(home.path(), "fake b42d runs");
}

/// A `security` that says it was asked and then does not answer for a long while.
fn hanging_keychain(home: &Path) {
    script(
        &home.join("bin/security"),
        &format!("echo >>{}/keychain\nexec sleep 40", home.display()),
    );
}

async fn keychain_asked(home: &Path) {
    wait_for("the Keychain read of a pass", PASS, async || {
        home.join("keychain").exists()
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn a_slow_keychain_read_never_delays_restarting_or_stopping_b42d() {
    // The first run crashes when `crash` appears; the second stays.
    let home = home(
        "echo >>$dir/starts\n\
         trap 'echo >$dir/stopped; exit 0' TERM\n\
         while [ $(wc -l <$dir/starts) -gt 1 ] || [ ! -e $dir/crash ]; do sleep 0.1; done\n\
         exit 3",
    );
    hanging_keychain(home.path());
    let mut pane = Pane::new(home.path(), None);
    wait_for("the first start", AT_ONCE, async || {
        starts(home.path()) == 1
    })
    .await
    .unwrap();
    keychain_asked(home.path()).await;

    std::fs::write(home.path().join("crash"), "").unwrap();
    wait_for("the restart", AT_ONCE, async || starts(home.path()) == 2)
        .await
        .unwrap();
    // Let the second run set its trap.
    tokio::time::sleep(Duration::from_millis(500)).await;

    pane.signal("-TERM");
    assert_eq!(pane.ends().await, Some(0), "{}", pane.said());
    assert!(home.path().join("stopped").exists());
}

#[tokio::test]
async fn the_observer_ends_when_b42d_ends_with_success() {
    let home = home(
        "echo >>$dir/starts\n\
         while [ ! -e $dir/done ]; do sleep 0.1; done",
    );
    hanging_keychain(home.path());
    let mut pane = Pane::new(home.path(), None);
    keychain_asked(home.path()).await;

    std::fs::write(home.path().join("done"), "").unwrap();
    assert_eq!(pane.ends().await, Some(0), "{}", pane.said());
    assert_eq!(starts(home.path()), 1);
}

#[tokio::test]
async fn writing_to_a_closed_pane_does_not_fail() {
    let db = Db::new().await;
    db.silent().await;
    let home = home(STAYS);
    let mut child = command(home.path(), Some(&db.schema.url))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The pane is gone before the first line.
    drop(child.stdout.take());
    drop(child.stderr.take());
    let mut pane = Pane {
        child,
        writes: Arc::default(),
    };

    wait_for("the first pass", PASS, async || db.raised().await == 1)
        .await
        .unwrap();
    // It wrote its lines to nobody and still looks again.
    db.beating().await;
    wait_for("the second pass", PASS, async || db.closed().await == 1)
        .await
        .unwrap();
    assert_eq!(pane.child.try_wait().unwrap(), None);
    assert_log_without_observer(home.path(), "");

    pane.signal("-TERM");
    assert_eq!(pane.ends().await, Some(0));
}
