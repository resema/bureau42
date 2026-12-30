//! `b42 stuck` (SYS-70 to SYS-76) through the built binary and the look through
//! `b42::stuck::look`, one private schema per test.

use b42::stuck::{Kind, Look};
use b42_queue::fake::{FakeForge, FakePr};
use b42_queue::{CheckStatus, RunOpts, run_repo};
use b42_testdb::TestSchema;
use sqlx::PgPool;
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

/// The host's zone of the binary: an odd offset, so that UTC does not pass.
const ZONE: &str = "Asia/Kathmandu";
const NO_ITEM: &str = "bureau42-test-absent";

struct Env {
    pool: PgPool,
    schema: TestSchema,
}

impl Env {
    /// A migrated schema: no heartbeat, nothing else.
    async fn new() -> Env {
        let schema = TestSchema::create("stuck").await;
        let pool = b42_store::connect(&schema.url).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
        Env { pool, schema }
    }

    /// A migrated schema with a daemon that has just written its heartbeat.
    async fn alive() -> Env {
        let e = Env::new().await;
        b42_store::heartbeat::beat(&e.pool).await.unwrap();
        e
    }

    fn stuck(&self) -> Output {
        run_stuck(&self.schema.url)
    }

    /// `b42 stuck` in the zone of this process, so that its lines are those of [`Env::look`].
    fn stuck_here(&self) -> Output {
        command()
            .env("TZ", b42_store::heartbeat::local_zone())
            .env("B42_DATABASE_URL", &self.schema.url)
            .output()
            .unwrap()
    }

    async fn look(&self) -> Look {
        let mut conn = self.pool.acquire().await.unwrap();
        b42::stuck::look(&mut conn).await.unwrap()
    }

    async fn exec(&self, sql: &str) {
        sqlx::raw_sql(sql).execute(&self.pool).await.unwrap();
    }

    async fn id(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    async fn heartbeat_age(&self, age: &str) {
        self.exec(&format!(
            "update daemon_heartbeat set at = now() - interval '{age}'"
        ))
        .await;
    }

    async fn hold(&self, age: &str) {
        self.exec(&format!(
            "delete from deploy_hold; \
             insert into deploy_hold (id, sha, since) values (1, 'abc', now() - interval '{age}')"
        ))
        .await;
    }

    async fn item(&self, kind: &str, subject: &str, age: &str) -> i64 {
        sqlx::query_scalar(&format!(
            "insert into inbox_items (kind, subject, title, options, created_at) \
             values ($1, $2, 't', '{{ok}}', now() - interval '{age}') returning id"
        ))
        .bind(kind)
        .bind(subject)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn answer(&self, item: i64) {
        self.exec(&format!(
            "update inbox_items set answer = 'ok', answered_at = now() where id = {item}"
        ))
        .await;
    }

    /// The repository `demo` with the bug `demo#16`, the feature `demo F54` and its story
    /// `demo F54.2`.
    async fn things(&self) {
        self.exec(
            "insert into repos (name, github) values ('demo', 'o/demo');
             insert into bugs (repo_id, issue_number, title, state)
                 select id, 16, 'b', 'fixing' from repos;
             insert into features (repo_id, issue_number, title, state)
                 select id, 54, 'f', 'building' from repos;
             insert into stories (feature_id, story_id, position, n, title, after, paths, spec,
                                  state)
                 select id, 'csv', 0, 2, 'csv', '{}', '{x.rs}', 's', 'building' from features;",
        )
        .await;
    }

    /// A step run of the bug.
    async fn bug_run(&self, hash: &str, status: &str, age: &str) -> i64 {
        self.id(&format!(
            "insert into step_runs (bug_id, step, input_hash, status, started_at) \
             select id, 'fix', '{hash}', '{status}', now() - interval '{age}' from bugs \
             returning id"
        ))
        .await
    }

    /// A step run of the story.
    async fn story_run(&self, hash: &str, age: &str) -> i64 {
        self.id(&format!(
            "insert into step_runs (feature_id, story_id, step, input_hash, status, started_at) \
             select id, 'csv', 'build', '{hash}', 'running', now() - interval '{age}' \
             from features returning id"
        ))
        .await
    }

    async fn entry(&self, pr: i32, state: &str, age: &str) -> i64 {
        self.id(&format!(
            "insert into queue_entries (repo_id, pr_number, branch, state, created_at, updated_at) \
             select id, {pr}, 'b{pr}', '{state}', now() - interval '3 hours', \
                    now() - interval '{age}' from repos returning id"
        ))
        .await
    }

    /// `created_at` or the like of one row, as the line shows it.
    async fn shown(&self, sql: &str) -> String {
        sqlx::query_scalar(&format!(
            "select to_char(({sql}) at time zone '{ZONE}', 'YYYY-MM-DD HH24:MI')"
        ))
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    /// Every row of every table of the schema.
    async fn everything(&self) -> Vec<(String, String)> {
        let tables: Vec<String> = sqlx::query_scalar(
            "select tablename::text from pg_tables where schemaname = current_schema() order by 1",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap();
        let mut all = vec![];
        for t in tables {
            let rows: String = sqlx::query_scalar(&format!(
                "select coalesce(string_agg(x::text, E'\\n' order by x::text), '') from \"{t}\" x"
            ))
            .fetch_one(&self.pool)
            .await
            .unwrap();
            all.push((t, rows));
        }
        all
    }

    async fn drop(self) {
        self.pool.close().await;
        drop(self.schema);
    }
}

fn command() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_b42"));
    c.arg("stuck")
        .env("B42_DB_KEYCHAIN_ITEM", NO_ITEM)
        .env("TZ", ZONE);
    c
}

fn run_stuck(url: &str) -> Output {
    command().env("B42_DATABASE_URL", url).output().unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn nothing(o: &Output) {
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert_eq!(stdout(o), "nothing is stuck\n", "{o:?}");
}

/// The lines of a run that found something: exit code 1.
fn lines(o: &Output) -> Vec<String> {
    assert_eq!(o.status.code(), Some(1), "{o:?}");
    let out = stdout(o);
    assert!(out.ends_with('\n'), "{o:?}");
    assert!(!out.contains("nothing is stuck"), "{o:?}");
    out.lines().map(str::to_owned).collect()
}

fn one_line(o: &Output) -> String {
    let mut l = lines(o);
    assert_eq!(l.len(), 1, "{o:?}");
    l.remove(0)
}

fn unreadable(o: &Output) {
    assert_eq!(o.status.code(), Some(1), "{o:?}");
    let out = stdout(o);
    assert!(out.starts_with("cannot read the database: "), "{o:?}");
    assert!(
        out.trim_end().len() > "cannot read the database:".len(),
        "{o:?}"
    );
    assert_eq!(out.lines().count(), 1, "{o:?}");
    assert!(!out.contains("nothing is stuck"), "{o:?}");
}

fn keys(look: &Look) -> Vec<String> {
    look.stuck.iter().map(|s| s.key.clone()).collect()
}

/// A directory with a `security` of its own, to put in front of `PATH`.
fn fake_security(script: &str) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("security");
    std::fs::write(&file, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        dir.path().display(),
        std::env::var("PATH").unwrap()
    );
    (dir, path)
}

#[tokio::test]
async fn scenario_nothing_is_stuck() {
    let e = Env::alive().await;
    nothing(&e.stuck());
    // Young things of every kind are not stuck either.
    e.things().await;
    e.item("question", "s", "1 minute").await;
    e.bug_run("a", "running", "1 minute").await;
    e.entry(7, "queued", "1 minute").await;
    nothing(&e.stuck());
    let look = e.look().await;
    assert!(look.stuck.is_empty(), "{look:?}");
    assert!(!look.deploy_excuses);
    let now: bool =
        sqlx::query_scalar("select abs(extract(epoch from now() - $1::timestamptz)) < 30")
            .bind(&look.at)
            .fetch_one(&e.pool)
            .await
            .unwrap();
    assert!(now, "{}", look.at);
    e.drop().await;
}

#[tokio::test]
async fn scenario_a_question_nobody_answered() {
    let e = Env::alive().await;
    e.item("question", "demo#99", "10 minutes").await;
    let line = one_line(&e.stuck());
    let since = e.shown("select created_at from inbox_items").await;
    assert!(line.contains("demo#99"), "{line}");
    assert!(line.ends_with(&format!(" since {since}")), "{line}");
    e.drop().await;
}

#[tokio::test]
async fn scenario_the_daemon_is_gone() {
    let e = Env::alive().await;
    e.heartbeat_age("3 minutes").await;
    let line = one_line(&e.stuck());
    let since = e.shown("select at from daemon_heartbeat").await;
    assert!(line.contains("daemon"), "{line}");
    assert!(line.ends_with(&format!(" since {since}")), "{line}");
    e.drop().await;
}

#[tokio::test]
async fn scenario_the_daemon_never_ran() {
    let e = Env::new().await;
    let line = one_line(&e.stuck());
    assert!(line.contains("no heartbeat yet"), "{line}");
    assert!(!line.contains("since"), "{line}");
    let look = e.look().await;
    assert_eq!(look.stuck.len(), 1, "{look:?}");
    let s = &look.stuck[0];
    assert_eq!(
        (s.kind, s.key.as_str(), s.reference.as_str(), s.waits),
        (Kind::Daemon, "daemon", "daemon", false)
    );
    assert_eq!(s.since, None);
    assert_eq!(s.line, line);
    e.drop().await;
}

#[tokio::test]
async fn scenario_the_database_cannot_be_read() {
    let out = run_stuck("postgres://nobody:sekret-in-url@127.0.0.1:1/none");
    unreadable(&out);
    assert!(!format!("{out:?}").contains("sekret-in-url"), "{out:?}");
    unreadable(&run_stuck("not a url"));
    // Without the URL: the Keychain has no such item.
    let (_dir, path) = fake_security("exit 44");
    let out = command()
        .env_remove("B42_DATABASE_URL")
        .env("PATH", &path)
        .output()
        .unwrap();
    unreadable(&out);
}

#[tokio::test]
async fn sys75_the_keychains_password_is_in_no_output() {
    let (_dir, path) = fake_security("echo sekret-from-keychain");
    let out = command()
        .env_remove("B42_DATABASE_URL")
        .env("B42_DB_PORT", "1")
        .env("PATH", &path)
        .output()
        .unwrap();
    unreadable(&out);
    assert!(
        !format!("{out:?}").contains("sekret-from-keychain"),
        "{out:?}"
    );
}

#[tokio::test]
async fn sys75_a_database_that_does_not_answer_is_given_up_within_10_seconds() {
    // Accepts the connection (the kernel does) and never says a word.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = silent.local_addr().unwrap().port();
    let start = Instant::now();
    let out = run_stuck(&format!("postgres://nobody@127.0.0.1:{port}/none"));
    let took = start.elapsed();
    unreadable(&out);
    assert!(took < Duration::from_secs(14), "{took:?}");
}

#[tokio::test]
async fn sys75_a_keychain_that_does_not_answer_is_given_up_within_10_seconds() {
    let (_dir, path) = fake_security("exec sleep 40");
    let start = Instant::now();
    let out = command()
        .env_remove("B42_DATABASE_URL")
        .env("PATH", &path)
        .output()
        .unwrap();
    let took = start.elapsed();
    unreadable(&out);
    assert!(took < Duration::from_secs(14), "{took:?}");
}

#[tokio::test]
async fn sys76_the_read_runs_no_migration() {
    let schema = TestSchema::create("stuck").await;
    unreadable(&run_stuck(&schema.url));
    let pool = b42_store::connect(&schema.url).await.unwrap();
    let tables: i64 =
        sqlx::query_scalar("select count(*) from pg_tables where schemaname = current_schema()")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(tables, 0);
    pool.close().await;
    drop(schema);
}

#[tokio::test]
async fn sys71_the_daemon_is_stuck_from_a_heartbeat_2_minutes_old() {
    let e = Env::alive().await;
    e.heartbeat_age("100 seconds").await;
    nothing(&e.stuck());
    assert!(e.look().await.stuck.is_empty());
    e.heartbeat_age("2 minutes").await;
    one_line(&e.stuck());
    let look = e.look().await;
    assert_eq!(keys(&look), ["daemon"]);
    let exact: bool =
        sqlx::query_scalar("select at = $1::timestamptz from daemon_heartbeat where id = 1")
            .bind(look.stuck[0].since.as_deref().unwrap())
            .fetch_one(&e.pool)
            .await
            .unwrap();
    assert!(exact, "{look:?}");
    e.drop().await;
}

#[tokio::test]
async fn sys71_a_deploy_excuses_the_daemon_for_60_minutes() {
    let e = Env::alive().await;
    e.heartbeat_age("5 minutes").await;
    e.hold("59 minutes").await;
    nothing(&e.stuck());
    let look = e.look().await;
    assert!(look.stuck.is_empty() && look.deploy_excuses, "{look:?}");
    e.hold("61 minutes").await;
    let line = one_line(&e.stuck());
    assert!(line.contains("daemon"), "{line}");
    let look = e.look().await;
    assert_eq!(keys(&look), ["daemon"]);
    assert!(!look.deploy_excuses);
    // A daemon that never ran is excused too.
    e.exec("delete from daemon_heartbeat").await;
    e.hold("1 minute").await;
    nothing(&e.stuck());
    e.drop().await;
}

#[tokio::test]
async fn sys71_a_deploy_excuses_only_the_daemon() {
    let e = Env::alive().await;
    e.things().await;
    e.heartbeat_age("5 minutes").await;
    e.hold("1 minute").await;
    let item = e.item("question", "s", "1 hour").await;
    let run = e.bug_run("a", "running", "1 hour").await;
    let entry = e.entry(7, "queued", "1 hour").await;
    assert_eq!(lines(&e.stuck()).len(), 3);
    assert_eq!(
        keys(&e.look().await),
        [
            format!("item {item}"),
            format!("run {run}"),
            format!("queue {entry}")
        ]
    );
    e.drop().await;
}

#[tokio::test]
async fn sys72_an_item_of_every_kind_is_stuck_after_10_minutes() {
    let e = Env::alive().await;
    // The observer's own kind, whether or not its migration is there.
    e.exec("alter table inbox_items drop constraint if exists inbox_items_kind_check")
        .await;
    let kinds = [
        "intent",
        "cut",
        "question",
        "exception",
        "decision",
        "permission",
        "deploy",
    ];
    for kind in kinds {
        e.item(kind, kind, "9 minutes").await;
    }
    e.item("stuck", "daemon", "1 hour").await;
    let answered = e.item("question", "answered", "1 hour").await;
    e.answer(answered).await;
    nothing(&e.stuck());
    e.exec(
        "update inbox_items set created_at = now() - interval '10 minutes' \
         where created_at > now() - interval '30 minutes'",
    )
    .await;
    assert_eq!(lines(&e.stuck()).len(), kinds.len());
    let look = e.look().await;
    let mut got: Vec<&str> = look.stuck.iter().map(|s| s.reference.as_str()).collect();
    got.sort_unstable();
    let mut want = kinds.to_vec();
    want.sort_unstable();
    assert_eq!(got, want);
    assert!(look.stuck.iter().all(|s| s.kind == Kind::Item));
    e.drop().await;
}

#[tokio::test]
async fn sys73_a_step_is_stuck_after_running_30_minutes() {
    let e = Env::alive().await;
    e.things().await;
    let run = e.bug_run("a", "running", "29 minutes").await;
    e.bug_run("b", "succeeded", "2 hours").await;
    e.bug_run("c", "failed", "2 hours").await;
    nothing(&e.stuck());
    e.exec(&format!(
        "update step_runs set started_at = now() - interval '30 minutes' where id = {run}"
    ))
    .await;
    let line = one_line(&e.stuck());
    let since = e
        .shown("select started_at from step_runs where status = 'running'")
        .await;
    assert!(line.contains("demo#16"), "{line}");
    assert!(line.ends_with(&format!(" since {since}")), "{line}");
    let look = e.look().await;
    assert_eq!(keys(&look), [format!("run {run}")]);
    let s = &look.stuck[0];
    assert_eq!(
        (s.kind, s.reference.as_str(), s.waits),
        (Kind::Step, "demo#16", false)
    );
    e.drop().await;
}

#[tokio::test]
async fn sys74_a_queue_entry_is_stuck_after_30_minutes_without_a_change() {
    let e = Env::alive().await;
    e.things().await;
    let open = [
        e.entry(1, "queued", "29 minutes").await,
        e.entry(2, "updating", "29 minutes").await,
        e.entry(3, "checking", "29 minutes").await,
    ];
    e.entry(4, "merged", "2 hours").await;
    e.entry(5, "failed", "2 hours").await;
    e.entry(6, "cancelled", "2 hours").await;
    nothing(&e.stuck());
    e.exec(
        "update queue_entries set updated_at = now() - interval '30 minutes' \
         where state in ('queued', 'updating', 'checking')",
    )
    .await;
    let out = lines(&e.stuck());
    assert_eq!(out.len(), 3);
    let since = e
        .shown("select updated_at from queue_entries where pr_number = 1")
        .await;
    assert!(
        out.iter().all(|l| l.ends_with(&format!(" since {since}"))),
        "{out:?}"
    );
    let look = e.look().await;
    let mut got = keys(&look);
    got.sort();
    let mut want: Vec<String> = open.iter().map(|id| format!("queue {id}")).collect();
    want.sort();
    assert_eq!(got, want);
    assert!(
        look.stuck.iter().all(|s| s.kind == Kind::Queue && !s.waits),
        "{look:?}"
    );
    e.drop().await;
}

#[tokio::test]
async fn sys74_bug202_an_entry_behind_another_is_not_stuck_on_its_own() {
    let e = Env::alive().await;
    e.things().await;
    // An `updating` that never ends, and an entry that waits behind it.
    let front = e.entry(1, "updating", "5 hours").await;
    e.entry(2, "queued", "5 hours").await;
    assert_eq!(keys(&e.look().await), [format!("queue {front}")]);
    e.drop().await;
}

#[tokio::test]
async fn sys74_bug202_a_slow_ci_run_is_not_stuck() {
    let e = Env::alive().await;
    e.things().await;
    let front = e.entry(1, "queued", "0 seconds").await;
    e.entry(2, "queued", "0 seconds").await;
    // The CI run of the front entry never ends while the test looks.
    let mut pr = FakePr::new("h1");
    pr.checks = [CheckStatus::Pending].into();
    let forge = FakeForge::with([(1, pr)]);
    let opts = RunOpts {
        poll: Duration::from_millis(10),
        timeout: Duration::from_secs(60 * 60),
    };
    let after_31_minutes = async {
        let state = format!("select state from queue_entries where id = {front}");
        let start = Instant::now();
        loop {
            let now: String = sqlx::query_scalar(&state).fetch_one(&e.pool).await.unwrap();
            if now == "checking" {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "{now}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        e.exec("update queue_entries set updated_at = now() - interval '31 minutes'")
            .await;
        // The queue goes on looking at the checks.
        tokio::time::sleep(Duration::from_millis(200)).await;
        e.look().await
    };
    let look = tokio::select! {
        ended = run_repo(&e.pool, &forge, "demo", &opts) => panic!("the run ended: {ended:?}"),
        look = after_31_minutes => look,
    };
    assert!(look.stuck.is_empty(), "{:?}", look.stuck);
    e.drop().await;
}

#[tokio::test]
async fn sys72_an_item_is_named_as_what_holds_it() {
    let e = Env::alive().await;
    e.things().await;
    for (table, subject, age) in [
        ("bugs", "of the bug", "40 minutes"),
        ("features", "of the feature", "30 minutes"),
        ("stories", "of the story", "20 minutes"),
    ] {
        let item = e.item("exception", subject, age).await;
        e.exec(&format!("update {table} set inbox_item_id = {item}"))
            .await;
    }
    e.item("question", "a subject of its own", "15 minutes")
        .await;
    let want = ["demo#16", "demo F54", "demo F54.2", "a subject of its own"];
    let look = e.look().await;
    let got: Vec<&str> = look.stuck.iter().map(|s| s.reference.as_str()).collect();
    assert_eq!(got, want);
    let out = lines(&e.stuck());
    assert_eq!(out.len(), want.len());
    for (line, name) in out.iter().zip(want) {
        assert!(line.contains(name), "{line}");
    }
    e.drop().await;
}

#[tokio::test]
async fn sys73_a_storys_step_is_named_as_the_story() {
    let e = Env::alive().await;
    e.things().await;
    e.story_run("a", "1 hour").await;
    let line = one_line(&e.stuck());
    assert!(line.contains("demo F54.2"), "{line}");
    assert_eq!(e.look().await.stuck[0].reference, "demo F54.2");
    e.drop().await;
}

#[tokio::test]
async fn sys74_a_queue_entry_is_named_as_its_bug_feature_or_story() {
    let e = Env::alive().await;
    e.things().await;
    e.exec(
        "update bugs set pr_number = 11;
         update features set pr_number = 12;
         update stories set pr_number = 13;",
    )
    .await;
    e.entry(11, "queued", "50 minutes").await;
    e.entry(12, "queued", "45 minutes").await;
    e.entry(13, "queued", "40 minutes").await;
    // Added by hand: nothing holds it.
    e.entry(77, "queued", "35 minutes").await;
    let look = e.look().await;
    assert_eq!(look.stuck.len(), 4, "{look:?}");
    let got: Vec<&str> = look.stuck[..3]
        .iter()
        .map(|s| s.reference.as_str())
        .collect();
    assert_eq!(got, ["demo#16", "demo F54", "demo F54.2"]);
    let out = lines(&e.stuck());
    for (line, name) in out.iter().zip(got) {
        assert!(line.contains(name), "{line}");
    }
    assert!(out[3].contains("demo") && out[3].contains("77"), "{out:?}");
    e.drop().await;
}

#[tokio::test]
async fn sys73_a_step_waits_while_its_permission_item_is_open() {
    let e = Env::alive().await;
    e.things().await;
    let waiting = e.bug_run("a", "running", "50 minutes").await;
    let answered = e.bug_run("b", "running", "40 minutes").await;
    let other = e.bug_run("c", "running", "35 minutes").await;
    e.item("permission", &format!("run {waiting}"), "1 minute")
        .await;
    let item = e
        .item("permission", &format!("run {answered}"), "1 minute")
        .await;
    e.answer(item).await;
    // Another kind with the same subject is no permission.
    e.item("question", &format!("run {other}"), "1 minute")
        .await;
    let look = e.look().await;
    let got: Vec<(String, bool)> = look
        .stuck
        .iter()
        .map(|s| (s.key.clone(), s.waits))
        .collect();
    assert_eq!(
        got,
        [
            (format!("run {waiting}"), true),
            (format!("run {answered}"), false),
            (format!("run {other}"), false),
        ]
    );
    // Waiting or not, the command prints it.
    assert_eq!(lines(&e.stuck()).len(), 3);
    e.drop().await;
}

#[tokio::test]
async fn sys74_a_queue_entry_waits_while_the_item_it_asked_is_open() {
    let e = Env::alive().await;
    e.things().await;
    let waiting = e.entry(1, "queued", "50 minutes").await;
    let answered = e.entry(2, "queued", "40 minutes").await;
    for (entry, close) in [(waiting, false), (answered, true)] {
        let item = e.item("question", "ask", "1 minute").await;
        if close {
            e.answer(item).await;
        }
        e.exec(&format!(
            "update queue_entries set ask_item_id = {item} where id = {entry}"
        ))
        .await;
    }
    let look = e.look().await;
    let got: Vec<(String, bool)> = look
        .stuck
        .iter()
        .map(|s| (s.key.clone(), s.waits))
        .collect();
    assert_eq!(
        got,
        [
            (format!("queue {waiting}"), true),
            (format!("queue {answered}"), false),
        ]
    );
    assert_eq!(lines(&e.stuck()).len(), 2);
    e.drop().await;
}

#[tokio::test]
async fn sys70_daemon_items_steps_and_entries_each_oldest_first() {
    let e = Env::alive().await;
    e.things().await;
    e.heartbeat_age("3 minutes").await;
    // Inserted young first, and the kinds in reverse.
    let q_young = e.entry(1, "queued", "31 minutes").await;
    let q_old = e.entry(2, "queued", "5 hours").await;
    let r_young = e.bug_run("a", "running", "31 minutes").await;
    let r_old = e.story_run("b", "4 hours").await;
    let i_young = e.item("question", "young", "11 minutes").await;
    let i_old = e.item("question", "old", "2 hours").await;
    let want = [
        "daemon".to_owned(),
        format!("item {i_old}"),
        format!("item {i_young}"),
        format!("run {r_old}"),
        format!("run {r_young}"),
        format!("queue {q_old}"),
        format!("queue {q_young}"),
    ];
    let look = e.look().await;
    assert_eq!(keys(&look), want);
    let printed: Vec<String> = look.stuck.iter().map(|s| s.line.clone()).collect();
    assert_eq!(lines(&e.stuck_here()), printed);
    e.drop().await;
}

#[tokio::test]
async fn sys70_each_thing_is_one_line_without_control_characters() {
    let e = Env::alive().await;
    e.item(
        "question",
        "bad\nsub\r\u{1b}[31mject\t\u{7}\u{9b}end",
        "1 hour",
    )
    .await;
    let line = one_line(&e.stuck_here());
    assert!(!line.chars().any(char::is_control), "{line:?}");
    assert!(line.contains("bad") && line.contains("end"), "{line:?}");
    assert_eq!(e.look().await.stuck[0].line, line);
    e.drop().await;
}

#[tokio::test]
async fn sys76_the_stuck_command_changes_no_row() {
    let e = Env::alive().await;
    e.things().await;
    e.heartbeat_age("1 hour").await;
    e.hold("2 hours").await;
    let item = e.item("question", "s", "1 hour").await;
    let run = e.bug_run("a", "running", "1 hour").await;
    e.item("permission", &format!("run {run}"), "1 hour").await;
    let entry = e.entry(7, "checking", "1 hour").await;
    e.exec(&format!(
        "update queue_entries set ask_item_id = {item} where id = {entry}"
    ))
    .await;
    let before = e.everything().await;
    assert_eq!(lines(&e.stuck()).len(), 5);
    assert_eq!(e.look().await.stuck.len(), 5);
    assert_eq!(e.everything().await, before);
    e.drop().await;
}
