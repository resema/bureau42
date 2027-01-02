//! #464: a Check step over its own, smaller budget was reported with the budget of the other
//! steps ("token budget of 8000000 used up (2126207 tokens)").

mod common;

use b42_agent_claude::ClaudeAgent;
use b42_bug::ports::*;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::spec::CHECK_BUDGET_TOKENS;
use b42_wire::agent::AgentRunner;
use common::*;
use std::sync::Arc;
use std::time::Duration;

/// `B42_STEP_BUDGET_TOKENS` of the daemon in the report.
const STEP_BUDGET: u64 = 8_000_000;

/// Run a Check step whose agent uses `tokens` tokens.
async fn check_using(name: &str, tokens: u64) -> StepStatus {
    let db = TestDb::migrated().await;
    let repo_id = db.repo("demo", "o/r").await;
    b42_testdb::seed_usage_reading(&db.pool, 10.0).await;
    let feature_id: i64 = sqlx::query_scalar(
        "insert into features (repo_id, issue_number, title, body, state) \
         values ($1, 7, 't', 'b', 'shaped') returning id",
    )
    .bind(repo_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let root = tmp(name);
    let (base, _bare, _clone) = remote_and_clone(&root);
    let usage = format!(
        r#"{{"type":"assistant","message":{{"id":"msg_1","model":"claude-sonnet-5-6","usage":{{"input_tokens":{tokens},"output_tokens":0}}}}}}"#
    );
    let runner = AgentRunner {
        pool: db.pool.clone(),
        runtime: FakeRuntime::with_lines(vec![
            usage,
            r#"{"type":"result","subtype":"success"}"#.into(),
        ]),
        tokens: FakeToken("sk-test-secret".into()),
        agent: Arc::new(ClaudeAgent),
        image: "img".into(),
        runs_dir: root.join("runs"),
        budget_tokens: STEP_BUDGET,
        timeout: Duration::from_secs(60),
        git_base: base,
    };
    let res = runner
        .execute(&StepRequest {
            repo: RepoRef {
                id: repo_id,
                name: "demo".into(),
                github: "o/r".into(),
                default_branch: "main".into(),
            },
            step: Step::Check,
            bug_id: feature_id,
            story_id: None,
            prompt: "check it".into(),
            context_pack: vec![],
            base_branch: "main".into(),
            merge_branch: None,
            handoff: None,
        })
        .await
        .unwrap();
    db.drop().await;
    res.status
}

#[tokio::test]
async fn a_check_step_below_its_budget_is_not_refused() {
    let status = check_using("bug464-below", CHECK_BUDGET_TOKENS - 1).await;
    assert_eq!(status, StepStatus::Succeeded);
}

#[tokio::test]
async fn a_check_step_over_its_budget_is_refused_naming_that_budget() {
    let status = check_using("bug464-above", 2_126_207).await;
    assert_eq!(
        status,
        StepStatus::Failed {
            reason: FailReason::Budget,
            detail: format!("token budget of {CHECK_BUDGET_TOKENS} used up (2126207 tokens)"),
        }
    );
}
