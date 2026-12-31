//! #210: a field GitHub leaves out means "not the owner's", and outsiders'
//! pull requests do not push the owner's off the decision sync.

mod common;

use b42_bug::ports::*;
use b42_inbox::Notifier;
use b42_wire::decisions::{DecisionSync, LABEL};
use b42_wire::gh::Gh;
use b42_wire::github::GitHub;
use base64::Engine;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;
use std::sync::Arc;

const ISSUES: &str = "GET repos/o/r/issues?labels=bug&state=open&per_page=100";
const PULLS: &str = "GET repos/o/r/pulls?state=open&per_page=100";
const PATH: &str = "docs/design/UI.md";
const DOC: &str = "# Design\n\n### Q1: May the board chat act?\n\n\
| Option | Means |\n| --- | --- |\n| **A. No** | It explains |\n| B. Yes | It acts |\n";

struct Silent;

impl Notifier for Silent {
    fn notify(&self, _: &str, _: &str) {}
}

fn owner() -> Value {
    json!({"login": "o", "type": "User"})
}

/// The issues `intake_bugs` takes from a list that holds only `issue`, whose read names the
/// same author. `open_bugs` lists it all the same: open is not accepted.
async fn taken(name: &str, issue: Value) -> Vec<Issue> {
    let read = issue_answer("t", "b", issue["user"]["login"].as_str(), &[]);
    let (bin, _f) = FakeGh::new(name)
        .route(ISSUES, &json!([issue]).to_string())
        .build_by_number(&[(7, read)]);
    let hub = GitHub::new(
        Gh::with_bin(bin.display().to_string()),
        "https://github.com",
    );
    let taken = hub.intake_bugs(&repo()).await.unwrap();
    let open = hub.open_bugs(&repo()).await.unwrap();
    assert_eq!(open.iter().map(|i| i.number).collect::<Vec<_>>(), [7]);
    taken
}

#[tokio::test]
async fn bug210_an_issue_without_a_user_is_not_the_owners() {
    let issue = json!({"number": 7, "title": "t", "body": "b", "node_id": "I_7"});
    assert_eq!(taken("210-user", issue).await, vec![]);
}

#[tokio::test]
async fn bug210_an_issue_without_a_node_id_is_not_the_owners() {
    let issue = json!({"number": 7, "title": "t", "body": "b",
        "user": owner(), "author_association": "OWNER"});
    assert_eq!(taken("210-node", issue).await, vec![]);
}

/// The owner's decision PR #29, its head in the repository `head_repo`.
fn decision_pr(head_repo: Value) -> Value {
    json!({"number": 29, "state": "open", "labels": [{"name": LABEL}],
        "user": owner(), "author_association": "OWNER",
        "head": {"ref": "ui", "repo": head_repo}})
}

/// A fake `gh` that has PR #29 and its document, but no list of PRs.
fn fake(name: &str, pr: &Value) -> FakeGh {
    let content = base64::engine::general_purpose::STANDARD.encode(DOC);
    FakeGh::new(name)
        .route(
            "GET repos/o/r/pulls/29/files?per_page=100&page=1",
            &json!([{"filename": PATH, "status": "added"}]).to_string(),
        )
        .route("GET repos/o/r/pulls/29", &pr.to_string())
        .route(
            &format!("GET repos/o/r/contents/{PATH}?ref=ui"),
            &json!({"content": content, "sha": "abc"}).to_string(),
        )
        .route(&format!("PUT repos/o/r/contents/{PATH}"), "{}")
}

async fn pass(pool: &PgPool, f: FakeGh) -> FakeGh {
    let (bin, f) = f.build();
    let gh = Gh::with_bin(bin.display().to_string());
    DecisionSync::new(pool.clone(), gh, Arc::new(Silent))
        .pass()
        .await;
    f
}

async fn items(pool: &PgPool) -> Vec<i64> {
    sqlx::query_scalar("select id from inbox_items order by id")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn bug210_an_issue_with_a_null_user_is_not_the_owners() {
    let issue = json!({"number": 7, "title": "t", "body": "b", "node_id": "I_7", "user": null});
    assert_eq!(taken("210-null-user", issue).await, vec![]);
}

/// The read of the owner's issue 7, its title renamed by `actor`.
fn renamed_by(actor: Value) -> String {
    let mut v: Value = serde_json::from_str(&issue_answer("t", "b", Some("o"), &[])).unwrap();
    v["data"]["repository"]["issueOrPullRequest"]["timelineItems"]["nodes"] =
        json!([{"createdAt": "2026-12-27T13:00:00Z", "actor": actor}]);
    v.to_string()
}

fn hub_with_edits(name: &str, edits: FakeGh, reads: &[(i32, String)]) -> (GitHub, FakeGh) {
    let issue = json!({"number": 7, "title": "t", "body": "b", "node_id": "I_7",
        "user": owner()});
    let (bin, f) = edits
        .route(ISSUES, &json!([issue]).to_string())
        .build_by_number(reads);
    let hub = GitHub::new(
        Gh::with_bin(bin.display().to_string()),
        "https://github.com",
    );
    assert!(f.calls().is_empty(), "{name}");
    (hub, f)
}

fn repo() -> RepoRef {
    RepoRef {
        id: 1,
        name: "demo".into(),
        github: "o/r".into(),
        default_branch: "main".into(),
    }
}

#[tokio::test]
async fn bug210_an_issue_whose_title_another_account_renamed_is_left_alone() {
    for (actor, numbers) in [
        (owner(), vec![7]),
        (json!({"login": "mallory"}), vec![]),
        (Value::Null, vec![]),
    ] {
        let fake = FakeGh::new("210-title");
        let (hub, f) = hub_with_edits("210-title", fake, &[(7, renamed_by(actor.clone()))]);
        let got: Vec<i32> = hub
            .intake_bugs(&repo())
            .await
            .unwrap()
            .iter()
            .map(|i| i.number)
            .collect();
        assert_eq!(got, numbers, "renamed by {actor}");
        assert!(
            f.calls()
                .iter()
                .any(|c| c.contains("RENAMED_TITLE_EVENT") && c.contains("actor { login }"))
        );
    }
}

#[tokio::test]
async fn bug210_a_failing_edits_query_takes_no_issue() {
    let fake = FakeGh::new("210-edits").fail("POST graphql", 502, "gh: Bad Gateway");
    let (hub, _f) = hub_with_edits("210-edits", fake, &[]);
    let e = hub.intake_bugs(&repo()).await.unwrap_err();
    assert!(format!("{e:#}").contains("502"), "{e:#}");
}

/// A PR answered while its head was in `o/r` gets no commit once the head is elsewhere.
#[tokio::test]
async fn bug210_commit_one_commits_to_no_head_outside_the_repository() {
    for (name, head) in [
        (
            "fork",
            json!({"ref": "ui", "repo": {"full_name": "mallory/r"}}),
        ),
        ("deleted", json!({"ref": "ui", "repo": null})),
        ("absent", json!({"ref": "ui"})),
    ] {
        let db = TestDb::migrated().await;
        db.repo("demo", "o/r").await;
        let own = decision_pr(json!({"full_name": "o/r", "fork": false}));
        let first = fake(&format!("210-{name}"), &own).route(PULLS, &json!([own]).to_string());
        pass(&db.pool, first).await;
        let id = items(&db.pool).await[0];
        b42_inbox::store::answer(&db.pool, id, "A", None)
            .await
            .unwrap();

        let mut now = own.clone();
        now["head"] = head;
        let f = pass(
            &db.pool,
            fake(&format!("210-{name}-2"), &now).route(PULLS, "[]"),
        )
        .await;
        let calls = f.calls();
        assert!(
            calls.iter().any(|c| c.ends_with("repos/o/r/pulls/29")),
            "{name}: the PR was not asked for: {calls:?}"
        );
        assert!(
            !calls.iter().any(|c| c.contains("-X PUT")),
            "{name}: committed"
        );
        db.drop().await;
    }
}

#[tokio::test]
async fn bug210_nothing_is_committed_when_the_head_repository_is_gone() {
    let db = TestDb::migrated().await;
    db.repo("demo", "o/r").await;
    let pr = decision_pr(json!({"full_name": "o/r", "fork": false}));
    pass(
        &db.pool,
        fake("210-head", &pr).route(PULLS, &json!([pr]).to_string()),
    )
    .await;
    let id = items(&db.pool).await[0];
    b42_inbox::store::answer(&db.pool, id, "A", None)
        .await
        .unwrap();

    // GitHub answers `"repo": null` for a deleted fork.
    let gone = decision_pr(Value::Null);
    let f = pass(
        &db.pool,
        fake("210-head2", &gone).route(PULLS, &json!([gone]).to_string()),
    )
    .await;
    let puts: Vec<String> = f
        .calls()
        .into_iter()
        .filter(|c| c.contains("-X PUT"))
        .collect();
    assert_eq!(puts, Vec::<String>::new());
    db.drop().await;
}

#[tokio::test]
async fn bug210_a_decision_pr_past_the_first_100_is_read() {
    let db = TestDb::migrated().await;
    db.repo("demo", "o/r").await;
    let pr = decision_pr(json!({"full_name": "o/r", "fork": false}));
    let others: Vec<Value> = (100..200)
        .map(|n| {
            json!({"number": n, "labels": [], "user": {"login": "x"},
                "head": {"ref": "x", "repo": {"full_name": "x/r", "fork": true}}})
        })
        .collect();
    let others = json!(others).to_string();
    let f = fake("210-page", &pr)
        .route(PULLS, &others)
        .route(&format!("{PULLS}&page=1"), &others)
        .route(&format!("{PULLS}&page=2"), &json!([pr]).to_string());
    pass(&db.pool, f).await;
    assert_eq!(items(&db.pool).await.len(), 1);
    db.drop().await;
}
