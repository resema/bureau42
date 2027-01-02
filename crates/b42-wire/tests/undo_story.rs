//! Story `undo-story` of F179 (ADR-0034): the feature loop of the daemon carries out an open
//! undo of a story's protected path in a `built` feature, and of an Accept `retry` in an
//! `accepted` one.

mod common;

use async_trait::async_trait;
use b42_auto::review;
use b42_auto::undo::{MergedPull, Revert};
use b42_bug::fakes::Fake;
use b42_bug::ports::{Queue, QueueEntryState, QueueState, RepoRef};
use b42_feature::cut::{Story, load_stories};
use b42_feature::fakes::FakeDesign;
use b42_feature::ports::{Answer, FeatureInbox, UndoHost};
use b42_feature::{FeatureLane, Ports, store};
use b42_wire::features::FeatureLoop;
use common::TestDb;
use sqlx::PgPool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MERGED: &str = "000000000000000000000000000000000000003e";

#[derive(Default)]
struct FakeUndo {
    /// Numbers of the reverted pull requests, per revert.
    reverts: Mutex<Vec<Vec<i32>>>,
}

#[async_trait]
impl UndoHost for FakeUndo {
    async fn revert(
        &self,
        _repo: &RepoRef,
        _decision: i64,
        merged: &[MergedPull],
    ) -> anyhow::Result<Revert> {
        self.reverts
            .lock()
            .unwrap()
            .push(merged.iter().map(|p| p.number).collect());
        Ok(Revert::Opened(900))
    }

    async fn remove_container(&self, _container: &str) -> anyhow::Result<()> {
        Ok(())
    }

    async fn restore_branch(
        &self,
        _repo: &RepoRef,
        _branch: &str,
        _head: &str,
    ) -> anyhow::Result<()> {
        Ok(())
    }

    async fn reapply_branch(
        &self,
        _repo: &RepoRef,
        _branch: &str,
        _head: &str,
    ) -> anyhow::Result<()> {
        Ok(())
    }
}

struct DbQueue {
    pool: PgPool,
}

#[async_trait]
impl Queue for DbQueue {
    async fn enqueue(&self, repo: &RepoRef, pr: i32, branch: &str) -> anyhow::Result<i64> {
        Ok(sqlx::query_scalar(
            "insert into queue_entries (repo_id, pr_number, branch, state)
             values ($1, $2, $3, 'queued') returning id",
        )
        .bind(repo.id)
        .bind(pr)
        .bind(branch)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn entry(&self, id: i64) -> anyhow::Result<QueueEntryState> {
        let (state, detail): (String, String) =
            sqlx::query_as("select state, detail from queue_entries where id = $1")
                .bind(id)
                .fetch_one(&self.pool)
                .await?;
        let state = match state.as_str() {
            "merged" => QueueState::Merged,
            "cancelled" => QueueState::Cancelled,
            "failed" => QueueState::Failed,
            _ => QueueState::Queued,
        };
        Ok(QueueEntryState { state, detail })
    }
}

struct DbInbox {
    pool: PgPool,
    repo: i64,
}

#[async_trait]
impl FeatureInbox for DbInbox {
    async fn raise(
        &self,
        kind: &str,
        subject: &str,
        title: &str,
        body: &str,
        options: &[&str],
    ) -> anyhow::Result<i64> {
        Ok(sqlx::query_scalar(
            "insert into inbox_items (repo_id, kind, subject, title, body, options)
             values ($1, $2, $3, $4, $5, $6) returning id",
        )
        .bind(self.repo)
        .bind(kind)
        .bind(subject)
        .bind(title)
        .bind(body)
        .bind(options)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn answer(&self, item: i64) -> anyhow::Result<Option<Answer>> {
        let (option, note): (Option<String>, Option<String>) =
            sqlx::query_as("select answer, note from inbox_items where id = $1")
                .bind(item)
                .fetch_one(&self.pool)
                .await?;
        Ok(option.map(|option| Answer { option, note }))
    }
}

struct World {
    db: TestDb,
    repo: i64,
    feature: i64,
    undo: Arc<FakeUndo>,
    features: FeatureLoop,
}

async fn world(state: &str) -> World {
    let db = TestDb::migrated().await;
    let repo = db.repo("demo", "o/demo").await;
    store::insert_new(&db.pool, repo, 3, "Export as CSV", "Users want a CSV.")
        .await
        .unwrap();
    let feature = store::list(&db.pool).await.unwrap()[0].id;
    sqlx::query("update features set state = $2, started_at = now() where id = $1")
        .bind(feature)
        .bind(state)
        .execute(&db.pool)
        .await
        .unwrap();
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.files.insert(
            "docs/features/3/feature.md".into(),
            "# Export as CSV\n\n## Acceptance demo\n\n- Given a\n- When b\n- Then c\n".into(),
        );
    });
    let design = Arc::new(FakeDesign::default());
    let undo = Arc::new(FakeUndo::default());
    let lane = FeatureLane::new(
        db.pool.clone(),
        Ports {
            forge: fake.clone(),
            code: fake.clone(),
            runner: fake.clone(),
            inbox: Arc::new(DbInbox {
                pool: db.pool.clone(),
                repo,
            }),
            host: design,
            queue: Arc::new(DbQueue {
                pool: db.pool.clone(),
            }),
        },
    )
    .with_undo(undo.clone());
    let features = FeatureLoop::new(db.pool.clone(), lane).with_undo(undo.clone());
    World {
        db,
        repo,
        feature,
        undo,
        features,
    }
}

impl World {
    /// A merged entry of pull request 62 on `branch`.
    async fn merged_entry(&self, branch: &str) -> i64 {
        sqlx::query_scalar(
            "insert into queue_entries (repo_id, pr_number, branch, state, merged_sha)
             values ($1, 62, $2, 'merged', $3) returning id",
        )
        .bind(self.repo)
        .bind(branch)
        .bind(MERGED)
        .fetch_one(&self.db.pool)
        .await
        .unwrap()
    }

    /// An item bureau42 answered `answer`.
    async fn answered(&self, answer: &str) -> i64 {
        let item: i64 = sqlx::query_scalar(
            "insert into inbox_items (repo_id, kind, subject, title, options)
             values ($1, 'exception', 'feature #3', 'F3 stopped',
                 array['approve', 'retry', 'drop']) returning id",
        )
        .bind(self.repo)
        .fetch_one(&self.db.pool)
        .await
        .unwrap();
        let mut conn = self.db.pool.acquire().await.unwrap();
        b42_inbox::store::answer_as_bureau42(&mut conn, item, answer, None)
            .await
            .unwrap();
        item
    }

    /// The record of bureau42's decision, and the owner's request to undo it.
    async fn undone(&self, item: i64, case: &str, thing: String, answer: &str, asked: &str) -> i64 {
        let decision: i64 = sqlx::query_scalar(
            "insert into auto_decisions (period, item_id, item_case, thing, asked, answer, why,
                 undo, critical, head, decided_at)
             values (1, $1, $2, $3, $4, $5, 'It fits', 'Revert', true,
                 '1111111111111111111111111111111111111111', now() - interval '1 hour')
             returning number",
        )
        .bind(item)
        .bind(case)
        .bind(thing)
        .bind(asked)
        .bind(answer)
        .fetch_one(&self.db.pool)
        .await
        .unwrap();
        review::undo(&self.db.pool, decision).await.unwrap();
        decision
    }

    /// Run passes of the daemon until `sql`, with the decision bound, is true.
    async fn pass_until(&self, sql: &str, decision: i64, what: &str) {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            for task in self.features.pass().await.unwrap() {
                task.await.unwrap();
            }
            // The scheduler's own tasks outlive its pass.
            tokio::time::sleep(Duration::from_millis(100)).await;
            let done: bool = sqlx::query_scalar(sql)
                .bind(decision)
                .fetch_one(&self.db.pool)
                .await
                .unwrap();
            if done {
                return;
            }
            assert!(Instant::now() < end, "the feature loop did not {what}");
        }
    }

    async fn revert_and_merge(&self, decision: i64) {
        self.pass_until(
            "select exists (select 1 from queue_entries
             where branch = 'undo/' || $1::bigint and state = 'queued')",
            decision,
            "queue the revert",
        )
        .await;
        assert_eq!(*self.undo.reverts.lock().unwrap(), [vec![62]]);
        sqlx::query("update queue_entries set state = 'merged' where branch = $1")
            .bind(format!("undo/{decision}"))
            .execute(&self.db.pool)
            .await
            .unwrap();
        self.pass_until(
            "select state = 'done' from auto_undos where decision = $1",
            decision,
            "finish the undo",
        )
        .await;
    }

    async fn feature_state(&self) -> String {
        store::get(&self.db.pool, self.feature)
            .await
            .unwrap()
            .unwrap()
            .state
    }
}

#[tokio::test]
async fn f179_the_feature_loop_undoes_a_story_protected_path_of_a_built_feature() {
    let w = world("built").await;
    let plan = [Story {
        id: "writer".into(),
        n: Some(1),
        builds: vec![],
        title: "CSV writer".into(),
        after: vec![],
        paths: vec!["src/**".into()],
        spec: "Write rows.".into(),
        changes_tests: vec![],
    }];
    load_stories(&w.db.pool, w.feature, &plan).await.unwrap();
    let entry = w.merged_entry("story/3/writer").await;
    sqlx::query(
        "update stories set state = 'shipped', branch = 'story/3/writer', pr_number = 62,
             queue_entry_id = $2, merge_sha = $3, shipped_at = now() where feature_id = $1",
    )
    .bind(w.feature)
    .bind(entry)
    .bind(MERGED)
    .execute(&w.db.pool)
    .await
    .unwrap();
    let item = w.answered("approve").await;
    sqlx::query("update queue_entries set ask_item_id = $2 where id = $1")
        .bind(entry)
        .bind(item)
        .execute(&w.db.pool)
        .await
        .unwrap();
    let thing = format!("story {}/writer", w.feature);
    let decision = w
        .undone(item, "protected-path", thing, "approve", "A protected path")
        .await;

    w.revert_and_merge(decision).await;

    w.pass_until(
        "select exists (select 1 from stories s join queue_entries e on e.id = s.queue_entry_id
         where s.state = 'queued' and e.state = 'queued' and e.branch = 'story/3/writer'
             and $1::bigint is not null)",
        decision,
        "queue the story again",
    )
    .await;
    assert_eq!(w.feature_state().await, "building");
    w.db.drop().await;
}

#[tokio::test]
async fn f179_the_feature_loop_undoes_an_accept_retry_of_an_accepted_feature() {
    let w = world("accepted").await;
    let item = w.answered("retry").await;
    let entry = w.merged_entry("accept/3").await;
    let thing = format!("acceptance {}", w.feature);
    let asked = "F3 acceptance: accept step over budget\n\nThe acceptance of F3 stopped.\n\n\
                 What happened: accept step over budget.\n\n\
                 What was tried: the work of the `ready` state ran. The error text:\n\n\
                 over budget\n\nWhat each option does:\n- retry: run the step again\n";
    let decision = w.undone(item, "retry", thing, "retry", asked).await;
    // Merged after the decision, by the rerun.
    sqlx::query(
        "insert into accepts (feature_id, state, branch, pr_number, queue_entry_id, merge_sha,
             accepted_at, issue_closed)
         values ($1, 'accepted', 'accept/3', 62, $2, $3, now(), true)",
    )
    .bind(w.feature)
    .bind(entry)
    .bind(MERGED)
    .execute(&w.db.pool)
    .await
    .unwrap();

    w.revert_and_merge(decision).await;

    w.pass_until(
        "select exists (select 1 from accepts a join inbox_items i on i.id = a.inbox_item_id
         where a.state = 'exception' and i.answer is null and $1::bigint is not null)",
        decision,
        "ask again about the acceptance",
    )
    .await;
    assert_eq!(w.feature_state().await, "built");
    w.db.drop().await;
}
