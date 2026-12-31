//! SYS-144: a pass closes the open question items of work that is dropped or done, or whose
//! issue is closed (arc42 06 "Work that is dropped").

mod common;

use anyhow::{Result, bail};
use async_trait::async_trait;
use b42_bug::fakes::Fake;
use b42_bug::ports::{Issue, IssueForge, RepoRef, Step};
use b42_bug::question::{Work, gate, record};
use b42_wire::gh::Gh;
use b42_wire::github::GitHub;
use b42_wire::question::withdraw;
use common::{FakeGh, TestDb};
use std::collections::HashSet;
use std::sync::Mutex;

const GITHUB: &str = "o/r";

/// A forge that knows which issues are closed and which cannot be read.
#[derive(Default)]
struct Forge {
    /// (owner/name, issue)
    closed: HashSet<(String, i32)>,
    unreadable: HashSet<(String, i32)>,
    read: Mutex<Vec<(String, i32)>>,
}

impl Forge {
    fn closed(issues: &[i32]) -> Forge {
        Forge {
            closed: issues.iter().map(|i| (GITHUB.into(), *i)).collect(),
            ..Forge::default()
        }
    }
}

#[async_trait]
impl IssueForge for Forge {
    async fn open_bugs(&self, _repo: &RepoRef) -> Result<Vec<Issue>> {
        Ok(vec![])
    }

    async fn intake_bugs(&self, _repo: &RepoRef) -> Result<Vec<Issue>> {
        Ok(vec![])
    }

    async fn create_bug(&self, _repo: &RepoRef, _title: &str, _body: &str) -> Result<i32> {
        bail!("a withdrawal opens no issue")
    }

    async fn comment(&self, _repo: &RepoRef, _issue: i32, _body: &str) -> Result<()> {
        bail!("a withdrawal writes no comment")
    }

    async fn close(&self, _repo: &RepoRef, _issue: i32, _comment: &str) -> Result<()> {
        bail!("a withdrawal closes no issue")
    }

    async fn issue_closed(&self, repo: &RepoRef, issue: i32) -> Result<bool> {
        let key = (repo.github.clone(), issue);
        self.read.lock().unwrap().push(key.clone());
        if self.unreadable.contains(&key) {
            bail!("cannot read issue {issue}");
        }
        Ok(self.closed.contains(&key))
    }
}

/// A forge that does not implement `issue_closed`.
struct CannotTell;

#[async_trait]
impl IssueForge for CannotTell {
    async fn open_bugs(&self, _repo: &RepoRef) -> Result<Vec<Issue>> {
        Ok(vec![])
    }

    async fn intake_bugs(&self, _repo: &RepoRef) -> Result<Vec<Issue>> {
        Ok(vec![])
    }

    async fn create_bug(&self, _repo: &RepoRef, _title: &str, _body: &str) -> Result<i32> {
        bail!("not used")
    }

    async fn comment(&self, _repo: &RepoRef, _issue: i32, _body: &str) -> Result<()> {
        bail!("not used")
    }

    async fn close(&self, _repo: &RepoRef, _issue: i32, _comment: &str) -> Result<()> {
        bail!("not used")
    }
}

fn repo_ref(id: i64, github: &str) -> RepoRef {
    RepoRef {
        id,
        name: "demo".into(),
        github: github.into(),
        default_branch: "main".into(),
    }
}

async fn setup() -> (TestDb, i64) {
    let db = TestDb::migrated().await;
    let repo = db.repo("demo", GITHUB).await;
    (db, repo)
}

/// One open question of `work`, as the lane records it; returns its item.
async fn ask(db: &TestDb, work: &Work, step: Step) -> i64 {
    let handoff = "## State\nDone.\n\n## Next\n- QUESTION: Keep or drop the rows?\n";
    let mut tx = db.pool.begin().await.unwrap();
    let ids = record(&mut tx, work, step, Some("b"), "docs/h.md", handoff)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(ids.len(), 1);
    ids[0]
}

async fn bug(db: &TestDb, repo: i64, issue: i32, state: &str, detail: &str) -> i64 {
    let id: i64 = sqlx::query_scalar(
        "insert into bugs (repo_id, issue_number, title, state, detail) \
         values ($1, $2, 't', $3, $4) returning id",
    )
    .bind(repo)
    .bind(issue)
    .bind(state)
    .bind(detail)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    ask(db, &Work::Bug(id), Step::Fix).await
}

async fn feature_row(db: &TestDb, repo: i64, issue: i32, state: &str) -> i64 {
    sqlx::query_scalar(
        "insert into features (repo_id, issue_number, title, state) \
         values ($1, $2, 't', $3) returning id",
    )
    .bind(repo)
    .bind(issue)
    .bind(state)
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

async fn feature(db: &TestDb, repo: i64, issue: i32, state: &str) -> i64 {
    let id = feature_row(db, repo, issue, state).await;
    ask(db, &Work::Feature(id), Step::Design).await
}

/// A story in `state` of a new feature in `feature_state`.
async fn story(db: &TestDb, repo: i64, issue: i32, feature_state: &str, state: &str) -> i64 {
    let id = feature_row(db, repo, issue, feature_state).await;
    sqlx::query(
        "insert into stories (feature_id, story_id, position, title, paths, spec, state) \
         values ($1, 'a', 0, 't', '{x}', 's', $2)",
    )
    .bind(id)
    .bind(state)
    .execute(&db.pool)
    .await
    .unwrap();
    let work = Work::Story {
        feature: id,
        story: "a".into(),
    };
    ask(db, &work, Step::Build).await
}

/// The acceptance in `state` of a new feature in `feature_state`.
async fn acceptance(db: &TestDb, repo: i64, issue: i32, feature_state: &str, state: &str) -> i64 {
    let id = feature_row(db, repo, issue, feature_state).await;
    sqlx::query("insert into accepts (feature_id, state) values ($1, $2)")
        .bind(id)
        .bind(state)
        .execute(&db.pool)
        .await
        .unwrap();
    ask(db, &Work::Acceptance(id), Step::Accept).await
}

/// Answer, options and whether the answer has a time.
async fn item(db: &TestDb, id: i64) -> (Option<String>, Vec<String>, bool) {
    sqlx::query_as("select answer, options, answered_at is not null from inbox_items where id = $1")
        .bind(id)
        .fetch_one(&db.pool)
        .await
        .unwrap()
}

async fn assert_cleared(db: &TestDb, id: i64, what: &str) {
    let (answer, options, answered) = item(db, id).await;
    assert_eq!(answer.as_deref(), Some("cleared"), "{what}");
    assert_eq!(options, ["answer", "cleared"], "{what}");
    assert!(answered, "{what}");
}

async fn assert_open(db: &TestDb, id: i64, what: &str) {
    let (answer, options, answered) = item(db, id).await;
    assert_eq!(answer, None, "{what}");
    assert_eq!(options, ["answer"], "{what}");
    assert!(!answered, "{what}");
}

#[tokio::test]
async fn the_question_of_a_dropped_bug_is_cleared() {
    let (db, repo) = setup().await;
    let id = bug(&db, repo, 1, "exception", "dropped").await;
    withdraw(&db.pool, &Forge::default()).await.unwrap();
    assert_cleared(&db, id, "dropped bug").await;
    db.drop().await;
}

#[tokio::test]
async fn the_question_of_a_done_bug_is_cleared() {
    let (db, repo) = setup().await;
    let id = bug(&db, repo, 1, "done", "").await;
    withdraw(&db.pool, &Forge::default()).await.unwrap();
    assert_cleared(&db, id, "done bug").await;
    db.drop().await;
}

#[tokio::test]
async fn the_question_of_a_bug_whose_issue_is_closed_is_cleared() {
    let (db, repo) = setup().await;
    let id = bug(&db, repo, 1, "red", "").await;
    withdraw(&db.pool, &Forge::closed(&[1])).await.unwrap();
    assert_cleared(&db, id, "bug with a closed issue").await;
    db.drop().await;
}

#[tokio::test]
async fn the_questions_of_a_dropped_a_done_and_a_closed_feature_are_cleared() {
    let (db, repo) = setup().await;
    let dropped = feature(&db, repo, 1, "dropped").await;
    let done = feature(&db, repo, 2, "accepted").await;
    let closed = feature(&db, repo, 3, "designed").await;
    withdraw(&db.pool, &Forge::closed(&[3])).await.unwrap();
    assert_cleared(&db, dropped, "dropped feature").await;
    assert_cleared(&db, done, "accepted feature").await;
    assert_cleared(&db, closed, "feature with a closed issue").await;
    db.drop().await;
}

#[tokio::test]
async fn the_questions_of_a_dropped_a_done_and_a_closed_story_are_cleared() {
    let (db, repo) = setup().await;
    let dropped = story(&db, repo, 1, "building", "dropped").await;
    let done = story(&db, repo, 2, "building", "shipped").await;
    // A story has no issue of its own: its feature's is its issue.
    let closed = story(&db, repo, 3, "building", "building").await;
    let of_dropped = story(&db, repo, 4, "dropped", "building").await;
    withdraw(&db.pool, &Forge::closed(&[3])).await.unwrap();
    assert_cleared(&db, dropped, "dropped story").await;
    assert_cleared(&db, done, "shipped story").await;
    assert_cleared(&db, closed, "story with a closed issue").await;
    assert_cleared(&db, of_dropped, "story of a dropped feature").await;
    db.drop().await;
}

#[tokio::test]
async fn the_questions_of_a_dropped_a_done_and_a_closed_acceptance_are_cleared() {
    let (db, repo) = setup().await;
    let dropped = acceptance(&db, repo, 1, "built", "dropped").await;
    let done = acceptance(&db, repo, 2, "accepted", "accepted").await;
    let closed = acceptance(&db, repo, 3, "built", "testing").await;
    withdraw(&db.pool, &Forge::closed(&[3])).await.unwrap();
    assert_cleared(&db, dropped, "dropped acceptance").await;
    assert_cleared(&db, done, "accepted acceptance").await;
    assert_cleared(&db, closed, "acceptance with a closed issue").await;
    db.drop().await;
}

#[tokio::test]
async fn the_questions_of_live_work_stay_open() {
    let (db, repo) = setup().await;
    let live = [
        ("bug", bug(&db, repo, 1, "red", "").await),
        ("bug in exception", bug(&db, repo, 2, "exception", "").await),
        ("feature", feature(&db, repo, 3, "designed").await),
        (
            "feature in exception",
            feature(&db, repo, 4, "exception").await,
        ),
        ("story", story(&db, repo, 5, "building", "building").await),
        (
            "story in exception",
            story(&db, repo, 6, "building", "exception").await,
        ),
        // It is not done while its question is unsettled (arc42 06 "A held story").
        (
            "satisfied story",
            story(&db, repo, 7, "building", "satisfied").await,
        ),
        (
            "acceptance",
            acceptance(&db, repo, 8, "built", "testing").await,
        ),
        (
            "acceptance in exception",
            acceptance(&db, repo, 9, "built", "exception").await,
        ),
    ];
    withdraw(&db.pool, &Forge::default()).await.unwrap();
    for (what, id) in live {
        assert_open(&db, id, what).await;
    }
    db.drop().await;
}

#[tokio::test]
async fn a_cleared_question_does_not_settle_and_is_cleared_only_once() {
    let (db, repo) = setup().await;
    let id = bug(&db, repo, 1, "red", "").await;
    let bug_id: i64 = sqlx::query_scalar("select id from bugs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let forge = Forge::closed(&[1]);
    withdraw(&db.pool, &forge).await.unwrap();
    withdraw(&db.pool, &forge).await.unwrap();
    assert_cleared(&db, id, "after two passes").await;

    let held = gate(
        &db.pool,
        &Fake::default(),
        &repo_ref(repo, GITHUB),
        &Work::Bug(bug_id),
    )
    .await
    .unwrap();
    assert!(held.held, "work closed by hand stays held");
    assert!(!held.wrote);
    let settled: i64 =
        sqlx::query_scalar("select count(*) from questions where settled_at is not null")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(settled, 0);
    db.drop().await;
}

#[tokio::test]
async fn only_open_question_items_are_closed() {
    let (db, repo) = setup().await;
    let answered = bug(&db, repo, 1, "exception", "dropped").await;
    sqlx::query(
        "update inbox_items set answer = 'answer', note = 'Keep them.', answered_at = now() \
         where id = $1",
    )
    .bind(answered)
    .execute(&db.pool)
    .await
    .unwrap();
    let open = bug(&db, repo, 2, "exception", "dropped").await;
    let other: i64 = sqlx::query_scalar(
        "insert into inbox_items (kind, subject, title, options, repo_id) \
         values ('exception', 'bug #2', 't', '{retry,drop}', $1) returning id",
    )
    .bind(repo)
    .fetch_one(&db.pool)
    .await
    .unwrap();

    withdraw(&db.pool, &Forge::default()).await.unwrap();

    assert_cleared(&db, open, "open question").await;
    let (answer, options, _) = item(&db, answered).await;
    assert_eq!(answer.as_deref(), Some("answer"));
    assert_eq!(options, ["answer"]);
    let (answer, options, _) = item(&db, other).await;
    assert_eq!(answer, None, "an exception is not a question");
    assert_eq!(options, ["retry", "drop"]);
    db.drop().await;
}

#[tokio::test]
async fn a_failed_read_of_the_issue_closes_nothing() {
    let (db, repo) = setup().await;
    let live = [
        ("bug", bug(&db, repo, 1, "red", "").await),
        ("feature", feature(&db, repo, 2, "designed").await),
        ("story", story(&db, repo, 3, "building", "building").await),
        (
            "acceptance",
            acceptance(&db, repo, 4, "built", "testing").await,
        ),
    ];
    let forge = Forge {
        unreadable: (1..=4).map(|i| (GITHUB.into(), i)).collect(),
        ..Forge::default()
    };
    // Whether the pass reports the failure is not asked for.
    let _ = withdraw(&db.pool, &forge).await;
    assert!(!forge.read.lock().unwrap().is_empty(), "no issue was read");
    for (what, id) in live {
        assert_open(&db, id, what).await;
    }
    db.drop().await;
}

#[tokio::test]
async fn a_closed_issue_clears_only_the_questions_of_its_repository() {
    let (db, repo) = setup().await;
    let other_repo = db.repo("other", "o/other").await;
    let here = bug(&db, repo, 1, "red", "").await;
    let there = bug(&db, other_repo, 1, "red", "").await;
    withdraw(&db.pool, &Forge::closed(&[1])).await.unwrap();
    assert_cleared(&db, here, "the closed issue").await;
    assert_open(&db, there, "the same number elsewhere").await;
    db.drop().await;
}

#[tokio::test]
async fn a_forge_that_cannot_tell_says_not_closed() {
    let closed = CannotTell
        .issue_closed(&repo_ref(1, GITHUB), 12)
        .await
        .unwrap();
    assert!(!closed);
}

fn hub(bin: &std::path::Path) -> GitHub {
    GitHub::new(
        Gh::with_bin(bin.display().to_string()),
        "https://github.com",
    )
}

#[tokio::test]
async fn github_tells_a_closed_issue_from_an_open_one() {
    let (bin, _gh) = FakeGh::new("issue-state")
        .route(
            "GET repos/o/r/issues/12",
            "{\"number\": 12, \"state\": \"closed\"}",
        )
        .route(
            "GET repos/o/r/issues/13",
            "{\"number\": 13, \"state\": \"open\"}",
        )
        .build();
    let hub = hub(&bin);
    let repo = repo_ref(1, GITHUB);
    assert!(hub.issue_closed(&repo, 12).await.unwrap());
    assert!(!hub.issue_closed(&repo, 13).await.unwrap());
}

#[tokio::test]
async fn github_does_not_call_an_issue_closed_that_it_cannot_read() {
    let (bin, _gh) = FakeGh::new("issue-unread")
        .fail("GET repos/o/r/issues/12", 404, "gh: Not Found")
        .build();
    let read = hub(&bin).issue_closed(&repo_ref(1, GITHUB), 12).await;
    assert!(!matches!(read, Ok(true)), "{read:?}");
}
