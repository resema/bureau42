//! Story `limits` of feature #230: readings, plan window and usage limit hold are per agent.

mod common;

use b42_store::usage::{RawLimit, Reading, limit_hold, plan_window, record_reading};
use common::TestDb;

const REPO: &str = "insert into repos (name, github) values ('r', 'o/r')";
const BUG: &str = "insert into bugs (repo_id, issue_number, title, state) \
                   select id, 1, 't', 'recorded' from repos";

async fn db() -> TestDb {
    let db = TestDb::migrated().await;
    db.exec(REPO).await.unwrap();
    db.exec(BUG).await.unwrap();
    db
}

/// A running run of `agent`.
async fn run_of(db: &TestDb, agent: &str) -> i64 {
    sqlx::query_scalar(
        "insert into step_runs (bug_id, step, input_hash, status, agent) \
         select id, 'fix', 'h-' || $1, 'running', $1 from bugs returning id",
    )
    .bind(agent)
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

/// A reading of `pct` percent taken `ago` seconds ago, its window an hour from its reset.
async fn reading(db: &TestDb, pct: f64, ago: i64) -> Reading {
    let now: i64 = sqlx::query_scalar("select extract(epoch from now())::bigint")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    Reading {
        at: now - ago,
        five_hour: Some(RawLimit {
            pct,
            resets_at: now + 3600,
        }),
        seven_day: None,
    }
}

#[tokio::test]
async fn a_reading_of_a_run_counts_only_in_the_window_of_the_runs_agent() {
    let db = db().await;
    let claude = reading(&db, 10.0, 60).await;
    record_reading(&db.pool, None, &claude).await.unwrap();
    let other = run_of(&db, "alpha").await;
    let full = reading(&db, 95.0, 10).await;
    record_reading(&db.pool, Some(other), &full).await.unwrap();
    let w = plan_window(&db.pool, 1.0).await.unwrap();
    assert_eq!((w.claude_pct, w.held()), (Some(10.0), false), "{w:?}");
    // One of a Claude run is Claude's.
    let own = run_of(&db, "claude").await;
    let later = reading(&db, 20.0, 5).await;
    record_reading(&db.pool, Some(own), &later).await.unwrap();
    let w = plan_window(&db.pool, 1.0).await.unwrap();
    assert_eq!(w.claude_pct, Some(20.0), "{w:?}");
    db.drop().await;
}

/// The value of the `agent` field in a `Debug` text.
fn agent_of(debug: &str) -> &str {
    debug
        .split_once("agent: ")
        .and_then(|(_, rest)| rest.split([',', '}']).next())
        .unwrap_or_else(|| panic!("no agent is carried: {debug}"))
}

#[tokio::test]
async fn the_plan_window_and_the_limit_hold_carry_the_id_of_their_agent() {
    let db = db().await;
    let w = plan_window(&db.pool, 1.0).await.unwrap();
    assert!(agent_of(&format!("{w:?}")).contains("claude"), "{w:?}");
    let run = run_of(&db, "claude").await;
    sqlx::query(
        "update step_runs set status = 'failed', exit_reason = 'usage-limit', ended_at = now(), \
         limit_reset_at = now() + interval '1 hour' where id = $1",
    )
    .bind(run)
    .execute(&db.pool)
    .await
    .unwrap();
    let hold = limit_hold(&db.pool).await.unwrap().expect("a hold");
    assert!(
        agent_of(&format!("{hold:?}")).contains("claude"),
        "{hold:?}"
    );
    db.drop().await;
}
