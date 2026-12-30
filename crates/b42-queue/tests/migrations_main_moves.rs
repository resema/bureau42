//! A migration number that main takes while the queue waits for CI (bug #265).

mod common;

use anyhow::Result;
use b42_queue::fake::{FakeForge, FakePr};
use b42_queue::{
    ChangedFile, CheckStatus, CommitResult, Diff, FileChange, MergeResult, PrInfo, QueueForge,
    RunOpts, Tree, UpdateResult, run_repo,
};
use common::TestDb;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const DIR: &str = "crates/b42-store/migrations";

/// The fake, where pull request 1 is merged by hand while the queue first looks at CI.
struct MergedByHand {
    inner: FakeForge,
    done: AtomicBool,
}

impl QueueForge for MergedByHand {
    async fn pr(&self, repo: &str, pr: i32) -> Result<PrInfo> {
        self.inner.pr(repo, pr).await
    }
    async fn update_branch(&self, repo: &str, pr: i32, info: &PrInfo) -> Result<UpdateResult> {
        self.inner.update_branch(repo, pr, info).await
    }
    async fn checks(&self, repo: &str, sha: &str, required: &[String]) -> Result<CheckStatus> {
        if !self.done.swap(true, Ordering::SeqCst) {
            let head = self.inner.pr_state(1).head;
            let merged = self.inner.merge(repo, 1, &head).await?;
            assert!(matches!(merged, MergeResult::Merged(_)), "{merged:?}");
        }
        self.inner.checks(repo, sha, required).await
    }
    async fn read_file(&self, repo: &str, git_ref: &str, path: &str) -> Result<Option<String>> {
        self.inner.read_file(repo, git_ref, path).await
    }
    async fn diff(&self, repo: &str, base: &str, head: &str) -> Result<Diff> {
        self.inner.diff(repo, base, head).await
    }
    async fn close(&self, repo: &str, pr: i32) -> Result<()> {
        self.inner.close(repo, pr).await
    }
    async fn tree(&self, repo: &str, git_ref: &str) -> Result<Tree> {
        self.inner.tree(repo, git_ref).await
    }
    async fn blob(&self, repo: &str, sha: &str) -> Result<Vec<u8>> {
        self.inner.blob(repo, sha).await
    }
    async fn commit(
        &self,
        repo: &str,
        pr: i32,
        info: &PrInfo,
        message: &str,
        changes: &[FileChange],
    ) -> Result<CommitResult> {
        self.inner.commit(repo, pr, info, message, changes).await
    }
    async fn merge(&self, repo: &str, pr: i32, sha: &str) -> Result<MergeResult> {
        self.inner.merge(repo, pr, sha).await
    }
}

fn pr(head: &str, name: &str) -> FakePr {
    let mut p = FakePr::new(head);
    p.files = vec![ChangedFile {
        path: format!("{DIR}/{name}"),
        previous: None,
        blob: Some(head.into()),
    }];
    p
}

#[tokio::test]
async fn bug265_a_number_main_takes_during_ci_does_not_land_twice() {
    let db = TestDb::migrated().await;
    db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
        .await
        .unwrap();
    // Only pull request 2 is queued; pull request 1 goes past the queue.
    db.exec(
        "insert into queue_entries (repo_id, pr_number, branch, state)
         select id, 2, '', 'queued' from repos where name = 'demo'",
    )
    .await
    .unwrap();
    let inner = FakeForge::with([
        (1, pr("h1", "0047_bug_resume_queued.sql")),
        (2, pr("h2", "0047_questions.sql")),
    ]);
    inner.set_config("checks = [\"rust\"]\n");
    let f = MergedByHand {
        inner,
        done: AtomicBool::new(false),
    };
    let opts = RunOpts {
        poll: Duration::from_millis(5),
        timeout: Duration::from_millis(100),
    };
    run_repo(&db.pool, &f, "demo", &opts).await.unwrap();

    assert!(f.inner.pr_state(1).merged.is_some());
    let main = f.inner.tree("o/demo", "main").await.unwrap();
    let mut numbers = BTreeSet::new();
    for path in main.files.keys() {
        let number = path.rsplit('/').next().and_then(|n| n.split('_').next());
        assert!(
            numbers.insert(number),
            "two migrations with one number on main: {:?}",
            main.files.keys()
        );
    }
    db.drop().await;
}
