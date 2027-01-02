//! Bug #459: a timed-out step is reported only as "ran longer than N s". The
//! report says neither whether the run had committed nor that it ran beside
//! others, so the reason for the timeout cannot be measured from it.
//!
//! ASSUMPTION: the words "not committed", "committed" and "beside" are this
//! test's choice; neither the issue nor the owner fixed a wording.

mod common;

use b42_agent_claude::ClaudeAgent;
use b42_bug::ports::*;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_wire::agent::AgentRunner;
use common::*;
use std::sync::Arc;
use std::time::Duration;

/// Run one step that never ends and return the detail of its timeout.
/// `commits`: the run commits before it hangs. `beside`: another run is
/// running at the same time.
async fn timeout_detail(name: &str, commits: bool, beside: bool) -> String {
    let db = TestDb::migrated().await;
    let repo_id = db.repo("demo", "o/r").await;
    b42_testdb::seed_usage_reading(&db.pool, 10.0).await;
    let mut bugs = Vec::new();
    for issue in [7, 8] {
        let id: i64 = sqlx::query_scalar(
            "insert into bugs (repo_id, issue_number, title, state) \
             values ($1, $2, 't', 'recorded') returning id",
        )
        .bind(repo_id)
        .bind(issue)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        bugs.push(id);
    }
    if beside {
        sqlx::query(
            "insert into step_runs (bug_id, step, input_hash, status, model) \
             values ($1, 'fix', 'h', 'running', 'm')",
        )
        .bind(bugs[1])
        .execute(&db.pool)
        .await
        .unwrap();
    }
    let root = tmp(name);
    let (base, _bare, _clone) = remote_and_clone(&root);
    let rt = FakeRuntime {
        hang: true,
        on_start: Some(Arc::new(move |spec| {
            if commits {
                std::fs::write(spec.work_dir.join("done.txt"), "done\n").unwrap();
                git(&spec.work_dir, &["add", "-A"]);
                git(&spec.work_dir, &["commit", "-m", "Reproduce #7: t"]);
            }
        })),
        ..Default::default()
    };
    let runner = AgentRunner {
        pool: db.pool.clone(),
        runtime: rt,
        tokens: FakeToken("sk-test-secret".into()),
        agent: Arc::new(ClaudeAgent),
        image: "img".into(),
        runs_dir: root.join("runs"),
        budget_tokens: 5_000_000,
        timeout: Duration::from_millis(200),
        git_base: base,
    };
    let req = StepRequest {
        repo: RepoRef {
            id: repo_id,
            name: "demo".into(),
            github: "o/r".into(),
            default_branch: "main".into(),
        },
        step: Step::Reproduce,
        bug_id: bugs[0],
        story_id: None,
        prompt: "write a test".into(),
        context_pack: vec![("issue.md".into(), "Bug #7".into())],
        base_branch: "main".into(),
        merge_branch: None,
        handoff: Some("docs/bugs/7/handoffs/reproduce.md".into()),
    };
    let res = runner.execute(&req).await.unwrap();
    db.drop().await;
    match res.status {
        StepStatus::Failed {
            reason: FailReason::Timeout,
            detail,
        } => detail,
        other => panic!("expected a timeout, got {other:?}"),
    }
}

#[tokio::test]
async fn bug459_a_timeout_says_the_run_had_not_committed() {
    let detail = timeout_detail("bug459-none", false, false).await;
    assert!(detail.contains("not committed"), "{detail}");
}

#[tokio::test]
async fn bug459_a_timeout_says_the_run_had_committed() {
    let detail = timeout_detail("bug459-done", true, false).await;
    assert!(detail.contains("committed"), "{detail}");
    assert!(!detail.contains("not committed"), "{detail}");
}

#[tokio::test]
async fn bug459_a_timeout_says_the_run_ran_beside_others() {
    let detail = timeout_detail("bug459-beside", false, true).await;
    assert!(detail.contains("beside"), "{detail}");
}
