mod common;

use b42_agent_claude::ClaudeAgent;
use b42_runner::follow::{follow, render, transcript_path};
use std::time::Duration;

const SAMPLE: &str = include_str!("fixtures/stream_sample.jsonl");

#[test]
fn a_transcript_shows_assistant_text_and_tool_names_and_no_json() {
    let text = render(&ClaudeAgent, SAMPLE);
    assert_eq!(
        text,
        "== session started (claude-sonnet-5-5)\n\
         > I will read the context first.\n  Then the test file.\n\
         -> Read  /context/bug.md\n\
         -> Bash  uv run pytest -x tests/test_model.py\n\
         -> TodoWrite\n\
         == agent finished: success\n"
    );
    assert!(!text.contains('{'));
    assert!(!text.contains("long file content"));
}

#[test]
fn the_usage_spike_transcript_renders_without_error() {
    let spike = include_str!("fixtures/spike_usage.stream.jsonl");
    assert!(render(&ClaudeAgent, spike).ends_with("== agent finished: success\n"));
}

#[tokio::test]
async fn follow_prints_an_ended_run_and_its_end_line() {
    let db = common::test_db().await;
    let runs = std::env::temp_dir().join(format!("b42-follow-{}", std::process::id()));
    let run_id: i64 = sqlx::query_scalar(
        "insert into step_runs (bug_id, step, input_hash, status, exit_reason, model) \
         values ($1, 'fix', 'h', 'failed', 'timeout', 'm') returning id",
    )
    .bind(db.bug_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let path = transcript_path(&runs, run_id);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    // The last line has no newline yet: it still shows once the run is over.
    std::fs::write(&path, SAMPLE.trim_end()).unwrap();

    let mut out = Vec::new();
    follow(
        &ClaudeAgent,
        &db.pool,
        run_id,
        &runs,
        &mut out,
        Duration::from_millis(10),
    )
    .await
    .unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("-> Bash  uv run pytest"));
    assert!(text.contains("== agent finished: success\n"));
    assert!(text.ends_with(&format!("== run {run_id} failed (timeout)\n")));

    let unknown = follow(
        &ClaudeAgent,
        &db.pool,
        999_999,
        &runs,
        &mut Vec::new(),
        Duration::from_millis(10),
    )
    .await;
    assert!(unknown.is_err());
}

#[tokio::test]
async fn follow_picks_up_lines_written_while_the_run_is_running() {
    let db = common::test_db().await;
    let runs = std::env::temp_dir().join(format!("b42-follow-live-{}", std::process::id()));
    let run_id: i64 = sqlx::query_scalar(
        "insert into step_runs (bug_id, step, input_hash, status, model) \
         values ($1, 'fix', 'h2', 'running', 'm') returning id",
    )
    .bind(db.bug_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let path = transcript_path(&runs, run_id);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();

    let pool = db.pool.clone();
    let writer = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(60)).await;
        std::fs::write(&path, SAMPLE).unwrap();
        tokio::time::sleep(Duration::from_millis(60)).await;
        sqlx::query("update step_runs set status = 'succeeded', ended_at = now() where id = $1")
            .bind(run_id)
            .execute(&pool)
            .await
            .unwrap();
    });
    let mut out = Vec::new();
    follow(
        &ClaudeAgent,
        &db.pool,
        run_id,
        &runs,
        &mut out,
        Duration::from_millis(10),
    )
    .await
    .unwrap();
    writer.await.unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("-> Read  /context/bug.md"));
    assert!(text.ends_with(&format!("== run {run_id} succeeded\n")));
}
