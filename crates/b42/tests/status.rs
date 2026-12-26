//! `b42 status --line` through the built binary, one private schema per test.

use b42_testdb::TestSchema;
use sqlx::PgPool;
use std::process::{Command, Output};

struct Env {
    pool: PgPool,
    schema: TestSchema,
    url: String,
}

impl Env {
    async fn new() -> Env {
        let schema = TestSchema::create("status").await;
        let url = schema.url.clone();
        let pool = b42_store::connect(&url).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
        Env { pool, schema, url }
    }

    fn line(&self, url: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_b42"))
            .args(["status", "--line"])
            .env("B42_DATABASE_URL", url)
            .output()
            .unwrap()
    }

    async fn drop(self) {
        self.pool.close().await;
        drop(self.schema);
    }
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[tokio::test]
async fn u2_status_line_counts_inbox_and_todays_shipped_with_cost() {
    let e = Env::new().await;
    for _ in 0..2 {
        sqlx::query(
            "insert into inbox_items (kind, subject, title, options) values ('question', 's', 't', '{yes,no}')",
        )
        .execute(&e.pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "insert into inbox_items (kind, subject, title, options, answer) values ('question', 's', 'old', '{yes,no}', 'yes')",
    )
    .execute(&e.pool)
    .await
    .unwrap();
    let repo: i64 =
        sqlx::query_scalar("insert into repos (name, github) values ('r', 'o/r') returning id")
            .fetch_one(&e.pool)
            .await
            .unwrap();
    // Two bugs done today, one done yesterday, one still open.
    let mut ids = vec![];
    for (n, state, ago) in [
        (1, "done", "0 days"),
        (2, "done", "0 days"),
        (3, "done", "2 days"),
        (4, "red", "0 days"),
    ] {
        let id: i64 = sqlx::query_scalar(&format!(
            "insert into bugs (repo_id, issue_number, title, state, updated_at)
             values ($1, $2, 'b', $3, now() - interval '{ago}') returning id"
        ))
        .bind(repo)
        .bind(n)
        .bind(state)
        .fetch_one(&e.pool)
        .await
        .unwrap();
        ids.push(id);
    }
    for (bug, step, pu) in [(0, "reproduce", 0.1), (1, "fix", 0.12), (2, "fix", 5.0)] {
        sqlx::query(
            "insert into step_runs (bug_id, step, input_hash, status, plan_usage)
             values ($1, $2, 'h', 'succeeded', $3::float8)",
        )
        .bind(ids[bug])
        .bind(step)
        .bind(pu)
        .execute(&e.pool)
        .await
        .unwrap();
    }
    let out = e.line(&e.url);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        stdout(&out),
        "daemon ○ stale · 2 need you · 2 shipped 0.22 pu\n"
    );
    e.drop().await;
}

#[tokio::test]
async fn bug137_status_line_counts_todays_shipped_stories_and_their_cost() {
    let e = Env::new().await;
    // One bug done today; stories `a` and `b` shipped today, `old` two days
    // ago, `open` not yet. The run without a story belongs to none of them.
    sqlx::raw_sql(
        "insert into repos (name, github) values ('demo', 'o/demo');
         insert into bugs (repo_id, issue_number, title, state)
             select id, 1, 'b', 'done' from repos;
         insert into features (repo_id, issue_number, title, state)
             select id, 4, 'f', 'building' from repos;
         insert into stories (feature_id, story_id, position, title, after, paths, spec,
                              state, shipped_at)
             select f.id, v.sid, v.pos, v.sid, '{}', '{x.rs}', 's', v.st, v.at
             from features f, (values
                 ('a', 0, 'shipped', now()),
                 ('b', 1, 'shipped', now()),
                 ('old', 2, 'shipped', now() - interval '2 days'),
                 ('open', 3, 'building', null)) v(sid, pos, st, at);
         insert into step_runs (bug_id, step, input_hash, status, plan_usage)
             select id, 'fix', 'h', 'succeeded', 0.11 from bugs;
         insert into step_runs (feature_id, story_id, step, input_hash, status, plan_usage)
             select f.id, v.sid, v.step, v.hash, 'succeeded', v.pu
             from features f, (values
                 ('a', 'test', 'a-test', 0.05),
                 ('a', 'build', 'a-build', 0.07),
                 ('b', 'build', 'b-build', 0.14),
                 ('old', 'build', 'old-build', 5.0),
                 ('open', 'build', 'open-build', 3.0),
                 (null, 'shape', 'shape', 2.0)) v(sid, step, hash, pu);",
    )
    .execute(&e.pool)
    .await
    .unwrap();
    let out = e.line(&e.url);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        stdout(&out),
        "daemon ○ stale · 0 need you · 3 shipped 0.37 pu\n"
    );
    e.drop().await;
}

#[tokio::test]
async fn u2_status_line_never_fails_loudly() {
    let e = Env::new().await;
    // Unreachable database, and no URL at all.
    for url in ["postgres://nobody@127.0.0.1:1/none", "not a url"] {
        let out = e.line(url);
        assert!(out.status.success(), "{out:?}");
        assert_eq!(stdout(&out), "bureau42 ?\n");
        assert!(out.stderr.is_empty());
    }
    let out = Command::new(env!("CARGO_BIN_EXE_b42"))
        .args(["status", "--line"])
        .env_remove("B42_DATABASE_URL")
        .env("B42_DB_KEYCHAIN_ITEM", "bureau42-test-absent")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(stdout(&out), "bureau42 ?\n");
    // A database without the tables.
    sqlx::query("drop table step_runs cascade")
        .execute(&e.pool)
        .await
        .unwrap();
    let out = e.line(&e.url);
    assert!(out.status.success());
    assert_eq!(stdout(&out), "bureau42 ?\n");
    e.drop().await;
}

#[tokio::test]
async fn u3_the_daemon_shows_from_its_heartbeat() {
    let e = Env::new().await;
    let out = e.line(&e.url);
    assert_eq!(
        stdout(&out),
        "daemon ○ stale · 0 need you · 0 shipped 0.00 pu\n"
    );
    b42_store::heartbeat::beat(&e.pool).await.unwrap();
    let out = e.line(&e.url);
    assert_eq!(stdout(&out), "daemon ● · 0 need you · 0 shipped 0.00 pu\n");
    sqlx::query("update daemon_heartbeat set at = now() - interval '11 seconds'")
        .execute(&e.pool)
        .await
        .unwrap();
    let out = e.line(&e.url);
    assert_eq!(
        stdout(&out),
        "daemon ○ stale · 0 need you · 0 shipped 0.00 pu\n"
    );
    e.drop().await;
}

#[tokio::test]
async fn u3_the_snapshot_has_the_open_items_and_the_running_runs() {
    let e = Env::new().await;
    for answer in [None, None, Some("yes")] {
        sqlx::query(
            "insert into inbox_items (kind, subject, title, options, answer) \
             values ('question', 's', 't', '{yes,no}', $1)",
        )
        .bind(answer)
        .execute(&e.pool)
        .await
        .unwrap();
    }
    let repo: i64 = sqlx::query_scalar(
        "insert into repos (name, github) values ('demo', 'o/demo') returning id",
    )
    .fetch_one(&e.pool)
    .await
    .unwrap();
    let bug: i64 = sqlx::query_scalar(
        "insert into bugs (repo_id, issue_number, title, state) values ($1, 23, 'b', 'fixing') returning id",
    )
    .bind(repo)
    .fetch_one(&e.pool)
    .await
    .unwrap();
    for (step, status) in [("reproduce", "succeeded"), ("fix", "running")] {
        sqlx::query(
            "insert into step_runs (bug_id, step, input_hash, status) values ($1, $2, $2, $3)",
        )
        .bind(bug)
        .bind(step)
        .bind(status)
        .execute(&e.pool)
        .await
        .unwrap();
    }
    let s = b42_herdr::tokens::load(&e.pool, "22:31").await.unwrap();
    assert_eq!(s.needs, 2);
    assert_eq!(s.at, "22:31");
    assert_eq!(s.runs.len(), 1);
    assert_eq!(
        (s.runs[0].step.as_str(), s.runs[0].reference.as_str()),
        ("fix", "demo#23")
    );
    e.drop().await;
}
