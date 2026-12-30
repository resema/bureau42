//! Bug #223: a CI job GitHub never started counts as red code.

mod common;

use b42_bug::ports::{CiStatus, CodeHost, RepoRef};
use b42_queue::{GhCli, RunOpts, run_repo};
use b42_wire::gh::Gh;
use b42_wire::github::GitHub;
use common::*;
use std::time::Duration;

const BILLING: &str = "The job was not started because recent account payments have failed \
     or your spending limit needs to be increased.";

/// A commit whose only job has no step: check run 777 of workflow run 555,
/// both ended with `conclusion`, the check run annotated with `reason`.
fn refused(name: &str, sha: &str, conclusion: &str, reason: &str) -> FakeGh {
    let url = "https://github.com/o/r/actions/runs/555";
    let checks = format!(
        r#"{{"total_count": 1, "check_runs": [{{"id": 777, "name": "markdown",
 "status": "completed", "conclusion": "{conclusion}",
 "html_url": "{url}/job/777"}}]}}"#
    );
    let runs = format!(
        r#"{{"total_count": 1, "workflow_runs": [{{"id": 555, "status": "completed",
 "conclusion": "{conclusion}", "html_url": "{url}"}}]}}"#
    );
    let job = format!(
        r#"{{"id": 777, "run_id": 555, "name": "markdown", "status": "completed",
 "conclusion": "{conclusion}", "steps": []}}"#
    );
    let notes = format!(r#"[{{"annotation_level": "failure", "message": "{reason}"}}]"#);
    let commit = format!("repos/o/r/commits/{sha}/check-runs");
    FakeGh::new(name)
        // The queue passes `per_page` as a field, the lanes in the path.
        .route(&format!("GET {commit}"), &checks)
        .route(&format!("GET {commit}?per_page=100"), &checks)
        .route(
            &format!("GET repos/o/r/actions/runs?head_sha={sha}&per_page=20"),
            &runs,
        )
        .route("GET repos/o/r/actions/jobs/777", &job)
        .route(
            "GET repos/o/r/check-runs/777/annotations?per_page=100",
            &notes,
        )
}

/// A `retry` queues the pull request again while the check of the refused
/// attempt is still there: GitHub does not run it again by itself.
#[tokio::test]
async fn bug223_the_queue_reruns_a_refused_job_instead_of_waiting_on_its_old_check() {
    let db = TestDb::migrated().await;
    let repo_id = db.repo("demo", "o/r").await;
    sqlx::query(
        "insert into queue_entries (repo_id, pr_number, branch, state)
         values ($1, 7, '', 'queued')",
    )
    .bind(repo_id)
    .execute(&db.pool)
    .await
    .unwrap();

    let pr = r#"{"state": "open", "merged": false, "mergeable": true,
 "head": {"sha": "h1", "ref": "story/201/x", "repo": {"full_name": "o/r"}},
 "base": {"ref": "main", "repo": {"full_name": "o/r"}}}"#;
    let (bin, gh) = refused("bug223-queue", "h1", "failure", BILLING)
        .route("GET repos/o/r/pulls/7", pr)
        .route(
            "GET repos/o/r/compare/main...h1",
            r#"{"behind_by": 0, "files": []}"#,
        )
        .route("POST repos/o/r/actions/runs/555/rerun-failed-jobs", "{}")
        .route("run rerun 555", "")
        .build();
    let forge = GhCli {
        gh: Gh::with_bin(bin.display().to_string()),
        ..GhCli::default()
    };
    let opts = RunOpts {
        poll: Duration::from_millis(5),
        timeout: Duration::from_millis(100),
    };
    run_repo(&db.pool, &forge, "demo", &opts).await.unwrap();

    let (state, detail): (String, String) =
        sqlx::query_as("select state, detail from queue_entries")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_ne!(state, "failed", "a refused job is not red code: {detail}");
    let calls = gh.calls();
    assert!(
        calls.iter().any(|c| {
            c.contains("-X POST repos/o/r/actions/runs/555/rerun-failed-jobs")
                || c.starts_with("run rerun 555 ")
        }),
        "the refused job is run again; entry: {state} ({detail}); calls: {calls:#?}"
    );
    db.drop().await;
}

/// GitHub also ends a job it never started as `cancelled`, for example when
/// no runner takes it.
#[tokio::test]
async fn bug223_a_cancelled_job_without_a_step_did_not_start() {
    const NO_RUNNER: &str = "The job was not acquired by Runner of type hosted \
         even after multiple attempts";
    let (bin, _gh) = refused("bug223-cancelled", "c1", "cancelled", NO_RUNNER).build();
    let host = GitHub::new(
        Gh::with_bin(bin.display().to_string()),
        "https://github.com",
    );
    let repo = RepoRef {
        id: 1,
        name: "demo".into(),
        github: "o/r".into(),
        default_branch: "main".into(),
    };

    let status = host.ci_status(&repo, "c1").await.unwrap();

    assert!(
        matches!(&status, CiStatus::NotStarted { reason, .. } if reason == NO_RUNNER),
        "want NotStarted with GitHub's reason, got {status:?}"
    );
}
