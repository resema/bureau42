mod common;

use b42_feature::ids::{self, Block};
use b42_feature::store;
use b42_pack::Kind;
use common::TestDb;

#[tokio::test]
async fn ids_features_reserving_at_once_get_disjoint_blocks() {
    let db = TestDb::migrated().await;
    let (repo_id,): (i64,) = sqlx::query_as(
        "insert into repos (name, github) values ('demo', 'resema/bureau42-demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    for issue in 1..=8 {
        store::insert_new(&db.pool, repo_id, issue, "t", "b")
            .await
            .unwrap();
    }
    let features = store::list(&db.pool).await.unwrap();
    let mut tasks = Vec::new();
    for f in features {
        for kind in [Kind::Str, Kind::Sys, Kind::Adr] {
            let (pool, f) = (db.pool.clone(), f.clone());
            // The docs hold up to 4: every block must start above that.
            tasks.push(tokio::spawn(async move {
                (kind, ids::reserve(&pool, &f, kind, 4).await.unwrap())
            }));
        }
    }
    let mut all: Vec<(Kind, Block)> = Vec::new();
    for t in tasks {
        all.push(t.await.unwrap());
    }
    for kind in [Kind::Str, Kind::Sys, Kind::Adr] {
        let mut blocks: Vec<Block> = all
            .iter()
            .filter(|(k, _)| *k == kind)
            .map(|(_, b)| *b)
            .collect();
        blocks.sort_by_key(|b| b.first);
        assert_eq!(blocks.len(), 8);
        assert!(blocks[0].first >= 5, "{kind:?}: {blocks:?}");
        for pair in blocks.windows(2) {
            assert!(
                pair[0].last() < pair[1].first,
                "{kind:?} overlaps: {blocks:?}"
            );
        }
    }
    db.drop().await;
}

#[tokio::test]
async fn ids_reserving_twice_returns_the_same_block() {
    let db = TestDb::migrated().await;
    let (repo_id,): (i64,) = sqlx::query_as(
        "insert into repos (name, github) values ('demo', 'resema/bureau42-demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    store::insert_new(&db.pool, repo_id, 1, "t", "b")
        .await
        .unwrap();
    let f = store::list(&db.pool).await.unwrap().remove(0);
    assert_eq!(ids::get(&db.pool, f.id, Kind::Sys).await.unwrap(), None);
    let a = ids::reserve(&db.pool, &f, Kind::Sys, 5).await.unwrap();
    let b = ids::reserve(&db.pool, &f, Kind::Sys, 99).await.unwrap();
    assert_eq!(
        a,
        Block {
            first: 6,
            count: 10
        }
    );
    assert_eq!(a, b);
    assert_eq!(ids::get(&db.pool, f.id, Kind::Sys).await.unwrap(), Some(a));
    db.drop().await;
}
