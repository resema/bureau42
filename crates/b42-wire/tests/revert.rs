//! ADR-0034 against a local Git remote, fake GitHub and the real queue.

mod common;

use anyhow::Result;
use b42_auto::classify::Thing;
use b42_auto::undo::{Containers, MergedPull, Revert, Reverter, Work, carry, open};
use b42_auto::{review, switch};
use b42_bug::ports::RepoRef;
use b42_queue::fake::{FakeForge, FakePr};
use b42_queue::{ChangedFile, RunOpts, run_repo};
use b42_wire::gh::Gh;
use b42_wire::github::GitHub;
use b42_wire::revert::LiveReverter;
use common::{FakeGh, TestDb, git, remote_and_clone};
use std::path::{Path, PathBuf};
use std::time::Duration;

const PROTECTED: &str = "crates/b42-queue/src/example.rs";
const MIGRATION: &str = "crates/b42-store/migrations/0045_auto_mode.sql";

struct Remote {
    _root: tempfile::TempDir,
    bare: PathBuf,
    checkout: PathBuf,
    hub: GitHub,
    gh: FakeGh,
    repo: RepoRef,
}

impl Remote {
    fn new(id: i64) -> Self {
        let root = tempfile::tempdir().unwrap();
        let (base, bare, checkout) = remote_and_clone(root.path());
        let (bin, gh) = FakeGh::new("undo-revert")
            .route("POST repos/o/r/pulls", r#"{"number":37}"#)
            .build();
        Self {
            _root: root,
            bare,
            checkout,
            hub: GitHub::new(Gh::with_bin(bin.display().to_string()), &base),
            gh,
            repo: RepoRef {
                id,
                name: "demo".into(),
                github: "o/r".into(),
                default_branch: "main".into(),
            },
        }
    }

    fn commit(&self, path: &str, text: &str) {
        let file = self.checkout.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
        git(&self.checkout, &["add", "--", path]);
        git(&self.checkout, &["commit", "-m", path]);
    }

    fn merge(&self, number: i32, path: &str, text: &str) -> MergedPull {
        let branch = format!("bug/{number}");
        git(&self.checkout, &["switch", "-c", &branch]);
        self.commit(path, text);
        git(&self.checkout, &["switch", "main"]);
        git(&self.checkout, &["merge", "--no-ff", "--no-edit", &branch]);
        MergedPull {
            number,
            sha: git(&self.checkout, &["rev-parse", "HEAD"]),
        }
    }

    fn publish_main(&self) -> String {
        git(
            &self.checkout,
            &["push", self.bare.to_str().unwrap(), "main"],
        );
        git(&self.bare, &["rev-parse", "refs/heads/main"])
    }

    fn pull_creations(&self) -> Vec<String> {
        self.gh
            .calls()
            .into_iter()
            .filter(|c| c.starts_with("api -X POST repos/o/r/pulls "))
            .collect()
    }

    fn assert_unpublished_revert(&self, main: &str, branch: &str) {
        assert_eq!(git(&self.bare, &["rev-parse", "refs/heads/main"]), main);
        assert!(git(&self.bare, &["branch", "--list", branch]).is_empty());
        assert!(self.pull_creations().is_empty());
    }
}

struct NoRunningContainer;

impl Containers for NoRunningContainer {
    async fn remove(&self, container: &str) -> Result<()> {
        panic!("nothing is running: {container}")
    }
}

// A real review request on a recorded, merged protected-path approval.
async fn request_undo(db: &TestDb, repo: i64, merged: &[MergedPull]) -> (Thing, i64) {
    let item: i64 = sqlx::query_scalar(
        "insert into inbox_items (repo_id, kind, subject, title, options)
         values ($1, 'exception', 'feature #219 story first', 'Protected paths',
                 array['approve','send back','drop'])
         returning id",
    )
    .bind(repo)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let mut conn = db.pool.acquire().await.unwrap();
    b42_inbox::store::answer_as_bureau42(&mut conn, item, "approve", None)
        .await
        .unwrap();
    drop(conn);
    let feature: i64 = sqlx::query_scalar(
        "insert into features (repo_id, issue_number, title, state)
         values ($1, 219, 'Example feature', 'built') returning id",
    )
    .bind(repo)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    for (pull, story, position, after, ask) in [
        (&merged[0], "first", 1, vec![], Some(item)),
        (&merged[1], "second", 2, vec!["first"], None),
    ] {
        let branch = format!("story/219/{story}");
        let entry: i64 = sqlx::query_scalar(
            "insert into queue_entries (repo_id, pr_number, branch, state, merged_sha, ask_item_id)
             values ($1, $2, $3, 'merged', $4, $5) returning id",
        )
        .bind(repo)
        .bind(pull.number)
        .bind(&branch)
        .bind(&pull.sha)
        .bind(ask)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        sqlx::query(
            "insert into stories (feature_id, story_id, position, title, after, paths, spec, state,
                                  pr_number, branch, queue_entry_id)
             values ($1, $2, $3, $2, $4, array[$5], 'Edit the protected file', 'shipped', $6, $7, $8)",
        ).bind(feature).bind(story).bind(position).bind(after).bind(PROTECTED)
         .bind(pull.number).bind(branch).bind(entry).execute(&db.pool).await.unwrap();
    }
    let decision: i64 = sqlx::query_scalar(
        "insert into auto_decisions (period, item_id, item_case, thing, asked,
                                     answer, why, undo, critical)
         values (1, $1, 'protected-path', $2, 'Protected paths',
                 'approve', 'Tests cover it', 'Revert the merge', true) returning number",
    )
    .bind(item)
    .bind(format!("story {feature}/first"))
    .fetch_one(&db.pool)
    .await
    .unwrap();
    switch::on(&db.pool, Some(Duration::from_secs(3600)))
        .await
        .unwrap();
    switch::off(&db.pool).await.unwrap();
    review::undo(&db.pool, decision).await.unwrap();
    (
        Thing::Story {
            feature,
            story: "first".into(),
        },
        decision,
    )
}

fn at(dir: &Path, reference: &str, path: &str) -> String {
    git(dir, &["show", &format!("{reference}:{path}")])
}

#[tokio::test]
async fn undoing_a_merged_approval_reverts_the_given_merges_in_one_pr_and_waits_for_the_owner() {
    let db = TestDb::migrated().await;
    let repo = db.repo("demo", "o/r").await;
    let remote = Remote::new(repo);
    remote.commit(PROTECTED, "before\n");
    let first = remote.merge(219, PROTECTED, "first merge\n");
    let second = remote.merge(220, PROTECTED, "dependent merge\n");
    remote.commit("a.txt", "unrelated change\n");
    let main = remote.publish_main();
    let merged = vec![first, second];
    let (thing, decision) = request_undo(&db, repo, &merged).await;
    let work = Work {
        merged,
        ..Work::default()
    };
    let revert = LiveReverter::new(&remote.hub, &remote.repo, &db.pool);

    carry(
        &db.pool,
        repo,
        decision,
        &work,
        &NoRunningContainer,
        &revert,
    )
    .await
    .unwrap();
    // The lane can tick again while the queue still owns the revert.
    carry(
        &db.pool,
        repo,
        decision,
        &work,
        &NoRunningContainer,
        &revert,
    )
    .await
    .unwrap();
    assert_eq!(open(&db.pool, &thing).await.unwrap(), Some(decision));

    let branch = format!("undo/{decision}");
    let reference = format!("refs/heads/{branch}");
    let calls = remote.pull_creations();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert!(calls[0].contains(&format!("head={branch}")), "{calls:?}");
    assert!(calls[0].contains("base=main"), "{calls:?}");
    assert_eq!(git(&remote.bare, &["rev-parse", "refs/heads/main"]), main);
    assert_eq!(git(&remote.bare, &["merge-base", "main", &reference]), main);
    assert_eq!(at(&remote.bare, &reference, PROTECTED), "before");
    assert_eq!(at(&remote.bare, &reference, "a.txt"), "unrelated change");
    assert_eq!(
        git(&remote.bare, &["diff", "--name-only", "main", &reference]),
        PROTECTED
    );

    let entries: Vec<(i64, i32, String)> = sqlx::query_as(
        "select id, pr_number, state from queue_entries where repo_id = $1 and branch = $2",
    )
    .bind(repo)
    .bind(&branch)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(entries.len(), 1, "{entries:?}");
    let (entry, pull, state) = &entries[0];
    assert_eq!((*pull, state.as_str()), (37, "queued"));

    let head = git(&remote.bare, &["rev-parse", &reference]);
    let mut pr = FakePr::new(&head);
    pr.head_ref = branch;
    pr.behind = false;
    pr.files = vec![ChangedFile {
        path: PROTECTED.into(),
        previous: None,
        blob: Some(git(
            &remote.bare,
            &["rev-parse", &format!("{reference}:{PROTECTED}")],
        )),
    }];
    let forge = FakeForge::with([(*pull, pr)]);
    forge.set_config("ask = [\"crates/b42-queue/**\"]\nchecks = [\"rust\"]\n");
    let opts = RunOpts {
        poll: Duration::from_millis(5),
        timeout: Duration::from_millis(200),
    };

    let report = run_repo(&db.pool, &forge, "demo", &opts).await.unwrap();
    assert_eq!((report.asked, report.merged), (1, 0));
    assert!(forge.calls_starting("merge").is_empty());
    let (item, body, answer): (i64, String, Option<String>) = sqlx::query_as(
        "select i.id, i.body, i.answer from queue_entries e
         join inbox_items i on i.id = e.ask_item_id where e.id = $1 and i.kind = 'exception'",
    )
    .bind(entry)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert!(body.contains(PROTECTED), "{body}");
    assert_eq!(answer, None);

    b42_inbox::store::answer(&db.pool, item, "approve", None)
        .await
        .unwrap();
    let report = run_repo(&db.pool, &forge, "demo", &opts).await.unwrap();
    assert_eq!((report.asked, report.merged), (0, 1));
    assert!(forge.pr_state(*pull).merged.is_some());
    carry(
        &db.pool,
        repo,
        decision,
        &work,
        &NoRunningContainer,
        &revert,
    )
    .await
    .unwrap();
    assert_eq!(remote.pull_creations().len(), 1);
}

#[tokio::test]
async fn a_live_revert_reports_a_git_conflict_without_publishing_a_partial_revert() {
    let db = TestDb::migrated().await;
    let remote = Remote::new(db.repo("demo", "o/r").await);
    let first = remote.merge(219, "a.txt", "introduced\n");
    let second = remote.merge(220, "b.txt", "would otherwise be reverted\n");
    remote.commit("a.txt", "unrelated overlapping edit\n");
    let main = remote.publish_main();

    let revert = LiveReverter::new(&remote.hub, &remote.repo, &db.pool);
    let result = revert.revert(91, &[first, second]).await.unwrap();

    assert!(matches!(result, Revert::Conflict(_)));
    remote.assert_unpublished_revert(&main, "undo/91");
}

#[tokio::test]
async fn a_live_revert_refuses_to_remove_a_migration_already_applied_to_the_database() {
    let db = TestDb::migrated().await;
    let remote = Remote::new(db.repo("demo", "o/r").await);
    let applied: bool = sqlx::query_scalar(
        "select exists(select 1 from _sqlx_migrations where version = 45 and success)",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert!(applied);
    let merged = remote.merge(
        219,
        MIGRATION,
        include_str!("../../b42-store/migrations/0045_auto_mode.sql"),
    );
    let main = remote.publish_main();

    let revert = LiveReverter::new(&remote.hub, &remote.repo, &db.pool);
    let result = revert.revert(91, &[merged]).await.unwrap();

    assert!(matches!(result, Revert::AppliedMigration(_)));
    remote.assert_unpublished_revert(&main, "undo/91");
}
