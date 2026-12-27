//! Bug #159: a usage limit is no failure. The lanes get `PlanWindowHeld` (the work item stays
//! as it is, no Inbox item, no rerun used up), and nothing new starts before the reset time.
//!
//! ASSUMPTION: the form of the transcript line (model `<synthetic>`), and that the fix reports
//! the limit to the lanes the way a held plan window is reported (SYS-38).
mod common;

use b42_agent_claude::ClaudeAgent;
use b42_bug::ports::*;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_wire::agent::AgentRunner;
use common::*;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The limit message with a reset time about two hours from now.
fn hit() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let hour = (now.as_secs() / 3600 + 2) % 24;
    let (h, half) = ((hour + 11) % 12 + 1, if hour < 12 { "am" } else { "pm" });
    format!(
        r#"{{"type":"assistant","message":{{"id":"s1","model":"<synthetic>","role":"assistant","content":[{{"type":"text","text":"You've hit your 5-hour limit · resets {h}{half} (UTC)"}}],"stop_reason":"stop_sequence","usage":{{"input_tokens":0,"output_tokens":0}}}}}}"#
    )
}

#[tokio::test]
async fn bug159_a_usage_limit_holds_the_step_until_the_reset_instead_of_failing_it() {
    let db = TestDb::migrated().await;
    let repo_id = db.repo("demo", "o/r").await;
    b42_testdb::seed_usage_reading(&db.pool, 10.0).await;
    let bug_id: i64 = sqlx::query_scalar(
        "insert into bugs (repo_id, issue_number, title, state) \
         values ($1, 7, 't', 'recorded') returning id",
    )
    .bind(repo_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let root = tmp("usage-limit");
    let (git_base, _bare, _clone) = remote_and_clone(&root);
    let rt = FakeRuntime {
        lines: vec![hit()],
        hang: true,
        ..Default::default()
    };
    let runner = AgentRunner {
        pool: db.pool.clone(),
        runtime: rt.clone(),
        tokens: FakeToken("sk-test-secret".into()),
        agent: Arc::new(ClaudeAgent),
        image: "img".into(),
        runs_dir: root.join("runs"),
        budget_tokens: 5_000_000,
        timeout: Duration::from_secs(5),
        git_base,
    };
    let req = StepRequest {
        repo: RepoRef {
            id: repo_id,
            name: "demo".into(),
            github: "o/r".into(),
            default_branch: "main".into(),
        },
        step: Step::Reproduce,
        bug_id,
        story_id: None,
        prompt: "write a test".into(),
        context_pack: vec![],
        base_branch: "main".into(),
        merge_branch: None,
        handoff: None,
    };

    // The run that hits the limit, then the next pass before the reset.
    for pass in ["the run that hit the limit", "the pass before the reset"] {
        match runner.execute(&req).await {
            Err(e) => assert!(
                e.downcast_ref::<PlanWindowHeld>().is_some(),
                "{pass}: {e:#}"
            ),
            Ok(r) => panic!("{pass}: expected to wait, got {:?}", r.status),
        }
    }
    assert_eq!(rt.starts(), 1, "no new run before the reset time");
    db.drop().await;
}
