//! `b42 stuck` during a pause (arc42 06, SYS-176): the look through `b42::stuck::look`, the
//! built binary and the observer's pass, one private schema per test.

use b42::observer::{Memory, pass};
use b42_inbox::Notifier;
use b42_store::pause;
use b42_testdb::TestSchema;
use sqlx::PgPool;
use std::process::Command;

struct Silent;

impl Notifier for Silent {
    fn notify(&self, _title: &str, _body: &str) {}
}

struct Env {
    pool: PgPool,
    schema: TestSchema,
}

impl Env {
    /// A migrated schema with a live daemon and the repositories `demo`, `other` and `third`.
    async fn new() -> Env {
        let schema = TestSchema::create("stuck_pause").await;
        let pool = b42_store::connect(&schema.url).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
        b42_store::heartbeat::beat(&pool).await.unwrap();
        let e = Env { pool, schema };
        e.exec(
            "insert into repos (name, github) values \
             ('demo', 'o/demo'), ('other', 'o/other'), ('third', 'o/third')",
        )
        .await;
        e
    }

    async fn exec(&self, sql: &str) {
        sqlx::raw_sql(sql).execute(&self.pool).await.unwrap();
    }

    async fn id(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    /// A queue entry of `repo`, last changed `age` ago.
    async fn entry(&self, repo: &str, pr: i32, state: &str, age: &str) -> i64 {
        self.id(&format!(
            "insert into queue_entries (repo_id, pr_number, branch, state, created_at, updated_at) \
             select id, {pr}, 'b{pr}', '{state}', now() - interval '10 hours', \
                    now() - interval '{age}' from repos where name = '{repo}' returning id"
        ))
        .await
    }

    async fn item(&self, age: &str) -> i64 {
        self.id(&format!(
            "insert into inbox_items (kind, subject, title, options, created_at) \
             values ('question', 's', 't', '{{ok}}', now() - interval '{age}') returning id"
        ))
        .await
    }

    async fn asks(&self, entry: i64, item: i64) {
        self.exec(&format!(
            "update queue_entries set ask_item_id = {item} where id = {entry}"
        ))
        .await;
    }

    async fn pause(&self) {
        pause::pause(&self.pool, "alice", "cli", None)
            .await
            .unwrap();
    }

    async fn resume(&self) {
        pause::resume(&self.pool, "alice", "cli")
            .await
            .unwrap()
            .expect("it was paused");
    }

    /// An ended pause, resumed `age` ago.
    async fn ended_pause(&self, age: &str) {
        self.exec(&format!(
            "insert into pauses (paused_at, paused_by, paused_via, resumed_at, resumed_by, \
                                 resumed_via) \
             values (now() - interval '9 hours', 'alice', 'cli', now() - interval '{age}', \
                     'alice', 'cli')"
        ))
        .await;
    }

    /// Move the resume of every ended pause to `age` ago.
    async fn resumed(&self, age: &str) {
        self.exec(&format!(
            "update pauses set resumed_at = now() - interval '{age}' where resumed_at is not null"
        ))
        .await;
    }

    async fn keys(&self) -> Vec<String> {
        let mut conn = self.pool.acquire().await.unwrap();
        let look = b42::stuck::look(&mut conn).await.unwrap();
        look.stuck.into_iter().map(|s| s.key).collect()
    }

    /// `b42 stuck`: its exit code and what it printed.
    fn command(&self) -> (Option<i32>, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_b42"))
            .arg("stuck")
            .env("B42_DB_KEYCHAIN_ITEM", "bureau42-test-absent")
            .env("B42_DATABASE_URL", &self.schema.url)
            .output()
            .unwrap();
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )
    }

    fn nothing_printed(&self) {
        assert_eq!(self.command(), (Some(0), "nothing is stuck\n".to_owned()));
    }

    /// One pass of the observer; its lines.
    async fn observe(&self, memory: &mut Memory) -> Vec<String> {
        let url = self.schema.url.clone();
        pass(move || Ok(url.parse()?), memory, &Silent).await
    }

    async fn drop(self) {
        self.pool.close().await;
        drop(self.schema);
    }
}

#[tokio::test]
async fn sys176_a_held_entry_is_not_listed_while_paused() {
    let e = Env::new().await;
    e.entry("demo", 1, "queued", "5 hours").await;
    // It asked, and the item is answered: it waits for no open item.
    let answered = e.entry("other", 2, "queued", "5 hours").await;
    let item = e.item("1 minute").await;
    e.asks(answered, item).await;
    e.exec("update inbox_items set answer = 'ok', answered_at = now()")
        .await;
    // An earlier pause that ended long ago does not make it stuck during the next one.
    e.ended_pause("2 hours").await;
    e.pause().await;
    assert_eq!(e.keys().await, Vec::<String>::new());
    e.nothing_printed();
    e.drop().await;
}

#[tokio::test]
async fn sys176_a_held_entry_is_not_listed_right_after_resume() {
    let e = Env::new().await;
    e.entry("demo", 1, "queued", "5 hours").await;
    e.pause().await;
    e.resume().await;
    assert_eq!(e.keys().await, Vec::<String>::new());
    e.nothing_printed();
    e.drop().await;
}

#[tokio::test]
async fn sys176_a_held_entry_is_listed_30_minutes_after_resume() {
    let e = Env::new().await;
    let entry = e.entry("demo", 1, "queued", "5 hours").await;
    e.pause().await;
    e.resume().await;
    e.resumed("29 minutes").await;
    assert_eq!(e.keys().await, Vec::<String>::new());
    e.resumed("30 minutes").await;
    assert_eq!(e.keys().await, [format!("queue {entry}")]);
    let (code, out) = e.command();
    assert_eq!(code, Some(1), "{out}");
    assert_eq!(out.lines().count(), 1, "{out}");
    e.drop().await;
}

#[tokio::test]
async fn sys176_the_30_minutes_count_from_the_later_of_the_change_and_the_resume() {
    let e = Env::new().await;
    let entry = e.entry("demo", 1, "queued", "2 hours").await;
    // The resume is the later one.
    e.ended_pause("29 minutes").await;
    assert_eq!(e.keys().await, Vec::<String>::new());
    // The change is the later one.
    e.resumed("2 hours").await;
    e.exec("update queue_entries set updated_at = now() - interval '29 minutes'")
        .await;
    assert_eq!(e.keys().await, Vec::<String>::new());
    e.exec("update queue_entries set updated_at = now() - interval '30 minutes'")
        .await;
    assert_eq!(e.keys().await, [format!("queue {entry}")]);
    e.drop().await;
}

#[tokio::test]
async fn sys176_the_30_minutes_count_from_the_last_resume() {
    let e = Env::new().await;
    e.entry("demo", 1, "queued", "8 hours").await;
    // The last resume is neither the first nor the last row.
    e.ended_pause("3 hours").await;
    e.ended_pause("5 minutes").await;
    e.ended_pause("2 hours").await;
    assert_eq!(e.keys().await, Vec::<String>::new());
    e.drop().await;
}

#[tokio::test]
async fn sys176_entries_in_flight_or_waiting_runs_items_and_the_daemon_are_judged_as_before() {
    let e = Env::new().await;
    e.exec(
        "insert into bugs (repo_id, issue_number, title, state) \
         select id, 16, 'b', 'fixing' from repos where name = 'demo'",
    )
    .await;
    e.exec("update daemon_heartbeat set at = now() - interval '1 hour'")
        .await;
    let item = e.item("1 hour").await;
    let run = e
        .id(
            "insert into step_runs (bug_id, step, input_hash, status, started_at) \
             select id, 'fix', 'h', 'running', now() - interval '1 hour' from bugs returning id",
        )
        .await;
    let updating = e.entry("demo", 1, "updating", "3 hours").await;
    let checking = e.entry("other", 2, "checking", "2 hours").await;
    let waiting = e.entry("third", 3, "queued", "1 hour").await;
    let ask = e.item("1 minute").await;
    e.asks(waiting, ask).await;
    // Held: in a repository with nothing in flight in front of it.
    e.entry("third", 4, "queued", "5 hours").await;
    let want = [
        "daemon".to_owned(),
        format!("item {item}"),
        format!("run {run}"),
        format!("queue {updating}"),
        format!("queue {checking}"),
        format!("queue {waiting}"),
    ];
    e.pause().await;
    assert_eq!(e.keys().await, want, "while paused");
    e.resume().await;
    assert_eq!(e.keys().await, want, "right after resume");
    e.drop().await;
}

#[tokio::test]
async fn sys176_a_look_without_the_table_pauses_reads_as_without_a_pause_and_migrates_nothing() {
    let e = Env::new().await;
    let entry = e.entry("demo", 1, "queued", "5 hours").await;
    e.pause().await;
    assert_eq!(e.keys().await, Vec::<String>::new());
    e.exec("drop table pauses").await;
    assert_eq!(e.keys().await, [format!("queue {entry}")]);
    let (code, out) = e.command();
    assert_eq!(code, Some(1), "{out}");
    assert_eq!(out.lines().count(), 1, "{out}");
    assert!(!out.contains("cannot read the database"), "{out}");
    let absent: bool = sqlx::query_scalar("select to_regclass('pauses') is null")
        .fetch_one(&e.pool)
        .await
        .unwrap();
    assert!(absent);
    e.drop().await;
}

#[tokio::test]
async fn sys176_the_observer_closes_the_item_of_an_entry_the_look_no_longer_lists() {
    let e = Env::new().await;
    e.entry("demo", 1, "queued", "1 hour").await;
    let mut memory = Memory::default();
    e.observe(&mut memory).await;
    let item = e
        .id("select id from inbox_items where kind = 'stuck' and answer is null")
        .await;
    e.pause().await;
    let lines = e.observe(&mut memory).await;
    assert!(lines.iter().any(|l| l.ends_with(": cleared")), "{lines:?}");
    assert!(
        lines.last().is_some_and(|l| l.ends_with("stuck: 0")),
        "{lines:?}"
    );
    let answer: Option<String> = sqlx::query_scalar("select answer from inbox_items where id = $1")
        .bind(item)
        .fetch_one(&e.pool)
        .await
        .unwrap();
    assert_eq!(answer.as_deref(), Some("cleared"));
    assert_eq!(e.id("select count(*) from stuck_things").await, 0);
    assert_eq!(e.id("select count(*) from inbox_items").await, 1);
    e.drop().await;
}
