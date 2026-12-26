//! One pass of the observer (SYS-78, SYS-79) through `b42::observer::pass`, one private schema
//! per test, a fake notifier and no timer.

use b42::observer::{Memory, pass};
use b42_inbox::{Notifier, assert_self_contained};
use b42_testdb::TestSchema;
use sqlx::PgPool;
use sqlx::postgres::PgConnectOptions;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Toasts(Mutex<Vec<(String, String)>>);

impl Notifier for Toasts {
    fn notify(&self, title: &str, body: &str) {
        self.0.lock().unwrap().push((title.into(), body.into()));
    }
}

/// An item of kind `stuck`.
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
struct Raised {
    id: i64,
    subject: String,
    title: String,
    body: String,
    options: Vec<String>,
    answer: Option<String>,
    note: Option<String>,
    repo_id: Option<i64>,
    answered: bool,
}

struct Env {
    pool: PgPool,
    schema: TestSchema,
    toasts: Toasts,
}

impl Env {
    /// A migrated schema: no heartbeat, nothing else.
    async fn new() -> Env {
        let schema = TestSchema::create("observer").await;
        let pool = b42_store::connect(&schema.url).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
        Env {
            pool,
            schema,
            toasts: Toasts::default(),
        }
    }

    /// A migrated schema with a daemon that has just written its heartbeat.
    async fn alive() -> Env {
        let e = Env::new().await;
        e.beat().await;
        e
    }

    async fn beat(&self) {
        b42_store::heartbeat::beat(&self.pool).await.unwrap();
    }

    /// One pass on this schema. Every line is one line without control characters, and the last
    /// is the sign of life with the time and `stuck` as its number. Returns the lines before it.
    async fn pass(&self, memory: &mut Memory, stuck: usize) -> Vec<String> {
        let url = self.schema.url.clone();
        let before = self.now().await;
        let mut lines = pass(move || Ok(url.parse()?), memory, &self.toasts).await;
        let after = self.now().await;
        for line in &lines {
            assert!(!line.chars().any(char::is_control), "{line:?}");
        }
        let sign = lines.pop().expect("a sign of life");
        let time = [before, after]
            .into_iter()
            .find(|t| sign.contains(t.as_str()))
            .unwrap_or_else(|| panic!("no time of now in the sign of life: {sign:?}"));
        let rest = sign.replacen(&time, " ", 1);
        let numbers: Vec<&str> = rest
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty() && w.chars().all(|c| c.is_ascii_digit()))
            .collect();
        assert_eq!(numbers, [stuck.to_string()], "{sign:?} after {lines:?}");
        lines
    }

    /// The database's time of now, as a line shows it.
    async fn now(&self) -> String {
        self.shown("select now()").await
    }

    /// A time as a line shows it, in the host's zone.
    async fn shown(&self, sql: &str) -> String {
        sqlx::query_scalar(&format!(
            "select to_char(({sql}) at time zone \
             coalesce((select name from pg_timezone_names where name = $1), 'UTC'), \
             'YYYY-MM-DD HH24:MI')"
        ))
        .bind(b42_store::heartbeat::local_zone())
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn exec(&self, sql: &str) {
        sqlx::raw_sql(sql).execute(&self.pool).await.unwrap();
    }

    async fn id(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    async fn yes(&self, sql: &str) -> bool {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    async fn heartbeat_age(&self, age: &str) {
        self.exec(&format!(
            "update daemon_heartbeat set at = now() - interval '{age}'"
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
        b42_inbox::store::answer(&self.pool, item, "ok", None)
            .await
            .unwrap();
    }

    /// The repository `demo` with the bug `demo#16`.
    async fn things(&self) {
        self.exec(
            "insert into repos (name, github) values ('demo', 'o/demo');
             insert into bugs (repo_id, issue_number, title, state)
                 select id, 16, 'b', 'fixing' from repos;",
        )
        .await;
    }

    /// A running step of the bug.
    async fn run(&self, age: &str) -> i64 {
        self.id(&format!(
            "insert into step_runs (bug_id, step, input_hash, status, started_at) \
             select id, 'fix', 'h', 'running', now() - interval '{age}' from bugs returning id"
        ))
        .await
    }

    /// A queue entry that nothing holds: `demo PR <pr>`.
    async fn entry(&self, pr: i32, age: &str) -> i64 {
        self.id(&format!(
            "insert into queue_entries (repo_id, pr_number, branch, state, created_at, updated_at) \
             select id, {pr}, 'b{pr}', 'queued', now() - interval '3 hours', \
                    now() - interval '{age}' from repos returning id"
        ))
        .await
    }

    /// The observer's items, oldest first.
    async fn raised(&self) -> Vec<Raised> {
        sqlx::query_as(
            "select id, subject, title, body, options, answer, note, repo_id, \
                    answered_at is not null as answered \
             from inbox_items where kind = 'stuck' order by id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    /// `key` and item of each row of `stuck_things`, by key.
    async fn rows(&self) -> Vec<(String, i64)> {
        sqlx::query_as("select key, inbox_item_id from stuck_things order by key")
            .fetch_all(&self.pool)
            .await
            .unwrap()
    }

    fn toasts(&self) -> Vec<(String, String)> {
        self.toasts.0.lock().unwrap().clone()
    }

    /// Every row of every table of the schema but the observer's: its items and `stuck_things`.
    async fn others(&self) -> Vec<(String, String)> {
        let tables: Vec<String> = sqlx::query_scalar(
            "select tablename::text from pg_tables \
             where schemaname = current_schema() and tablename <> 'stuck_things' order by 1",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap();
        let mut all = vec![];
        for t in tables {
            let own = if t == "inbox_items" {
                "where x.kind <> 'stuck'"
            } else {
                ""
            };
            let rows: String = sqlx::query_scalar(&format!(
                "select coalesce(string_agg(x::text, E'\\n' order by x::text), '') \
                 from \"{t}\" x {own}"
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

/// A line about `reference` becoming stuck.
fn became(line: &str, reference: &str) {
    assert!(line.contains(reference), "{line:?}");
    assert!(!line.contains("cleared"), "{line:?}");
}

/// A line about `reference` having cleared.
fn cleared(line: &str, reference: &str) {
    assert!(line.contains(reference), "{line:?}");
    assert!(line.contains("cleared"), "{line:?}");
}

/// The one line of a pass that cannot read the database.
fn unreadable(lines: &[String]) -> &str {
    assert_eq!(lines.len(), 1, "{lines:?}");
    let line = &lines[0];
    assert!(line.contains("cannot read the database"), "{line:?}");
    assert!(!line.contains("cleared"), "{line:?}");
    assert!(!line.chars().any(char::is_control), "{line:?}");
    line
}

/// An item of the observer that is still open, offers only `ok` and says all by itself.
fn open_item(item: &Raised, subject: &str) {
    assert_eq!(item.subject, subject, "{item:?}");
    assert_eq!(item.options, ["ok"], "{item:?}");
    assert_eq!((&item.answer, item.answered), (&None, false), "{item:?}");
    assert_eq!(item.repo_id, None, "{item:?}");
    assert!(!item.title.trim().is_empty(), "{item:?}");
    assert!(!item.title.chars().any(char::is_control), "{item:?}");
    assert!(
        format!("{}\n{}", item.title, item.body).contains(subject),
        "{item:?}"
    );
    assert_self_contained(&item.body);
}

/// An item the observer closed because its thing cleared.
fn closed_item(item: &Raised) {
    assert_eq!(item.answer.as_deref(), Some("cleared"), "{item:?}");
    assert_eq!(item.options, ["ok", "cleared"], "{item:?}");
    assert!(item.answered, "{item:?}");
    assert!(
        item.note.as_deref().is_some_and(|n| !n.trim().is_empty()),
        "{item:?}"
    );
}

#[tokio::test]
async fn scenario_the_observer_shows_that_it_is_alive() {
    let e = Env::alive().await;
    let mut memory = Memory::default();
    for _ in 0..3 {
        assert_eq!(e.pass(&mut memory, 0).await, Vec::<String>::new());
    }
    assert!(e.raised().await.is_empty());
    assert!(e.rows().await.is_empty());
    assert!(e.toasts().is_empty());
    e.drop().await;
}

#[tokio::test]
async fn scenario_a_hanging_daemon() {
    let e = Env::alive().await;
    let mut memory = Memory::default();
    e.heartbeat_age("4 minutes").await;
    let lines = e.pass(&mut memory, 1).await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    became(&lines[0], "daemon");

    let items = e.raised().await;
    assert_eq!(items.len(), 1, "{items:?}");
    let item = &items[0];
    open_item(item, "daemon");
    let since = e.shown("select at from daemon_heartbeat").await;
    assert!(item.body.contains(&since), "{since}: {item:?}");
    assert!(item.body.contains("b42 down"), "{item:?}");
    assert!(item.body.contains("b42 up"), "{item:?}");
    assert_eq!(e.rows().await, [("daemon".to_owned(), item.id)]);
    assert!(
        e.yes("select since = (select at from daemon_heartbeat) from stuck_things")
            .await
    );
    let toasts = e.toasts();
    assert_eq!(toasts.len(), 1, "{toasts:?}");
    assert!(
        format!("{} {}", toasts[0].0, toasts[0].1).contains("daemon"),
        "{toasts:?}"
    );

    // It stays stuck: only the sign of life, and no second item.
    assert_eq!(e.pass(&mut memory, 1).await, Vec::<String>::new());
    assert_eq!(e.raised().await, items);
    assert_eq!(e.toasts().len(), 1);
    e.drop().await;
}

#[tokio::test]
async fn scenario_the_daemon_comes_back() {
    let e = Env::alive().await;
    let mut memory = Memory::default();
    e.heartbeat_age("4 minutes").await;
    e.pass(&mut memory, 1).await;
    e.beat().await;
    let lines = e.pass(&mut memory, 0).await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    cleared(&lines[0], "daemon");
    let items = e.raised().await;
    assert_eq!(items.len(), 1, "{items:?}");
    closed_item(&items[0]);
    assert!(e.rows().await.is_empty());
    assert_eq!(e.toasts().len(), 1);
    // Said once.
    assert_eq!(e.pass(&mut memory, 0).await, Vec::<String>::new());
    assert_eq!(e.raised().await, items);
    e.drop().await;
}

#[tokio::test]
async fn scenario_a_waiting_question_raises_no_second_item() {
    let e = Env::alive().await;
    let mut memory = Memory::default();
    let item = e.item("question", "demo#99", "9 minutes").await;
    assert_eq!(e.pass(&mut memory, 0).await, Vec::<String>::new());
    e.exec(&format!(
        "update inbox_items set created_at = now() - interval '10 minutes' where id = {item}"
    ))
    .await;
    let lines = e.pass(&mut memory, 1).await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    became(&lines[0], "demo#99");
    assert_eq!(e.pass(&mut memory, 1).await, Vec::<String>::new());
    assert!(e.raised().await.is_empty());
    assert!(e.rows().await.is_empty());
    assert!(e.toasts().is_empty());

    e.answer(item).await;
    let lines = e.pass(&mut memory, 0).await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    cleared(&lines[0], "demo#99");
    assert!(e.raised().await.is_empty());
    e.drop().await;
}

#[tokio::test]
async fn scenario_the_observer_cannot_read_the_database() {
    let e = Env::alive().await;
    let mut memory = Memory::default();
    e.heartbeat_age("4 minutes").await;
    e.pass(&mut memory, 1).await;
    let items = e.raised().await;
    let rows = e.rows().await;
    // The daemon is back, but the observer cannot see it.
    e.beat().await;

    let url = "postgres://nobody:sekret-in-url@127.0.0.1:1/none";
    let lines = pass(move || Ok(url.parse()?), &mut memory, &e.toasts).await;
    assert!(!unreadable(&lines).contains("sekret-in-url"), "{lines:?}");
    let lines = pass(
        || Err(anyhow::anyhow!("no password\nin the Keychain")),
        &mut memory,
        &e.toasts,
    )
    .await;
    unreadable(&lines);

    assert_eq!(e.raised().await, items);
    assert_eq!(e.rows().await, rows);
    assert_eq!(e.toasts().len(), 1);
    // The memory was kept: the next good pass says that the daemon cleared.
    let lines = e.pass(&mut memory, 0).await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    cleared(&lines[0], "daemon");
    e.drop().await;
}

#[tokio::test]
async fn an_unreadable_pass_keeps_the_memory_of_what_is_still_stuck() {
    let e = Env::alive().await;
    let mut memory = Memory::default();
    e.heartbeat_age("4 minutes").await;
    e.pass(&mut memory, 1).await;
    let lines = pass(|| Err(anyhow::anyhow!("down")), &mut memory, &e.toasts).await;
    unreadable(&lines);
    assert_eq!(e.pass(&mut memory, 1).await, Vec::<String>::new());
    e.drop().await;
}

#[tokio::test]
async fn a_database_that_does_not_answer_is_given_up_within_10_seconds() {
    // Accepts the connection (the kernel does) and never says a word.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = silent.local_addr().unwrap().port();
    let toasts = Toasts::default();
    let start = Instant::now();
    let lines = pass(
        move || Ok(format!("postgres://nobody@127.0.0.1:{port}/none").parse()?),
        &mut Memory::default(),
        &toasts,
    )
    .await;
    let took = start.elapsed();
    unreadable(&lines);
    assert!(took < Duration::from_secs(14), "{took:?}");
}

#[tokio::test]
async fn a_way_to_connect_that_does_not_return_is_given_up_within_10_seconds() {
    let toasts = Toasts::default();
    let start = Instant::now();
    let lines = pass(
        || {
            // As a Keychain that does not answer.
            std::thread::sleep(Duration::from_secs(16));
            Err(anyhow::anyhow!("too late"))
        },
        &mut Memory::default(),
        &toasts,
    )
    .await;
    let took = start.elapsed();
    unreadable(&lines);
    assert!(took < Duration::from_secs(14), "{took:?}");
}

#[tokio::test]
async fn each_pass_connects_anew_and_closes() {
    let e = Env::alive().await;
    e.heartbeat_age("4 minutes").await;
    let name = format!("pass_{}", e.schema.name);
    let calls = std::sync::Arc::new(AtomicUsize::new(0));
    let mut memory = Memory::default();
    for n in 1..=2 {
        let (url, app, calls_in) = (e.schema.url.clone(), name.clone(), calls.clone());
        pass(
            move || {
                calls_in.fetch_add(1, Ordering::SeqCst);
                Ok(url.parse::<PgConnectOptions>()?.application_name(&app))
            },
            &mut memory,
            &e.toasts,
        )
        .await;
        assert_eq!(calls.load(Ordering::SeqCst), n);
        // The server ends a closed connection's process a moment later.
        let mut open = i64::MAX;
        for _ in 0..50 {
            open = sqlx::query_scalar(
                "select count(*) from pg_stat_activity where application_name = $1",
            )
            .bind(&name)
            .fetch_one(&e.pool)
            .await
            .unwrap();
            if open == 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(open, 0);
    }
    assert_eq!(e.raised().await.len(), 1);
    e.drop().await;
}

#[tokio::test]
async fn one_item_per_stuck_daemon_step_and_entry_also_across_a_new_memory() {
    let e = Env::alive().await;
    e.things().await;
    e.heartbeat_age("4 minutes").await;
    let run = e.run("1 hour").await;
    let entry = e.entry(7, "1 hour").await;
    let others = e.others().await;

    let lines = e.pass(&mut Memory::default(), 3).await;
    assert_eq!(lines.len(), 3, "{lines:?}");
    for (line, name) in lines.iter().zip(["daemon", "demo#16", "demo PR 7"]) {
        became(line, name);
    }
    let items = e.raised().await;
    assert_eq!(items.len(), 3, "{items:?}");
    let item = |subject: &str| {
        let found = items.iter().find(|i| i.subject == subject);
        let found = found.unwrap_or_else(|| panic!("no item about {subject}: {items:?}"));
        open_item(found, subject);
        found
    };
    let daemon = item("daemon");
    let step = item("demo#16");
    let queue = item("demo PR 7");

    // Each body says since when and what the owner can do.
    let started = e.shown("select started_at from step_runs").await;
    assert!(step.body.contains(&started), "{step:?}");
    assert!(step.body.contains("repairs nothing"), "{step:?}");
    assert!(step.body.contains("pane"), "{step:?}");
    let updated = e.shown("select updated_at from queue_entries").await;
    assert!(queue.body.contains(&updated), "{queue:?}");
    assert!(queue.body.contains("repairs nothing"), "{queue:?}");
    assert!(queue.body.contains("PRs pane"), "{queue:?}");

    assert_eq!(
        e.rows().await,
        [
            ("daemon".to_owned(), daemon.id),
            (format!("queue {entry}"), queue.id),
            (format!("run {run}"), step.id),
        ]
    );
    assert_eq!(e.toasts().len(), 3);
    // The observer writes only its own items and stuck_things.
    assert_eq!(e.others().await, others);

    // A new supervisor shows all that is stuck and raises nothing again.
    let lines = e.pass(&mut Memory::default(), 3).await;
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!(e.raised().await, items);
    assert_eq!(e.toasts().len(), 3);
    assert_eq!(e.others().await, others);
    e.drop().await;
}

#[tokio::test]
async fn an_answered_item_is_not_raised_again_while_the_thing_stays_stuck() {
    let e = Env::alive().await;
    e.things().await;
    e.run("1 hour").await;
    let mut memory = Memory::default();
    e.pass(&mut memory, 1).await;
    e.answer(e.raised().await[0].id).await;
    let items = e.raised().await;
    let rows = e.rows().await;

    assert_eq!(e.pass(&mut memory, 1).await, Vec::<String>::new());
    e.pass(&mut Memory::default(), 1).await;
    assert_eq!(e.raised().await, items);
    assert_eq!(e.rows().await, rows);
    assert_eq!(e.toasts().len(), 1);

    // It clears: the answer stays the owner's, the row goes.
    e.exec("update step_runs set status = 'succeeded'").await;
    let lines = e.pass(&mut memory, 0).await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    cleared(&lines[0], "demo#16");
    assert_eq!(e.raised().await, items);
    assert!(e.rows().await.is_empty());
    e.drop().await;
}

#[tokio::test]
async fn a_thing_that_cleared_and_gets_stuck_again_raises_a_new_item() {
    let e = Env::alive().await;
    e.things().await;
    let entry = e.entry(7, "1 hour").await;
    let mut memory = Memory::default();
    e.pass(&mut memory, 1).await;
    e.exec("update queue_entries set updated_at = now()").await;
    let lines = e.pass(&mut memory, 0).await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    cleared(&lines[0], "demo PR 7");
    closed_item(&e.raised().await[0]);
    assert!(e.rows().await.is_empty());

    e.exec("update queue_entries set updated_at = now() - interval '45 minutes'")
        .await;
    let lines = e.pass(&mut memory, 1).await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    became(&lines[0], "demo PR 7");
    let items = e.raised().await;
    assert_eq!(items.len(), 2, "{items:?}");
    closed_item(&items[0]);
    open_item(&items[1], "demo PR 7");
    assert_eq!(e.rows().await, [(format!("queue {entry}"), items[1].id)]);
    assert_eq!(e.toasts().len(), 2);
    e.drop().await;
}

#[tokio::test]
async fn the_same_key_stuck_since_another_time_is_closed_and_raised_anew() {
    let e = Env::alive().await;
    let mut memory = Memory::default();
    e.heartbeat_age("10 minutes").await;
    e.pass(&mut memory, 1).await;
    // It beat in between and hangs again, without a pass that saw it alive.
    e.heartbeat_age("3 minutes").await;
    pass_again(&e, &mut memory).await;
    let items = e.raised().await;
    assert_eq!(items.len(), 2, "{items:?}");
    closed_item(&items[0]);
    open_item(&items[1], "daemon");
    assert_eq!(e.rows().await, [("daemon".to_owned(), items[1].id)]);
    assert!(
        e.yes("select since = (select at from daemon_heartbeat) from stuck_things")
            .await
    );
    e.drop().await;
}

/// One pass on `e` whose lines the caller does not check.
async fn pass_again(e: &Env, memory: &mut Memory) {
    let url = e.schema.url.clone();
    pass(move || Ok(url.parse()?), memory, &e.toasts).await;
}

#[tokio::test]
async fn a_daemon_that_never_wrote_a_heartbeat_raises_one_item() {
    let e = Env::new().await;
    let mut memory = Memory::default();
    let lines = e.pass(&mut memory, 1).await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    became(&lines[0], "no heartbeat yet");
    let items = e.raised().await;
    assert_eq!(items.len(), 1, "{items:?}");
    open_item(&items[0], "daemon");
    assert!(e.yes("select since is null from stuck_things").await);
    e.pass(&mut Memory::default(), 1).await;
    assert_eq!(e.raised().await, items);

    e.beat().await;
    pass_again(&e, &mut memory).await;
    closed_item(&e.raised().await[0]);
    assert!(e.rows().await.is_empty());
    e.drop().await;
}

#[tokio::test]
async fn no_item_about_an_inbox_item_or_a_waiting_step_or_entry() {
    let e = Env::alive().await;
    e.things().await;
    let run = e.run("1 hour").await;
    let entry = e.entry(7, "1 hour").await;
    e.item("question", "old question", "1 hour").await;
    let permission = e
        .item("permission", &format!("run {run}"), "1 minute")
        .await;
    let ask = e.item("question", "ask", "1 minute").await;
    e.exec(&format!(
        "update queue_entries set ask_item_id = {ask} where id = {entry}"
    ))
    .await;

    let mut memory = Memory::default();
    let lines = e.pass(&mut memory, 3).await;
    assert_eq!(lines.len(), 3, "{lines:?}");
    for (line, name) in lines.iter().zip(["old question", "demo#16", "demo PR 7"]) {
        became(line, name);
    }
    assert!(e.raised().await.is_empty());
    assert!(e.rows().await.is_empty());
    assert!(e.toasts().is_empty());

    // Once they wait no more, the step and the entry get an item each.
    e.answer(permission).await;
    e.answer(ask).await;
    pass_again(&e, &mut memory).await;
    let mut subjects: Vec<String> = e.raised().await.into_iter().map(|i| i.subject).collect();
    subjects.sort();
    assert_eq!(subjects, ["demo PR 7", "demo#16"]);
    e.drop().await;
}

#[tokio::test]
async fn a_pass_shows_what_became_stuck_then_what_cleared_then_the_sign_of_life() {
    let e = Env::alive().await;
    e.things().await;
    e.run("1 hour").await;
    let mut memory = Memory::default();
    e.pass(&mut memory, 1).await;
    e.exec("update step_runs set status = 'succeeded'").await;
    e.entry(7, "1 hour").await;
    let lines = e.pass(&mut memory, 1).await;
    assert_eq!(lines.len(), 2, "{lines:?}");
    became(&lines[0], "demo PR 7");
    cleared(&lines[1], "demo#16");
    e.drop().await;
}

#[tokio::test]
async fn lines_and_titles_hold_no_control_characters() {
    let e = Env::alive().await;
    let item = e
        .item(
            "question",
            "bad\nsub\r\u{1b}[31mject\t\u{7}\u{9b}end",
            "1 hour",
        )
        .await;
    let mut memory = Memory::default();
    // `pass` checks every line.
    let lines = e.pass(&mut memory, 1).await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("bad") && lines[0].contains("end"),
        "{lines:?}"
    );
    e.answer(item).await;
    let lines = e.pass(&mut memory, 0).await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("cleared"), "{lines:?}");
    e.drop().await;
}

#[tokio::test]
async fn a_deploy_that_excuses_the_daemon_leaves_its_row_and_item() {
    let e = Env::alive().await;
    let mut memory = Memory::default();
    e.heartbeat_age("4 minutes").await;
    e.pass(&mut memory, 1).await;
    let items = e.raised().await;
    let rows = e.rows().await;
    e.exec("insert into deploy_hold (id, sha, since) values (1, 'abc', now())")
        .await;
    for mut memory in [memory, Memory::default()] {
        let lines = e.pass(&mut memory, 0).await;
        assert!(lines.iter().all(|l| !l.contains("cleared")), "{lines:?}");
        assert_eq!(e.raised().await, items);
        assert_eq!(e.rows().await, rows);
    }
    // The deploy is over and the daemon is still silent: the same item, no second one.
    e.exec("delete from deploy_hold").await;
    e.pass(&mut Memory::default(), 1).await;
    assert_eq!(e.raised().await, items);
    assert_eq!(e.rows().await, rows);
    assert_eq!(e.toasts().len(), 1);
    e.drop().await;
}

#[tokio::test]
async fn an_item_and_its_row_are_written_together_or_not_at_all() {
    let e = Env::alive().await;
    e.heartbeat_age("4 minutes").await;
    e.exec("alter table stuck_things add constraint refuse check (false)")
        .await;
    let mut memory = Memory::default();
    pass_again(&e, &mut memory).await;
    assert!(e.raised().await.is_empty());
    assert!(e.rows().await.is_empty());
    assert!(e.toasts().is_empty());

    e.exec("alter table stuck_things drop constraint refuse")
        .await;
    pass_again(&e, &mut memory).await;
    let items = e.raised().await;
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(e.rows().await, [("daemon".to_owned(), items[0].id)]);
    assert_eq!(e.toasts().len(), 1);
    e.drop().await;
}

#[tokio::test]
async fn the_stuck_look_does_not_count_the_observers_items() {
    let e = Env::alive().await;
    e.things().await;
    e.run("1 hour").await;
    let mut memory = Memory::default();
    e.pass(&mut memory, 1).await;
    assert_eq!(e.raised().await.len(), 1);
    e.exec("update inbox_items set created_at = now() - interval '1 hour'")
        .await;
    let mut conn = e.pool.acquire().await.unwrap();
    let look = b42::stuck::look(&mut conn).await.unwrap();
    drop(conn);
    assert_eq!(look.stuck.len(), 1, "{look:?}");
    assert_eq!(look.stuck[0].kind, b42::stuck::Kind::Step);
    // Nor does the observer.
    assert_eq!(e.pass(&mut memory, 1).await, Vec::<String>::new());
    assert_eq!(e.raised().await.len(), 1);
    e.drop().await;
}
