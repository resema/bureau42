//! Acceptance tests of feature #141, "Show when the factory is stuck": one test per scenario
//! of its demo, named after it.
//!
//! The tests drive the built `b42` and `b42d` as the owner does: `b42 up`, `b42 stuck`,
//! `b42 down`, `kill`. Two things are stand-ins, both owned by the test. `herdr` is a small
//! script that runs what `b42 up` types into the daemon pane and keeps that pane's output.
//! "The owner stops the database" cuts the test's own TCP proxy, not the shared Postgres.
//! Time runs 20 times as fast as for the owner: the observer's minute is [`EVERY`] and the
//! daemon's two minutes of silence are [`SILENT`], set in the environment of every `b42`. The
//! defaults are the production ones; unit tests hold them.

use b42_testdb::TestSchema;
use sqlx::PgPool;
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SEC: Duration = Duration::from_secs(1);
/// A minute of a scenario: the time from one look of the observer to the next.
const EVERY: Duration = Duration::from_secs(3);
/// The age of a heartbeat at which the daemon is stuck: two minutes of a scenario.
const SILENT: Duration = Duration::from_secs(6);

/// A real minute, for ages that are moved back in the database.
const MIN: Duration = Duration::from_secs(60);

/// `herdr` as far as `b42 up` and `b42 down` need it: one pane, whose output is `pane.log`.
const FAKE_HERDR: &str = r#"#!/bin/sh
dir="$XDG_CONFIG_HOME/herdr"
case "$1 $2" in
"server ")
    mkdir -p "$dir"
    : >"$dir/herdr.sock"
    while [ -e "$dir/herdr.sock" ]; do
        if [ -f "$dir/run" ]; then
            cmd=$(cat "$dir/run")
            rm "$dir/run"
            sh -c "exec $cmd" >>"$dir/pane.log" 2>&1 &
            echo $! >"$dir/pane.pid"
        fi
        sleep 0.1
    done
    ;;
"server stop")
    kill -HUP "$(cat "$dir/pane.pid")"
    rm -f "$dir/herdr.sock"
    ;;
"workspace list") echo '{"result":{"workspaces":[]}}' ;;
"workspace create") echo '{"result":{"root_pane":{"pane_id":"p1"}}}' ;;
"pane run")
    printf '%s' "$4" >"$dir/run.tmp"
    mv "$dir/run.tmp" "$dir/run"
    ;;
"plugin link" | "pane rename" | "notification show") ;;
*) exit 1 ;;
esac
"#;

/// The `b42` of this build, in the profile folder above the test binary.
fn binary() -> PathBuf {
    let exe = std::env::current_exe().expect("the path of the test binary");
    exe.ancestors()
        .map(|dir| dir.join("b42"))
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("no b42 above {exe:?}: run `cargo build --workspace`"))
}

fn signal(name: &str, pid: u32) {
    let _ = Command::new("kill").args([name, &pid.to_string()]).status();
}

/// The running processes called `name` whose parent is `parent`.
fn children(parent: u32, name: &str) -> Vec<u32> {
    let mut found = vec![];
    for entry in std::fs::read_dir("/proc").expect("/proc").flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse().ok()) else {
            continue;
        };
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
            continue;
        };
        let Some((head, tail)) = stat.rsplit_once(") ") else {
            continue;
        };
        let mut fields = tail.split(' ');
        let state = fields.next().unwrap_or("");
        let ppid: Option<u32> = fields.next().and_then(|p| p.parse().ok());
        if state != "Z" && ppid == Some(parent) && head.ends_with(&format!("({name}")) {
            found.push(pid);
        }
    }
    found
}

/// The owner's machine of one scenario: a home of its own and a test database.
struct Owner {
    lines: Arc<Mutex<Vec<(Instant, String)>>>,
    watching: Arc<AtomicBool>,
    tmp: tempfile::TempDir,
    url: String,
    pool: PgPool,
    // Last, so that it is dropped after the processes are stopped. None in the helper of bug
    // #380, whose outer test holds the schema.
    _db: Option<TestSchema>,
}

impl Owner {
    /// A migrated database and a home; nothing runs yet.
    async fn new() -> Owner {
        let db = TestSchema::create("f141").await;
        Owner::on(db.url.clone(), Some(db)).await
    }

    /// [`Owner::new`] on the database `url`.
    async fn on(url: String, db: Option<TestSchema>) -> Owner {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(tmp.path().join("user")).unwrap();
        // The other tools the daemon may call do nothing here: no test reaches outside.
        for (name, script) in [
            ("herdr", FAKE_HERDR),
            ("claude", "#!/bin/sh\nexit 1\n"),
            ("codex", "#!/bin/sh\nexit 1\n"),
            ("docker", "#!/bin/sh\nexit 1\n"),
            ("gh", "#!/bin/sh\nexit 1\n"),
        ] {
            let path = bin.join(name);
            std::fs::write(&path, script).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let pool = b42_store::connect(&url).await.unwrap();
        let owner = Owner {
            lines: Arc::default(),
            watching: Arc::new(AtomicBool::new(true)),
            tmp,
            url,
            pool,
            _db: db,
        };
        let out = owner.b42(&["migrate"]);
        assert!(out.status.success(), "{out:?}");
        owner
    }

    fn home(&self) -> PathBuf {
        self.tmp.path().join("home")
    }

    fn herdr_dir(&self) -> PathBuf {
        self.home().join("herdr/herdr")
    }

    fn command(&self, args: &[&str], url: &str) -> Command {
        let path = format!(
            "{}:{}",
            self.tmp.path().join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut c = Command::new(binary());
        c.args(args)
            .env("PATH", path)
            .env("HOME", self.tmp.path().join("user"))
            .env("TZ", "UTC")
            .env("B42_DATABASE_URL", url)
            .env("B42_DB_KEYCHAIN_ITEM", "bureau42-test-absent")
            .env("B42_HOME", self.home())
            .env("B42_OBSERVER_EVERY_S", EVERY.as_secs().to_string())
            .env("B42_DAEMON_SILENT_S", SILENT.as_secs().to_string())
            .env("B42_HEARTBEAT_EVERY_S", "1")
            .env_remove("B42_CONFIG")
            .env_remove("B42_SELF_REPO")
            .env_remove("GH_CONFIG_DIR")
            .env_remove("XDG_CONFIG_HOME");
        c
    }

    /// `b42 <args>`, as the owner types it.
    fn b42(&self, args: &[&str]) -> Output {
        self.command(args, &self.url).output().expect("b42 runs")
    }

    /// `b42 up` with `url` as the database, and watch the daemon pane from now on.
    async fn up_at(&self, url: &str) {
        let out = self.command(&["up"], url).output().expect("b42 runs");
        assert!(out.status.success(), "b42 up: {out:?}");
        let log = self.herdr_dir().join("pane.log");
        let (lines, watching) = (self.lines.clone(), self.watching.clone());
        std::thread::spawn(move || {
            let mut seen = 0;
            while watching.load(Ordering::SeqCst) {
                let text = std::fs::read_to_string(&log).unwrap_or_default();
                let whole = &text[..text.rfind('\n').map_or(0, |i| i + 1)];
                for line in whole.lines().skip(seen) {
                    lines
                        .lock()
                        .unwrap()
                        .push((Instant::now(), line.to_owned()));
                    seen += 1;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        self.wait_for("the daemon's first heartbeat", 60 * SEC, async || {
            self.count("select count(*) from daemon_heartbeat").await == 1
        })
        .await;
    }

    async fn up(&self) {
        self.up_at(&self.url).await;
    }

    fn pane(&self) -> Vec<(Instant, String)> {
        self.lines.lock().unwrap().clone()
    }

    fn pane_text(&self) -> Vec<String> {
        self.pane().into_iter().map(|(_, l)| l).collect()
    }

    fn pane_has(&self, part: &str) -> bool {
        self.pane_text().iter().any(|l| l.contains(part))
    }

    async fn wait_for(&self, what: &str, limit: Duration, done: impl AsyncFn() -> bool) {
        let end = Instant::now() + limit;
        while !done().await {
            assert!(
                Instant::now() < end,
                "no {what} within {limit:?}; the pane:\n{}",
                self.pane_text().join("\n")
            );
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    /// The pid of `b42d`, a child of what runs in the daemon pane.
    async fn daemon(&self) -> u32 {
        let supervisor: u32 = std::fs::read_to_string(self.herdr_dir().join("pane.pid"))
            .expect("the daemon pane runs")
            .trim()
            .parse()
            .unwrap();
        self.wait_for("running b42d", 30 * SEC, async || {
            !children(supervisor, "b42d").is_empty()
        })
        .await;
        children(supervisor, "b42d")[0]
    }

    async fn count(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    async fn run(&self, sql: &str) {
        sqlx::raw_sql(sql).execute(&self.pool).await.unwrap();
    }

    /// When the daemon last wrote its heartbeat.
    async fn beat_at(&self) -> String {
        sqlx::query_scalar("select at::text from daemon_heartbeat")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// A question in the Inbox about `subject`, unanswered for `age`.
    async fn question(&self, subject: &str, age: Duration) -> i64 {
        let out = self.b42(&[
            "inbox",
            "add",
            "--kind",
            "question",
            "--subject",
            subject,
            "--title",
            "Which name?",
            "--option",
            "yes",
            "--option",
            "no",
        ]);
        assert!(out.status.success(), "{out:?}");
        let id: i64 = String::from_utf8_lossy(&out.stdout).trim().parse().unwrap();
        self.run(&format!(
            "update inbox_items set created_at = now() - interval '{} seconds' \
             where id = {id}",
            age.as_secs()
        ))
        .await;
        id
    }

    /// `b42 inbox list --json`, with the answered items when `all`.
    fn inbox(&self, all: bool) -> Vec<serde_json::Value> {
        let mut args = vec!["inbox", "list", "--json"];
        if all {
            args.push("--all");
        }
        let out = self.b42(&args);
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        let pid = std::fs::read_to_string(self.herdr_dir().join("pane.pid"))
            .ok()
            .and_then(|p| p.trim().parse::<u32>().ok());
        // Only if the pid is still the pane of this scenario.
        if let Some(pid) = pid
            && std::fs::read_to_string(format!("/proc/{pid}/cmdline"))
                .is_ok_and(|c| c.contains("supervise"))
        {
            let daemons = children(pid, "b42d");
            for daemon in &daemons {
                signal("-CONT", *daemon);
            }
            signal("-TERM", pid);
            let end = Instant::now() + 15 * SEC;
            while Path::new(&format!("/proc/{pid}/cmdline")).exists()
                && std::fs::read_to_string(format!("/proc/{pid}/cmdline"))
                    .is_ok_and(|c| !c.is_empty())
                && Instant::now() < end
            {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        let _ = std::fs::remove_file(self.herdr_dir().join("herdr.sock"));
        self.watching.store(false, Ordering::SeqCst);
    }
}

fn stdout_lines(out: &Output) -> Vec<String> {
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_owned)
        .collect()
}

/// The one open item of the Inbox, which is about the daemon and offers only `ok`.
fn the_daemon_item(owner: &Owner) -> serde_json::Value {
    let items = owner.inbox(false);
    assert_eq!(items.len(), 1, "one item: {items:?}");
    assert_eq!(items[0]["options"], serde_json::json!(["ok"]), "{items:?}");
    assert!(items[0].to_string().contains("daemon"), "{items:?}");
    items[0].clone()
}

/// Set in the helper process of bug #380's test: its database.
const HELPER_DB: &str = "B42_TEST_HELPER_DB";

/// Whether `pid` runs; a zombie does not.
fn runs(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| {
        stat.rsplit_once(") ")
            .is_some_and(|(_, tail)| !tail.starts_with('Z'))
    })
}

/// Bug #380: a killed test binary runs no `Drop`. The test runs itself again as a helper
/// process, which does `b42 up` as a scenario does, and kills that helper with SIGKILL.
#[tokio::test]
async fn bug380_a_killed_test_binary_leaves_no_supervise_and_no_b42d() {
    if let Ok(url) = std::env::var(HELPER_DB) {
        let owner = Owner::on(url, None).await;
        owner.up().await;
        let daemon = owner.daemon().await;
        let supervisor = std::fs::read_to_string(owner.herdr_dir().join("pane.pid")).unwrap();
        let note = format!(
            "{}\n{daemon}\n{}",
            supervisor.trim(),
            owner.herdr_dir().display()
        );
        let new = std::env::temp_dir().join("note.new");
        std::fs::write(&new, note).unwrap();
        std::fs::rename(new, std::env::temp_dir().join("note")).unwrap();
        // Not for good: the outer test kills the helper long before.
        tokio::time::sleep(60 * SEC).await;
        panic!("the helper was not killed");
    }

    let db = TestSchema::create("f141").await;
    let tmp = tempfile::tempdir().unwrap();
    let mut helper = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "bug380_a_killed_test_binary_leaves_no_supervise_and_no_b42d",
            "--nocapture",
        ])
        .env(HELPER_DB, &db.url)
        .env("TMPDIR", tmp.path())
        .spawn()
        .unwrap();
    // The helper's own waits end it well before this does.
    let end = Instant::now() + 120 * SEC;
    let note = loop {
        if let Ok(note) = std::fs::read_to_string(tmp.path().join("note")) {
            break note;
        }
        assert_eq!(helper.try_wait().unwrap(), None, "the helper ended");
        assert!(Instant::now() < end, "the helper did not get b42d running");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let mut note = note.lines();
    let supervisor: u32 = note.next().unwrap().parse().unwrap();
    let daemon: u32 = note.next().unwrap().parse().unwrap();
    let herdr_dir = PathBuf::from(note.next().unwrap());
    let seen = runs(supervisor) && runs(daemon);

    // SIGKILL.
    helper.kill().unwrap();
    helper.wait().unwrap();
    let end = Instant::now() + 10 * SEC;
    let daemons = loop {
        let mut daemons = children(supervisor, "b42d");
        if runs(daemon) && !daemons.contains(&daemon) {
            daemons.push(daemon);
        }
        if (!runs(supervisor) && daemons.is_empty()) || Instant::now() >= end {
            break daemons;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let supervised = runs(supervisor);
    // Leave nothing behind: the supervisor first, so that it starts no new `b42d`, and the
    // fake herdr server ends with its socket.
    if supervised {
        signal("-KILL", supervisor);
    }
    for pid in &daemons {
        signal("-KILL", *pid);
    }
    let _ = std::fs::remove_file(herdr_dir.join("herdr.sock"));
    tokio::time::sleep(Duration::from_millis(500)).await;

    assert!(seen, "b42 up did not leave supervise and b42d running");
    assert!(
        !supervised && daemons.is_empty(),
        "still running after the test binary was killed: b42 supervise: {supervised}, \
         b42d: {daemons:?}"
    );
}

#[tokio::test]
async fn nothing_is_stuck() {
    // Given the daemon runs and no item, step or queue entry is over its limit: each of the
    // three is there, a minute under its limit
    let owner = Owner::new().await;
    owner.up().await;
    owner.question("demo#16", 9 * MIN).await;
    owner
        .run(
            "insert into repos (name, github) values ('demo', 'owner/demo'); \
             insert into bugs (repo_id, issue_number, title, state) \
             select id, 16, 'a bug', 'recorded' from repos; \
             insert into step_runs (bug_id, step, input_hash, status, started_at) \
             select id, 'fix', 'h', 'running', now() - interval '29 minutes' from bugs; \
             insert into queue_entries (repo_id, pr_number, branch, state, updated_at) \
             select id, 77, 'b', 'queued', now() - interval '29 minutes' from repos",
        )
        .await;
    // When the owner runs `b42 stuck`
    let out = owner.b42(&["stuck"]);
    // Then it prints only `nothing is stuck` and ends with exit code 0
    assert_eq!(stdout_lines(&out), ["nothing is stuck"], "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
}

#[tokio::test]
async fn a_question_nobody_answered() {
    // Given the daemon runs and an Inbox item has had no answer for 10 minutes
    let owner = Owner::new().await;
    owner.up().await;
    let id = owner.question("demo#16", 10 * MIN).await;
    let since: String = sqlx::query_scalar(
        "select to_char(created_at at time zone 'UTC', 'YYYY-MM-DD HH24:MI') \
         from inbox_items where id = $1",
    )
    .bind(id)
    .fetch_one(&owner.pool)
    .await
    .unwrap();
    // When the owner runs `b42 stuck`
    let out = owner.b42(&["stuck"]);
    // Then one line names the item and since when, and the exit code is 1
    let lines = stdout_lines(&out);
    assert_eq!(lines.len(), 1, "{out:?}");
    assert!(lines[0].contains("demo#16"), "{out:?}");
    assert!(lines[0].ends_with(&format!("since {since}")), "{out:?}");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
}

#[tokio::test]
async fn the_daemon_is_gone() {
    // Given no deploy is under way and `b42 down` was run over 2 minutes ago
    let owner = Owner::new().await;
    owner.up().await;
    let daemon = owner.daemon().await;
    let out = owner.b42(&["down"]);
    assert!(out.status.success(), "{out:?}");
    tokio::time::sleep(SILENT + SEC).await;
    assert!(
        !Path::new(&format!("/proc/{daemon}/exe")).exists(),
        "b42d still runs after `b42 down`"
    );
    let since: String = sqlx::query_scalar(
        "select to_char(at at time zone 'UTC', 'YYYY-MM-DD HH24:MI') from daemon_heartbeat",
    )
    .fetch_one(&owner.pool)
    .await
    .unwrap();
    // When the owner runs `b42 stuck`
    let out = owner.b42(&["stuck"]);
    // Then a line says since when the daemon is silent, and the exit code is 1
    assert!(
        stdout_lines(&out)
            .iter()
            .any(|l| l.contains("daemon") && l.ends_with(&format!("since {since}"))),
        "silent since {since}: {out:?}"
    );
    assert_eq!(out.status.code(), Some(1), "{out:?}");
}

#[tokio::test]
async fn the_daemon_never_ran() {
    // Given a database with no daemon heartbeat and no deploy under way
    let owner = Owner::new().await;
    assert_eq!(
        owner.count("select count(*) from daemon_heartbeat").await,
        0
    );
    assert_eq!(owner.count("select count(*) from deploy_hold").await, 0);
    // When the owner runs `b42 stuck`
    let out = owner.b42(&["stuck"]);
    // Then a line says `no heartbeat yet`, with no time, and the exit code is 1
    let lines = stdout_lines(&out);
    let line = lines
        .iter()
        .find(|l| l.contains("no heartbeat yet"))
        .unwrap_or_else(|| panic!("{out:?}"));
    assert!(!line.contains("since"), "{out:?}");
    assert!(!line.chars().any(|c| c.is_ascii_digit()), "{out:?}");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
}

#[tokio::test]
async fn the_database_cannot_be_read() {
    // Given `B42_DATABASE_URL` points at a port where no database listens
    let owner = Owner::new().await;
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let url = format!("postgres://postgres:x@127.0.0.1:{port}/postgres");
    // When the owner runs `b42 stuck`
    let out = owner.command(&["stuck"], &url).output().expect("b42 runs");
    // Then it says it cannot read the database and ends with exit code 1
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(said.contains("cannot read the database"), "{out:?}");
    assert!(!said.contains("nothing is stuck"), "{out:?}");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
}

/// The minute of the day of the `HH:MM` that follows the date in an observer line.
fn minute_of(line: &str) -> Option<u32> {
    line.split([' ', ',']).find_map(|word| {
        let (h, m) = word.split_once(':')?;
        (h.len() == 2 && m.len() == 2)
            .then(|| Some(h.parse::<u32>().ok()? * 60 + m.parse::<u32>().ok()?))?
    })
}

#[tokio::test]
async fn the_observer_shows_that_it_is_alive() {
    // Given `b42 up` has run and nothing is stuck
    let owner = Owner::new().await;
    owner.up().await;
    let up = Instant::now();
    let out = owner.b42(&["stuck"]);
    assert_eq!(stdout_lines(&out), ["nothing is stuck"], "{out:?}");
    // When the owner watches the daemon pane for 3 minutes
    tokio::time::sleep(3 * EVERY + 2 * SEC).await;
    // Then a new observer line with the time appears every minute
    let seen: Vec<(Instant, String)> = owner
        .pane()
        .into_iter()
        .filter(|(_, l)| l.starts_with("observer:"))
        .collect();
    assert!(seen.len() >= 3, "{:?}", owner.pane_text());
    assert!(seen[0].0 <= up + EVERY + 2 * SEC, "{seen:?}");
    for pair in seen.windows(2) {
        let gap = pair[1].0 - pair[0].0;
        assert!(
            gap >= EVERY - SEC && gap <= 2 * EVERY - SEC,
            "{gap:?}: {seen:?}"
        );
    }
    // Each line has the time at which it appeared: its minute, or the one just over.
    for (at, line) in &seen {
        let now = std::time::SystemTime::now() - at.elapsed();
        let now = now.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let now = u32::try_from(now / 60 % 1440).unwrap();
        let shown = minute_of(line).expect("a time");
        assert!((0..=1).contains(&((now + 1440 - shown) % 1440)), "{seen:?}");
    }
}

#[tokio::test]
async fn a_hanging_daemon() {
    // Given `b42 up` has run and no deploy is under way
    let owner = Owner::new().await;
    owner.up().await;
    let daemon = owner.daemon().await;
    // When the owner freezes the daemon with `kill -STOP` for 4 minutes
    signal("-STOP", daemon);
    tokio::time::sleep(4 * EVERY).await;
    // Then the pane shows the daemon stuck, and the Inbox has one item with `ok`
    assert!(
        owner.pane_has("daemon: no heartbeat since"),
        "{:?}",
        owner.pane_text()
    );
    the_daemon_item(&owner);
}

#[tokio::test]
async fn the_daemon_comes_back() {
    // Given the item about the frozen daemon is still unanswered
    let owner = Owner::new().await;
    owner.up().await;
    let daemon = owner.daemon().await;
    signal("-STOP", daemon);
    owner
        .wait_for("item about the frozen daemon", 4 * EVERY, async || {
            !owner.inbox(false).is_empty()
        })
        .await;
    let id = the_daemon_item(&owner)["id"].clone();
    // When the owner lets the daemon go on with `kill -CONT`
    signal("-CONT", daemon);
    // Then the pane shows it cleared, and the item closes by itself
    owner
        .wait_for("cleared line and closed item", 3 * EVERY, async || {
            owner.pane_has("daemon: cleared") && !owner.inbox(false).iter().any(|i| i["id"] == id)
        })
        .await;
    let all = owner.inbox(true);
    let item = all.iter().find(|i| i["id"] == id).expect("the item stays");
    assert!(!item["answer"].is_null(), "closed: {item}");
}

#[tokio::test]
async fn a_daemon_that_keeps_crashing() {
    // Given `b42 up` has run and no deploy is under way
    let owner = Owner::new().await;
    owner.up().await;
    // When the owner kills `b42d` with `kill -9` three times within 10 minutes
    let mut last = 0;
    for _ in 0..3 {
        let mut daemon = owner.daemon().await;
        while daemon == last {
            tokio::time::sleep(SEC).await;
            daemon = owner.daemon().await;
        }
        // Let it start fully, as an owner who sees it in the pane would: it has written a
        // heartbeat of its own.
        let before = owner.beat_at().await;
        owner
            .wait_for("heartbeat of this b42d", 30 * SEC, async || {
                owner.beat_at().await != before
            })
            .await;
        signal("-KILL", daemon);
        last = daemon;
    }
    // Then within 4 minutes the pane and the Inbox say that the daemon is stuck
    owner
        .wait_for("stuck daemon in pane and Inbox", 4 * EVERY, async || {
            owner.pane_has("daemon: no heartbeat since") && !owner.inbox(false).is_empty()
        })
        .await;
    let items = owner.inbox(false);
    assert!(
        items.iter().any(|i| {
            let title = i["title"].as_str().unwrap_or("");
            title.contains("Stuck") && title.contains("daemon")
        }),
        "{items:?}"
    );
}

#[tokio::test]
async fn a_waiting_question_raises_no_second_item() {
    // Given `b42 up` has run and an Inbox item has had no answer for 9 minutes
    let owner = Owner::new().await;
    owner.up().await;
    // Its ten minutes are reached one minute of the scenario from now.
    let id = owner.question("demo#16", 10 * MIN - EVERY).await;
    // When the owner watches the daemon pane for 3 minutes
    tokio::time::sleep(3 * EVERY + 2 * SEC).await;
    // Then one line shows that item as stuck, and no item about it is raised
    let shown: Vec<String> = owner
        .pane_text()
        .into_iter()
        // A stuck line starts with the thing's name; the daemon's log of the question does not.
        .filter(|l| l.starts_with("demo#16"))
        .collect();
    assert_eq!(shown.len(), 1, "{:?}", owner.pane_text());
    assert!(shown[0].contains("since"), "{shown:?}");
    let items = owner.inbox(true);
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0]["id"], id, "{items:?}");
}

/// A TCP proxy in front of the test database that can be stopped.
struct Proxy {
    port: u16,
    stopped: Arc<AtomicBool>,
    open: Arc<Mutex<Vec<TcpStream>>>,
}

impl Proxy {
    fn start(upstream: String) -> Proxy {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let stopped = Arc::new(AtomicBool::new(false));
        let open: Arc<Mutex<Vec<TcpStream>>> = Arc::default();
        let (s, o) = (stopped.clone(), open.clone());
        std::thread::spawn(move || {
            for client in listener.incoming().flatten() {
                let mut open = o.lock().unwrap();
                if s.load(Ordering::SeqCst) {
                    continue;
                }
                let server = TcpStream::connect(&upstream).expect("the test database");
                for (from, to) in [(&client, &server), (&server, &client)] {
                    let mut from = from.try_clone().unwrap();
                    let mut to = to.try_clone().unwrap();
                    std::thread::spawn(move || {
                        let _ = std::io::copy(&mut from, &mut to);
                        let _ = to.shutdown(Shutdown::Both);
                    });
                }
                open.extend([client, server]);
            }
        });
        Proxy {
            port,
            stopped,
            open,
        }
    }

    fn stop(&self) {
        let mut open = self.open.lock().unwrap();
        self.stopped.store(true, Ordering::SeqCst);
        for stream in open.drain(..) {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    fn resume(&self) {
        self.stopped.store(false, Ordering::SeqCst);
    }
}

#[tokio::test]
async fn the_observer_cannot_read_the_database() {
    // Given `b42 up` has run, and something is stuck, so that there is a thing the observer
    // could wrongly call cleared
    let owner = Owner::new().await;
    let (head, rest) = owner.url.split_once('@').expect("a user in the URL");
    let (upstream, tail) = rest.split_once('/').expect("a database in the URL");
    let proxy = Proxy::start(upstream.to_owned());
    let url = format!("{head}@127.0.0.1:{}/{tail}", proxy.port);
    owner.up_at(&url).await;
    owner.question("demo#16", 20 * MIN).await;
    owner
        .wait_for("line about the question", 3 * EVERY, async || {
            owner.pane_text().iter().any(|l| l.starts_with("demo#16:"))
                && owner.pane_has("observer: alive")
        })
        .await;
    let before = owner.pane().len();
    // When the owner stops the database for 2 minutes
    proxy.stop();
    tokio::time::sleep(2 * EVERY).await;
    // Then the pane says it cannot read it, and no line calls anything cleared
    let during: Vec<String> = owner.pane_text().split_off(before);
    assert!(
        during
            .iter()
            .any(|l| l.starts_with("observer:") && l.contains("cannot read the database")),
        "{during:?}"
    );
    // Nor at the first look after the database is back.
    proxy.resume();
    let stopped_end = owner.pane().len();
    owner
        .wait_for("look after the database is back", 3 * EVERY, async || {
            owner
                .pane_text()
                .iter()
                .skip(stopped_end)
                .any(|l| l.starts_with("observer: alive"))
        })
        .await;
    let after = owner.pane_text().split_off(before);
    assert!(!after.iter().any(|l| l.contains("cleared")), "{after:?}");
}
