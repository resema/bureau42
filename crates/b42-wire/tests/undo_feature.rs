//! Story `undo-feature` of F179 (ADR-0034): the feature loop of the daemon reaches a feature
//! with an open undo also in the states the lane otherwise leaves to the scheduler.

mod common;

use async_trait::async_trait;
use b42_auto::review;
use b42_auto::undo::{MergedPull, Revert};
use b42_bug::fakes::Fake;
use b42_bug::ports::RepoRef;
use b42_feature::fakes::FakeDesign;
use b42_feature::ports::UndoHost;
use b42_feature::{FeatureLane, Ports, store};
use b42_wire::features::run_lane;
use common::TestDb;
use std::sync::{Arc, Mutex};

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

async fn undo_of_a_merged_intent(state: &str) {
    let db = TestDb::migrated().await;
    let repo = db.repo("demo", "o/demo").await;
    store::insert_new(&db.pool, repo, 3, "Export as CSV", "Users want a CSV.")
        .await
        .unwrap();
    let feature = store::list(&db.pool).await.unwrap()[0].id;
    let entry: i64 = sqlx::query_scalar(
        "insert into queue_entries (repo_id, pr_number, branch, state, merged_sha)
         values ($1, 50, 'feature/3', 'merged', '0000000000000000000000000000000000000032')
         returning id",
    )
    .bind(repo)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    sqlx::query(
        "update features set state = $2, pr_number = 50, queue_entry_id = $3, started_at = now()
         where id = $1",
    )
    .bind(feature)
    .bind(state)
    .bind(entry)
    .execute(&db.pool)
    .await
    .unwrap();
    let item: i64 = sqlx::query_scalar(
        "insert into inbox_items (repo_id, kind, subject, title, options)
         values ($1, 'intent', 'feature #3', 'Intent of F3',
             array['approve', 'send back', 'drop']) returning id",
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
    let decision: i64 = sqlx::query_scalar(
        "insert into auto_decisions (period, item_id, item_case, thing, asked, answer, why, undo,
             critical, head)
         values (1, $1, 'intent', $2, 'Intent of F3', 'approve', 'It fits', 'Revert', true,
             '1111111111111111111111111111111111111111') returning number",
    )
    .bind(item)
    .bind(format!("feature {feature}"))
    .fetch_one(&db.pool)
    .await
    .unwrap();
    review::undo(&db.pool, decision).await.unwrap();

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
            inbox: design.clone(),
            host: design.clone(),
            queue: fake.clone(),
        },
    )
    .with_undo(undo.clone());

    run_lane(&db.pool, &lane, repo).await.unwrap();

    assert_eq!(*undo.reverts.lock().unwrap(), [vec![50]], "{state}");
    let queued: i64 = sqlx::query_scalar(
        "select count(*) from queue_entries where branch = $1 and state = 'queued'",
    )
    .bind(format!("undo/{decision}"))
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(queued, 1, "{state}");
    assert!(design.of_kind("intent").is_empty(), "{state}");

    sqlx::query("update queue_entries set state = 'merged' where branch = $1")
        .bind(format!("undo/{decision}"))
        .execute(&db.pool)
        .await
        .unwrap();
    // The rewind and the raised item may take more than one run.
    for _ in 0..3 {
        run_lane(&db.pool, &lane, repo).await.unwrap();
    }

    let row = store::get(&db.pool, feature).await.unwrap().unwrap();
    assert_eq!(row.state, "shaped", "{state}");
    assert_eq!(design.of_kind("intent").len(), 1, "{state}");
    db.drop().await;
}

#[tokio::test]
async fn f179_the_feature_loop_undoes_the_intent_of_a_planned_feature() {
    undo_of_a_merged_intent("planned").await;
}

#[tokio::test]
async fn f179_the_feature_loop_undoes_the_intent_of_a_building_feature() {
    undo_of_a_merged_intent("building").await;
}
