//! F179 story `undo-question`: keep and undo of an open question bureau42 answered, before and
//! after its decision pull request is merged, with a fake `gh` and a local git remote.

mod common;

use b42_auto::review;
use b42_inbox::Notifier;
use b42_inbox::decision::decide;
use b42_wire::decisions::{DecisionSync, LABEL};
use b42_wire::gh::Gh;
use base64::Engine;
use common::*;
use sqlx::PgPool;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const DOC: &str = "# Design\n\n\
### Q2: May the board chat act?\n\nThe chat pane may do things for you.\n\n\
| Option | Means |\n| --- | --- |\n\
| A. Explain only | It reads state |\n\
| **B. Act on your yes** | It acts after you say yes |\n\
| C. Act freely | It answers itself |\n\n\
ASSUMPTION: the chat stays local.\n";

const PATH: &str = "docs/design/UI.md";
const BRANCH: &str = "ui-board-herdr";
const DAY: &str = "2026-12-28";
const NOTE: &str = "read-only first";

struct Silent;

impl Notifier for Silent {
    fn notify(&self, _title: &str, _body: &str) {}
}

fn b64(s: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(s)
}

fn contents(doc: &str, sha: &str) -> String {
    format!(r#"{{"content": "{}", "sha": "{sha}"}}"#, b64(doc))
}

/// A fake `gh` that lists the open, labelled PR `pr` on `branch` with `doc`.
fn open_pr(pr: i32, branch: &str, doc: &str) -> FakeGh {
    let head = format!(r#""head": {{"ref": "{branch}", "repo": {{"full_name": "o/r"}}}}"#);
    FakeGh::new("undo-question")
        .route(
            "GET repos/o/r/pulls?state=open&per_page=100",
            &format!(r#"[{{"number": {pr}, "labels": [{{"name": "{LABEL}"}}], {head}}}]"#),
        )
        .route(
            &format!("GET repos/o/r/pulls/{pr}/files?per_page=100&page=1"),
            &format!(r#"[{{"filename": "{PATH}", "status": "added"}}]"#),
        )
        .route(
            &format!("GET repos/o/r/pulls/{pr}"),
            &format!(r#"{{"state": "open", "merged": false, {head}}}"#),
        )
        .route(
            &format!("GET repos/o/r/contents/{PATH}?ref={branch}"),
            &contents(doc, "abc123"),
        )
        .route(&format!("PUT repos/o/r/contents/{PATH}"), "{}")
}

/// A fake `gh` after PR #29 was merged as `sha`, with `on_main` as the document there.
fn merged_pr(sha: &str, on_main: Option<&str>) -> FakeGh {
    let mut f = FakeGh::new("undo-question-merged")
        .route("GET repos/o/r/pulls?state=open&per_page=100", "[]")
        .route(
            "GET repos/o/r/pulls/29",
            &format!(
                r#"{{"number": 29, "state": "closed", "merged": true,
                    "merged_at": "2026-12-29T10:00:00Z", "merge_commit_sha": "{sha}",
                    "base": {{"ref": "main"}},
                    "head": {{"ref": "{BRANCH}", "repo": {{"full_name": "o/r"}}}}}}"#
            ),
        )
        .route(
            "GET repos/o/r/pulls/29/files?per_page=100&page=1",
            &format!(r#"[{{"filename": "{PATH}", "status": "added"}}]"#),
        );
    if let Some(doc) = on_main {
        f = f.route(
            &format!("GET repos/o/r/contents/{PATH}?ref=main"),
            &contents(doc, "main123"),
        );
    }
    f
}

fn sync(pool: &PgPool, fake: FakeGh) -> (DecisionSync, FakeGh) {
    let (bin, fake) = fake.build();
    let gh = Gh::with_bin(bin.display().to_string());
    (DecisionSync::new(pool.clone(), gh, Arc::new(Silent)), fake)
}

/// One pass that has to work; returns the fake with its calls.
async fn pass(pool: &PgPool, fake: FakeGh) -> FakeGh {
    let (s, fake) = sync(pool, fake);
    assert_eq!(s.pass().await, Vec::<String>::new());
    fake
}

/// [`pass`] that can push to the remote under `base`.
async fn pass_with_git(pool: &PgPool, fake: FakeGh, base: &str) -> FakeGh {
    let (s, fake) = sync(pool, fake);
    assert_eq!(s.with_git_base(base).pass().await, Vec::<String>::new());
    fake
}

fn puts(f: &FakeGh) -> Vec<String> {
    f.calls()
        .into_iter()
        .filter(|c| c.contains("-X PUT"))
        .collect()
}

/// The value of `-f name=..` in a logged call, up to the next space.
fn field<'a>(call: &'a str, name: &str) -> &'a str {
    call.split(&format!("-f {name}="))
        .nth(1)
        .unwrap_or_else(|| panic!("no {name}: {call}"))
        .split(' ')
        .next()
        .unwrap()
}

/// The one commit of the pass: on `branch`, over blob `abc123`; returns the document.
fn committed(f: &FakeGh, branch: &str) -> String {
    let puts = puts(f);
    assert_eq!(puts.len(), 1, "{:?}", f.calls());
    assert_eq!(field(&puts[0], "branch"), branch);
    assert_eq!(field(&puts[0], "sha"), "abc123");
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(field(&puts[0], "content"))
        .unwrap();
    String::from_utf8(bytes).unwrap()
}

fn pull_creations(f: &FakeGh) -> Vec<String> {
    f.calls()
        .into_iter()
        .filter(|c| c.starts_with("api -X POST repos/o/r/pulls "))
        .collect()
}

struct Asked {
    item: i64,
    decision: i64,
    repo: i64,
    /// The document with bureau42's answer, as committed to the PR branch.
    marked: String,
}

/// The question is raised, bureau42 answers A and records it, and the answer is committed.
async fn answered(db: &TestDb, note: Option<&str>) -> Asked {
    let repo = db.repo("demo", "o/r").await;
    pass(&db.pool, open_pr(29, BRANCH, DOC)).await;
    let item: i64 = sqlx::query_scalar("select id from inbox_items")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let mut conn = db.pool.acquire().await.unwrap();
    b42_inbox::store::answer_as_bureau42(&mut conn, item, "A", note)
        .await
        .unwrap();
    drop(conn);
    sqlx::query("update inbox_items set answered_at = '2026-12-28 10:00:00+00' where id = $1")
        .bind(item)
        .execute(&db.pool)
        .await
        .unwrap();
    let decision: i64 = sqlx::query_scalar(
        "insert into auto_decisions (period, item_id, item_case, thing, asked, answer, note, \
         why, undo, critical) \
         values (1, $1, 'question', $2, 'May the board chat act?', 'A', $3, 'w', 'u', true) \
         returning number",
    )
    .bind(item)
    .bind(format!("question {repo}#29 {PATH} Q2"))
    .bind(note)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let f = pass(&db.pool, open_pr(29, BRANCH, DOC)).await;
    let marked = committed(&f, BRANCH);
    assert!(marked.contains("ASSUMPTION (2026-12-28): decided by bureau42"));
    Asked {
        item,
        decision,
        repo,
        marked,
    }
}

/// What the document reads when the owner gave the same answer.
fn as_the_owners(note: Option<&str>) -> String {
    decide(DOC, "Q2", "A", note, DAY).unwrap()
}

struct Remote {
    _root: tempfile::TempDir,
    base: String,
    bare: PathBuf,
    clone: PathBuf,
}

impl Remote {
    /// The decision PR's branch, which adds `doc`, merged into `main` of a local remote.
    fn with_merged(doc: &str) -> (Remote, String) {
        let root = tempfile::tempdir().unwrap();
        let (base, bare, clone) = remote_and_clone(root.path());
        git(&clone, &["switch", "-c", BRANCH]);
        let file = clone.join(PATH);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, doc).unwrap();
        git(&clone, &["add", "--", PATH]);
        git(&clone, &["commit", "-m", "decision"]);
        git(&clone, &["switch", "main"]);
        git(&clone, &["merge", "--no-ff", "--no-edit", BRANCH]);
        git(&clone, &["push", bare.to_str().unwrap(), "main"]);
        let sha = git(&clone, &["rev-parse", "HEAD"]);
        let remote = Remote {
            _root: root,
            base,
            bare,
            clone,
        };
        (remote, sha)
    }

    fn main(&self) -> String {
        git(&self.bare, &["rev-parse", "refs/heads/main"])
    }

    /// The whole text of `path` on `branch` (`git` of the helpers trims).
    fn text(&self, branch: &str, path: &str) -> String {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(&self.bare)
            .args(["show", &format!("refs/heads/{branch}:{path}")])
            .output()
            .unwrap();
        assert!(out.status.success(), "no {path} on {branch}");
        String::from_utf8(out.stdout).unwrap()
    }

    fn changed(&self, from: &str, to: &str) -> String {
        git(&self.bare, &["diff", "--name-only", from, to])
    }

    /// Merge `branch` of the remote into its `main`, as the queue does; returns the merge.
    fn merge(&self, branch: &str) -> String {
        let bare: &Path = &self.bare;
        git(&self.clone, &["fetch", bare.to_str().unwrap(), branch]);
        git(
            &self.clone,
            &["merge", "--no-ff", "--no-edit", "FETCH_HEAD"],
        );
        git(&self.clone, &["push", bare.to_str().unwrap(), "main"]);
        self.main()
    }
}

async fn queue_entries(pool: &PgPool, repo: i64) -> Vec<(i32, String, String)> {
    sqlx::query_as(
        "select pr_number, branch, state from queue_entries where repo_id = $1 order by id",
    )
    .bind(repo)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn open_items(pool: &PgPool) -> Vec<(i64, String, String, String, Vec<String>)> {
    sqlx::query_as(
        "select id, kind, subject, title, options from inbox_items where answer is null \
         order by id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn undo_state(pool: &PgPool, decision: i64) -> String {
    sqlx::query_scalar("select state from auto_undos where decision = $1")
        .bind(decision)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The open question is asked again, once, on PR `pr`.
async fn assert_asked_again(db: &TestDb, asked: &Asked, pr: i32) {
    let items = open_items(&db.pool).await;
    assert_eq!(items.len(), 1, "{items:?}");
    let (item, kind, subject, title, options) = &items[0];
    assert_ne!(*item, asked.item);
    assert_eq!(kind, "decision");
    assert_eq!(subject, &format!("PR #{pr}"));
    assert_eq!(title, "Q2: May the board chat act?");
    assert_eq!(options, &["B", "A", "C"]);
    let row: (i32, String, String) =
        sqlx::query_as("select pr_number, path, q_id from decision_items where inbox_item_id = $1")
            .bind(item)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(row, (pr, PATH.to_owned(), "Q2".to_owned()));
}

#[tokio::test]
async fn keep_before_the_merge_removes_the_unconfirmed_mark_on_the_pr_branch() {
    let db = TestDb::migrated().await;
    let asked = answered(&db, Some(NOTE)).await;
    review::keep(&db.pool, asked.decision).await.unwrap();

    let f = pass(&db.pool, open_pr(29, BRANCH, &asked.marked)).await;
    let kept = as_the_owners(Some(NOTE));
    assert_eq!(committed(&f, BRANCH), kept);
    assert!(pull_creations(&f).is_empty(), "{:?}", f.calls());
    assert!(queue_entries(&db.pool, asked.repo).await.is_empty());

    let f = pass(&db.pool, open_pr(29, BRANCH, &kept)).await;
    assert!(puts(&f).is_empty(), "{:?}", f.calls());
    db.drop().await;
}

#[tokio::test]
async fn keep_of_an_answer_without_a_note_removes_the_whole_assumption_line() {
    let db = TestDb::migrated().await;
    let asked = answered(&db, None).await;
    review::keep(&db.pool, asked.decision).await.unwrap();

    let f = pass(&db.pool, open_pr(29, BRANCH, &asked.marked)).await;
    assert_eq!(committed(&f, BRANCH), as_the_owners(None));
    db.drop().await;
}

#[tokio::test]
async fn keep_after_the_merge_removes_the_mark_by_a_keep_pull_request_through_the_queue() {
    let db = TestDb::migrated().await;
    let asked = answered(&db, Some(NOTE)).await;
    let (remote, sha) = Remote::with_merged(&asked.marked);
    let main = remote.main();
    review::keep(&db.pool, asked.decision).await.unwrap();

    let fake =
        || merged_pr(&sha, Some(&asked.marked)).route("POST repos/o/r/pulls", r#"{"number":37}"#);
    let f = pass_with_git(&db.pool, fake(), &remote.base).await;

    let branch = format!("keep/{}", asked.decision);
    assert_eq!(remote.text(&branch, PATH), as_the_owners(Some(NOTE)));
    assert_eq!(remote.changed("main", &branch), PATH);
    assert_eq!(remote.main(), main, "only the queue changes main");
    assert!(puts(&f).iter().all(|c| !c.contains("-f branch=main")));
    let made = pull_creations(&f);
    assert_eq!(made.len(), 1, "{made:?}");
    assert_eq!(field(&made[0], "head"), branch);
    assert_eq!(field(&made[0], "base"), "main");
    let queued = [(37, branch.clone(), "queued".to_owned())];
    assert_eq!(queue_entries(&db.pool, asked.repo).await, queued);

    // While the keep pull request waits, no second one is opened.
    let f = pass_with_git(&db.pool, fake(), &remote.base).await;
    assert!(pull_creations(&f).is_empty(), "{:?}", f.calls());
    assert_eq!(queue_entries(&db.pool, asked.repo).await, queued);
    db.drop().await;
}

#[tokio::test]
async fn undo_before_the_merge_opens_the_question_on_the_pr_branch_and_asks_the_owner() {
    let db = TestDb::migrated().await;
    let asked = answered(&db, Some(NOTE)).await;
    review::undo(&db.pool, asked.decision).await.unwrap();

    let first = pass(&db.pool, open_pr(29, BRANCH, &asked.marked)).await;
    assert_eq!(committed(&first, BRANCH), DOC);
    // The item may be raised by the same pass or by the next one.
    let second = pass(&db.pool, open_pr(29, BRANCH, DOC)).await;
    let third = pass(&db.pool, open_pr(29, BRANCH, DOC)).await;

    assert_asked_again(&db, &asked, 29).await;
    assert_eq!(undo_state(&db.pool, asked.decision).await, "done");
    for f in [&first, &second, &third] {
        assert!(pull_creations(f).is_empty(), "{:?}", f.calls());
    }
    assert!(puts(&second).is_empty() && puts(&third).is_empty());
    db.drop().await;
}

#[tokio::test]
async fn undo_after_the_merge_reverts_the_decision_pr_and_asks_on_a_fresh_one() {
    let db = TestDb::migrated().await;
    let asked = answered(&db, Some(NOTE)).await;
    let (remote, sha) = Remote::with_merged(&asked.marked);
    let main = remote.main();
    review::undo(&db.pool, asked.decision).await.unwrap();

    let revert_fake =
        || merged_pr(&sha, Some(&asked.marked)).route("POST repos/o/r/pulls", r#"{"number":37}"#);
    let f = pass_with_git(&db.pool, revert_fake(), &remote.base).await;
    let branch = format!("undo/{}", asked.decision);
    let made = pull_creations(&f);
    assert_eq!(made.len(), 1, "{made:?}");
    assert_eq!(field(&made[0], "head"), branch);
    assert_eq!(field(&made[0], "base"), "main");
    // The merge added the document: its revert restores the tree before it.
    assert_eq!(remote.changed(&format!("{sha}^1"), &branch), "");
    assert_eq!(remote.main(), main, "only the queue changes main");
    let queued = [(37, branch.clone(), "queued".to_owned())];
    assert_eq!(queue_entries(&db.pool, asked.repo).await, queued);
    assert_eq!(undo_state(&db.pool, asked.decision).await, "reverting");

    let f = pass_with_git(&db.pool, revert_fake(), &remote.base).await;
    assert!(pull_creations(&f).is_empty(), "{:?}", f.calls());

    // The queue merges the revert.
    let reverted = remote.merge(&branch);
    sqlx::query("update queue_entries set state = 'merged', merged_sha = $2 where branch = $1")
        .bind(&branch)
        .bind(&reverted)
        .execute(&db.pool)
        .await
        .unwrap();
    let fresh_fake = || {
        merged_pr(&sha, None)
            .route("POST repos/o/r/pulls", r#"{"number":38}"#)
            .route("POST repos/o/r/issues/38/labels", "[]")
    };
    let f = pass_with_git(&db.pool, fresh_fake(), &remote.base).await;

    assert_eq!(undo_state(&db.pool, asked.decision).await, "done");
    let made = pull_creations(&f);
    assert_eq!(made.len(), 1, "{:?}", f.calls());
    assert_eq!(field(&made[0], "base"), "main");
    let fresh = field(&made[0], "head").to_owned();
    assert_ne!(fresh, BRANCH);
    assert_ne!(fresh, branch);
    assert_eq!(remote.text(&fresh, PATH), DOC);
    assert_eq!(remote.changed("main", &fresh), PATH);
    assert_eq!(remote.main(), reverted);
    assert!(
        f.calls()
            .iter()
            .any(|c| c.contains("repos/o/r/issues/38/labels") && c.contains(LABEL)),
        "the fresh pull request is not labelled: {:?}",
        f.calls()
    );

    let f = pass_with_git(&db.pool, open_pr(38, &fresh, DOC), &remote.base).await;
    assert!(puts(&f).is_empty(), "{:?}", f.calls());
    assert_asked_again(&db, &asked, 38).await;
    db.drop().await;
}
