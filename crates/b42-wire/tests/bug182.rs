//! Bug #182: a CI job GitHub never started is not a judgment on the Test step.

mod common;

use b42_bug::fakes::Fake;
use b42_feature::cut::{Story, load_stories};
use b42_feature::fakes::FakeDesign;
use b42_feature::store;
use b42_feature::story::{Ports, StoryLane, get, state};
use b42_wire::gh::Gh;
use b42_wire::github::GitHub;
use common::*;
use std::sync::Arc;

const REASON: &str = "The job was not started because recent account payments have failed \
     or your spending limit needs to be increased.";

/// What GitHub answers for a commit whose only job it never started: a failed
/// check run with the reason as its annotation, a job without steps, no
/// artifact and no log.
fn not_started() -> FakeGh {
    let checks = r#"{"total_count": 1, "check_runs": [
 {"id": 777, "name": "rust", "status": "completed", "conclusion": "failure",
  "html_url": "https://github.com/o/r/actions/runs/555/job/777",
  "output": {"title": null, "summary": null, "annotations_count": 1}}]}"#;
    let annotations =
        format!(r#"[{{"annotation_level": "failure", "title": "", "message": "{REASON}"}}]"#);
    let runs = r#"{"total_count": 1, "workflow_runs": [
 {"id": 555, "status": "completed", "conclusion": "failure",
  "html_url": "https://github.com/o/r/actions/runs/555"}]}"#;
    let job = r#"{"id": 777, "run_id": 555, "name": "rust", "status": "completed",
  "conclusion": "failure", "steps": []}"#;
    let jobs = format!(r#"{{"total_count": 1, "jobs": [{job}]}}"#);
    let mut gh = FakeGh::new("bug182")
        .route("GET repos/o/r/commits/red0/check-runs?per_page=100", checks)
        .route("GET repos/o/r/actions/runs?head_sha=red0&per_page=20", runs)
        .route("GET repos/o/r/actions/jobs/777", job);
    for query in ["", "?per_page=100"] {
        gh = gh
            .route(
                &format!("GET repos/o/r/check-runs/777/annotations{query}"),
                &annotations,
            )
            .route(
                &format!("GET repos/o/r/actions/runs/555/jobs{query}"),
                &jobs,
            );
    }
    gh
}

#[tokio::test]
async fn bug182_a_ci_job_that_never_started_rejects_no_test_and_tells_the_owner_once() {
    let db = TestDb::migrated().await;
    let repo_id = db.repo("demo", "o/r").await;
    store::insert_new(&db.pool, repo_id, 3, "Export as CSV", "Users want a CSV.")
        .await
        .unwrap();
    let feature_id = store::list(&db.pool).await.unwrap()[0].id;
    sqlx::query("update features set state = 'planned' where id = $1")
        .bind(feature_id)
        .execute(&db.pool)
        .await
        .unwrap();
    let story = Story {
        n: None,
        builds: vec![],
        id: "writer".into(),
        title: "CSV writer".into(),
        after: vec![],
        paths: vec!["src/export/**".into(), "tests/test_export.py".into()],
        spec: "Write rows as CSV.".into(),
        changes_tests: vec![],
    };
    load_stories(&db.pool, feature_id, &[story]).await.unwrap();
    // The Test step has pushed its commit; the story waits for its CI.
    sqlx::query(
        "update stories set state = $2, branch = 'story/3/writer', red_sha = 'red0'
         where feature_id = $1",
    )
    .bind(feature_id)
    .bind(state::TESTING)
    .execute(&db.pool)
    .await
    .unwrap();

    let (bin, _gh) = not_started().build();
    let agents = Arc::new(Fake::default());
    let inbox = Arc::new(FakeDesign::default());
    let lane = StoryLane::new(
        db.pool.clone(),
        Ports {
            code: Arc::new(GitHub::new(
                Gh::with_bin(bin.display().to_string()),
                "https://github.com",
            )),
            runner: agents.clone(),
            queue: agents.clone(),
            inbox: inbox.clone(),
            host: inbox.clone(),
        },
    );

    // Several daemon passes while CI does not run.
    for pass in 1..=3 {
        lane.tick(feature_id, "writer").await.unwrap();
        let s = get(&db.pool, feature_id, "writer").await.unwrap().unwrap();
        assert_eq!(
            (s.state.as_str(), s.retries),
            (state::TESTING, 0),
            "pass {pass}: the story stays at its step and uses no rerun; input: {:?}",
            s.input
        );
    }
    assert_eq!(agents.with(|f| f.runs.len()), 0, "no step runs again");
    let items = inbox.with(|i| i.items.clone());
    assert_eq!(items.len(), 1, "the owner is told once: {items:?}");
    let (_, _, title, body, _) = &items[0];
    assert!(
        title.contains(REASON) || body.contains(REASON),
        "the item gives GitHub's reason: {title}\n{body}"
    );
    db.drop().await;
}
