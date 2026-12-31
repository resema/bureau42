//! The merge queue starts no entry while paused (feature #234, story `queue`).

mod common;

use anyhow::Result;
use b42_queue::fake::{FakeForge, FakePr};
use b42_queue::forge::NotStarted;
use b42_queue::{
    CheckStatus, CommitResult, Diff, FileChange, MergeResult, PrInfo, QueueForge, RunOpts,
    RunReport, Tree, UpdateResult, run_repo,
};
use b42_store::{hold, pause};
use common::TestDb;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use std::time::Duration;

fn opts() -> RunOpts {
    RunOpts {
        poll: Duration::from_millis(5),
        timeout: Duration::from_millis(100),
    }
}

async fn setup() -> TestDb {
    let db = TestDb::migrated().await;
    db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
        .await
        .unwrap();
    db
}

async fn add(pool: &PgPool, pr: i32) -> i64 {
    sqlx::query_scalar(
        "insert into queue_entries (repo_id, pr_number, branch, state)
         select id, $1, '', 'queued' from repos where name = 'demo' returning id",
    )
    .bind(pr)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn entry(pool: &PgPool, id: i64) -> (String, Option<String>, String) {
    sqlx::query_as("select state, merged_sha, detail from queue_entries where id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn pause_now(pool: &PgPool) {
    pause::pause(pool, "alice", "cli", Some("weekly window at 98 %"))
        .await
        .unwrap();
}

async fn resume_now(pool: &PgPool) {
    pause::resume(pool, "alice", "cli")
        .await
        .unwrap()
        .expect("it was paused");
}

async fn run<F: QueueForge>(db: &TestDb, forge: &F) -> RunReport {
    run_repo(&db.pool, forge, "demo", &opts()).await.unwrap()
}

/// The owner pauses while the first entry is `updating`: at its branch update.
struct PausesDuringUpdate {
    inner: FakeForge,
    pool: PgPool,
}

impl QueueForge for PausesDuringUpdate {
    async fn pr(&self, repo: &str, pr: i32) -> Result<PrInfo> {
        self.inner.pr(repo, pr).await
    }

    async fn update_branch(&self, repo: &str, pr: i32, info: &PrInfo) -> Result<UpdateResult> {
        pause_now(&self.pool).await;
        self.inner.update_branch(repo, pr, info).await
    }

    async fn checks(&self, repo: &str, sha: &str, required: &[String]) -> Result<CheckStatus> {
        self.inner.checks(repo, sha, required).await
    }

    async fn not_started(&self, repo: &str, sha: &str) -> Result<Option<NotStarted>> {
        self.inner.not_started(repo, sha).await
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

#[tokio::test]
async fn a_queued_entry_stays_queued_while_paused() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    let f = FakeForge::with([(1, FakePr::new("h1"))]);
    pause_now(&db.pool).await;

    // Every run while the pause is open starts nothing.
    for _ in 0..2 {
        let r = run(&db, &f).await;
        assert_eq!(r, RunReport::default());
        assert_eq!(entry(&db.pool, a).await.0, "queued");
        assert!(f.calls().is_empty(), "{:?}", f.calls());
    }
    db.drop().await;
}

#[tokio::test]
async fn an_entry_in_flight_finishes_with_its_merge_and_the_next_stays_queued() {
    let db = setup().await;
    let (a, b) = (add(&db.pool, 11).await, add(&db.pool, 12).await);
    let f = PausesDuringUpdate {
        inner: FakeForge::with([(11, FakePr::new("h11")), (12, FakePr::new("h12"))]),
        pool: db.pool.clone(),
    };

    let r = run(&db, &f).await;
    assert_eq!((r.merged, r.failed, r.asked), (1, 0, 0));
    assert_eq!(entry(&db.pool, a).await.0, "merged");
    assert_eq!(f.inner.calls_starting("merge 11").len(), 1);
    assert_eq!(entry(&db.pool, b).await.0, "queued");
    for call in ["pr 12", "update 12", "merge 12"] {
        assert!(f.inner.calls_starting(call).is_empty(), "{call}");
    }
    db.drop().await;
}

#[tokio::test]
async fn an_entry_that_recovery_puts_back_to_queued_waits() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    let b = add(&db.pool, 2).await;
    db.exec("update queue_entries set state = 'checking' where pr_number = 1")
        .await
        .unwrap();
    db.exec("update queue_entries set state = 'updating' where pr_number = 2")
        .await
        .unwrap();
    let f = FakeForge::with([(1, FakePr::new("h1")), (2, FakePr::new("h2"))]);
    pause_now(&db.pool).await;

    let r = run(&db, &f).await;
    assert_eq!(r, RunReport::default());
    for id in [a, b] {
        let (state, merged, detail) = entry(&db.pool, id).await;
        assert_eq!(
            (state.as_str(), merged, detail.as_str()),
            ("queued", None, "requeued after restart")
        );
    }
    assert!(f.calls_starting("update").is_empty(), "{:?}", f.calls());
    assert!(f.calls_starting("merge").is_empty(), "{:?}", f.calls());
    db.drop().await;
}

#[tokio::test]
async fn after_resume_the_waiting_entry_is_merged() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    let f = FakeForge::with([(1, FakePr::new("h1"))]);
    pause_now(&db.pool).await;
    run(&db, &f).await;
    assert_eq!(entry(&db.pool, a).await.0, "queued");

    resume_now(&db.pool).await;
    let r = run(&db, &f).await;
    assert_eq!((r.merged, r.failed), (1, 0));
    assert_eq!(entry(&db.pool, a).await.0, "merged");
    assert_eq!(f.calls_starting("merge 1").len(), 1);
    db.drop().await;
}

/// The pause is asked under `hold::lock`: one that is written while the queue waits for that
/// lock is seen. A look taken before the lock would miss it.
#[tokio::test]
async fn a_pause_written_under_the_lock_of_new_work_holds_the_claim() {
    let db = setup().await;
    let a = add(&db.pool, 1).await;
    let f = FakeForge::with([(1, FakePr::new("h1"))]);
    // The test's own connections: the run takes both of the pool's.
    let own = PgPoolOptions::new()
        .max_connections(2)
        .connect_with((*db.pool.connect_options()).clone())
        .await
        .unwrap();

    let mut tx = own.begin().await.unwrap();
    hold::lock(&mut tx).await.unwrap();
    let pausing = async {
        let waits = "select exists(select 1 from pg_locks where locktype = 'advisory' \
             and not granted and objsubid = 1 \
             and ((classid::bigint << 32) | objid::bigint) \
                 = hashtextextended(current_schema() || ':plan-window', 0))";
        tokio::time::timeout(Duration::from_secs(10), async {
            while !sqlx::query_scalar::<_, bool>(waits)
                .fetch_one(&own)
                .await
                .unwrap()
            {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the queue asks for the lock of new work");
        sqlx::query(
            "insert into pauses (paused_at, paused_by, paused_via) values (now(), 'a', 'cli')",
        )
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
    };

    let (r, ()) = tokio::join!(run(&db, &f), pausing);
    assert_eq!(r, RunReport::default());
    assert_eq!(entry(&db.pool, a).await.0, "queued");
    assert!(f.calls().is_empty(), "{:?}", f.calls());
    own.close().await;
    db.drop().await;
}
