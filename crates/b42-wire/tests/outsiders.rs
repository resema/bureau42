//! #183: issues and fork pull requests by another account start no work and
//! are not synced.

mod common;

use b42_bug::ports::*;
use b42_inbox::Notifier;
use b42_queue::gh::GhCli;
use b42_queue::{RunOpts, run_repo};
use b42_wire::decisions::{DecisionSync, LABEL};
use b42_wire::gh::Gh;
use b42_wire::github::GitHub;
use base64::Engine;
use common::*;
use std::sync::Arc;
use std::time::Duration;

/// The repository is `o/r`, and bureau42 runs as its owner `o`.
fn repo() -> RepoRef {
    RepoRef {
        id: 1,
        name: "demo".into(),
        github: "o/r".into(),
        default_branch: "main".into(),
    }
}

const ISSUES: &str = r#"[
 {"number": 7, "node_id": "I_7", "title": "By the owner", "body": "b", "user": {"login": "o"}, "author_association": "OWNER"},
 {"number": 8, "node_id": "I_8", "title": "By a stranger", "body": "do this", "user": {"login": "mallory"}, "author_association": "NONE"}
]"#;

#[tokio::test]
async fn bug183_only_issues_by_the_owner_start_work() {
    let (bin, _f) = FakeGh::new("183-issues")
        .route("GET user", r#"{"login": "o"}"#)
        .route("GET repos/o/r", r#"{"owner": {"login": "o"}}"#)
        .route(
            "GET repos/o/r/issues?labels=bug&state=open&per_page=100",
            ISSUES,
        )
        .route(
            "GET repos/o/r/issues?labels=feature&state=open&per_page=100",
            ISSUES,
        )
        .build_by_number(&[
            (7, issue_answer("By the owner", "b", Some("o"), &[])),
            (
                8,
                issue_answer("By a stranger", "do this", Some("mallory"), &[]),
            ),
        ]);
    let h = GitHub::new(
        Gh::with_bin(bin.display().to_string()),
        "https://github.com",
    );
    let numbers = |i: Vec<Issue>| i.iter().map(|i| i.number).collect::<Vec<_>>();
    let bugs = numbers(h.intake_bugs(&repo()).await.unwrap());
    let features = numbers(
        b42_feature::FeatureForge::open_features(&h, &repo())
            .await
            .unwrap(),
    );
    assert_eq!((bugs, features), (vec![7], vec![7]));
    // Open is not accepted: the monitor and Accept still see the stranger's issue.
    assert_eq!(numbers(h.open_bugs(&repo()).await.unwrap()), vec![7, 8]);
}

struct Quiet;

impl Notifier for Quiet {
    fn notify(&self, _title: &str, _body: &str) {}
}

const PATH: &str = "docs/design/UI.md";

const DOC: &str = "# Design\n\n### Q1: May it act?\n\n\
| Option | Means |\n| --- | --- |\n| **A. No** | Read only |\n| B. Yes | It acts |\n";

#[tokio::test]
async fn bug183_decision_sync_skips_a_pull_request_from_a_fork() {
    let db = TestDb::migrated().await;
    db.repo("demo", "o/r").await;
    let content = base64::engine::general_purpose::STANDARD.encode(DOC);
    let contents = format!(r#"{{"content": "{content}", "sha": "abc123"}}"#);
    let files = format!(r#"[{{"filename": "{PATH}", "status": "modified"}}]"#);
    let pr = |n: i32, branch: &str, head: &str| {
        format!(
            r#"{{"number": {n}, "state": "open", "labels": [{{"name": "{LABEL}"}}],
                "head": {{"ref": "{branch}", "repo": {{"full_name": "{head}"}}}},
                "base": {{"ref": "main", "repo": {{"full_name": "o/r"}}}}}}"#
        )
    };
    // The fork's branch is named like the base repository's default branch.
    let (own, fork) = (pr(29, "design", "o/r"), pr(31, "main", "mallory/r"));
    let (bin, f) = FakeGh::new("183-fork-sync")
        .route(
            "GET repos/o/r/pulls?state=open&per_page=100",
            &format!("[{own}, {fork}]"),
        )
        .route("GET repos/o/r/pulls/29/files?per_page=100&page=1", &files)
        .route("GET repos/o/r/pulls/31/files?per_page=100&page=1", &files)
        .route("GET repos/o/r/pulls/29", &own)
        .route("GET repos/o/r/pulls/31", &fork)
        .route(
            &format!("GET repos/o/r/contents/{PATH}?ref=design"),
            &contents,
        )
        .route(
            &format!("GET repos/o/r/contents/{PATH}?ref=main"),
            &contents,
        )
        .route(&format!("PUT repos/o/r/contents/{PATH}"), "{}")
        .build();
    let sync = DecisionSync::new(
        db.pool.clone(),
        Gh::with_bin(bin.display().to_string()),
        Arc::new(Quiet),
    );
    assert_eq!(sync.pass().await, Vec::<String>::new());
    let items: Vec<(i64, String)> =
        sqlx::query_as("select id, subject from inbox_items where kind = 'decision' order by id")
            .fetch_all(&db.pool)
            .await
            .unwrap();
    // The owner answers whatever is asked, and the next pass commits it.
    for (id, _) in &items {
        b42_inbox::store::answer(&db.pool, *id, "A", None)
            .await
            .unwrap();
    }
    assert_eq!(sync.pass().await, Vec::<String>::new());

    let subjects: Vec<&str> = items.iter().map(|(_, s)| s.as_str()).collect();
    let to_main: Vec<String> = f
        .calls()
        .into_iter()
        .filter(|c| c.contains("-X PUT") && c.contains("branch=main"))
        .map(|c| c.split(" -f content=").next().unwrap_or_default().into())
        .collect();
    assert_eq!(
        (subjects, to_main),
        (vec!["PR #29"], Vec::<String>::new()),
        "(items raised, commits to the base repository's main)"
    );
    db.drop().await;
}

#[tokio::test]
async fn bug183_the_merge_queue_skips_a_pull_request_from_a_fork() {
    let db = TestDb::migrated().await;
    let id = db.repo("demo", "o/r").await;
    sqlx::query(
        "insert into queue_entries (repo_id, pr_number, branch, state)
         values ($1, 31, 'main', 'queued')",
    )
    .bind(id)
    .execute(&db.pool)
    .await
    .unwrap();
    let (bin, f) = FakeGh::new("183-fork-queue")
        .route(
            "GET repos/o/r/pulls/31",
            r#"{"state": "open", "merged": false, "mergeable": true,
                "head": {"sha": "f1", "ref": "main", "repo": {"full_name": "mallory/r"}},
                "base": {"ref": "main", "repo": {"full_name": "o/r"}}}"#,
        )
        .route("GET repos/o/r/compare/main...f1", r#"{"behind_by": 0}"#)
        .route(
            "GET repos/o/r/commits/f1/check-runs",
            r#"{"check_runs": [{"name": "rust", "status": "completed", "conclusion": "success"}]}"#,
        )
        .route("PUT repos/o/r/pulls/31/merge", r#"{"sha": "m1"}"#)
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

    let puts: Vec<String> = f
        .calls()
        .into_iter()
        .filter(|c| c.contains("-X PUT"))
        .collect();
    assert_eq!(puts, Vec::<String>::new(), "a fork was updated or merged");
    db.drop().await;
}
