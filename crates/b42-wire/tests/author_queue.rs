//! What a lane reads of a queue entry that was sent back says who sent it (F179).

mod common;

use b42_bug::ports::*;
use b42_inbox::store::{answer, answer_as_bureau42};
use b42_wire::queue::DbQueue;
use common::*;

/// A failed entry whose open item then gets `send back`. Returns (entry, item).
async fn entry(db: &TestDb, pr: i32) -> (i64, i64) {
    let item: i64 = sqlx::query_scalar(
        "insert into inbox_items (kind, subject, title, options)
         values ('exception', 's', 't', '{approve,send back,drop}') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let entry: i64 = sqlx::query_scalar(
        "insert into queue_entries (repo_id, pr_number, branch, state, ask_item_id)
         select id, $1, 'bug/7', 'failed', $2 from repos returning id",
    )
    .bind(pr)
    .bind(item)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    (entry, item)
}

async fn bureau42(db: &TestDb, item: i64, review: Option<&str>) -> i64 {
    let mut conn = db.pool.acquire().await.unwrap();
    answer_as_bureau42(&mut conn, item, "send back", Some("why not"))
        .await
        .unwrap();
    sqlx::query_scalar(
        "insert into auto_decisions (period, item_id, item_case, thing, asked, answer, note, \
         why, undo, critical, review) \
         values (1, $1, 'protected', 't', 'a', 'send back', 'why not', 'w', 'u', true, $2) \
         returning number",
    )
    .bind(item)
    .bind(review)
    .fetch_one(&mut *conn)
    .await
    .unwrap()
}

#[tokio::test]
async fn sys95_a_lane_reads_bureau42_as_the_author_of_a_send_back() {
    let db = TestDb::migrated().await;
    db.repo("demo", "o/r").await;
    let q = DbQueue::new(db.pool.clone());

    let (e, item) = entry(&db, 1).await;
    let n = bureau42(&db, item, None).await;
    let st = q.entry(e).await.unwrap();
    assert_eq!(st.state, QueueState::SentBack);
    let author = format!("bureau42 in auto mode, unconfirmed (ASSUMPTION), decision {n}");
    assert!(st.detail.contains(&author), "{}", st.detail);
    assert!(st.detail.contains("why not"), "{}", st.detail);

    // Kept by the owner, or answered by them: the note alone, as before.
    let (e, item) = entry(&db, 2).await;
    bureau42(&db, item, Some("kept")).await;
    let st = q.entry(e).await.unwrap();
    assert_eq!(
        (st.state, st.detail.as_str()),
        (QueueState::SentBack, "why not")
    );

    let (e, item) = entry(&db, 3).await;
    answer(&db.pool, item, "send back", Some("why not"))
        .await
        .unwrap();
    let st = q.entry(e).await.unwrap();
    assert_eq!(
        (st.state, st.detail.as_str()),
        (QueueState::SentBack, "why not")
    );
    db.drop().await;
}
