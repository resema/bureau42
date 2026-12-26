mod common;

use b42_bug::ports::*;
use b42_inbox::Notifier;
use b42_wire::inbox::DbInbox;
use b42_wire::queue::DbQueue;
use common::*;
use std::sync::{Arc, Mutex};

fn repo(id: i64) -> RepoRef {
    RepoRef {
        id,
        name: "demo".into(),
        github: "o/r".into(),
        default_branch: "main".into(),
    }
}

#[tokio::test]
async fn sys6_enqueue_inserts_a_queued_entry_and_entry_reads_its_state() {
    let db = TestDb::migrated().await;
    let id = db.repo("demo", "o/r").await;
    let q = DbQueue::new(db.pool.clone());
    let e = q.enqueue(&repo(id), 101, "bug/7").await.unwrap();
    let st = q.entry(e).await.unwrap();
    assert_eq!(
        st,
        QueueEntryState {
            state: QueueState::Queued,
            detail: String::new()
        }
    );
    // the same pull request again: the open entry is returned
    assert_eq!(q.enqueue(&repo(id), 101, "bug/7").await.unwrap(), e);

    sqlx::query("update queue_entries set state = 'failed', detail = 'CI failed' where id = $1")
        .bind(e)
        .execute(&db.pool)
        .await
        .unwrap();
    let st = q.entry(e).await.unwrap();
    assert_eq!(st.state, QueueState::Failed);
    assert_eq!(st.detail, "CI failed");
    assert!(q.entry(9999).await.is_err());

    // SYS-62: a failed entry whose item the owner refused is their word.
    let item: i64 = sqlx::query_scalar(
        "insert into inbox_items (kind, subject, title, options, answer, note)
         values ('exception', 's', 't', '{approve,send back,drop}', 'send back', 'why not')
         returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    sqlx::query("update queue_entries set ask_item_id = $2 where id = $1")
        .bind(e)
        .bind(item)
        .execute(&db.pool)
        .await
        .unwrap();
    let st = q.entry(e).await.unwrap();
    assert_eq!(
        (st.state, st.detail.as_str()),
        (QueueState::SentBack, "why not")
    );
    sqlx::query("update inbox_items set answer = 'drop' where id = $1")
        .bind(item)
        .execute(&db.pool)
        .await
        .unwrap();
    assert_eq!(q.entry(e).await.unwrap().state, QueueState::Dropped);
    db.drop().await;
}

#[derive(Default)]
struct Rec(Mutex<Vec<(String, String)>>);

impl Notifier for Rec {
    fn notify(&self, title: &str, body: &str) {
        self.0.lock().unwrap().push((title.into(), body.into()));
    }
}

#[tokio::test]
async fn sys8_an_exception_is_raised_with_a_toast_and_the_answer_is_read_back() {
    let db = TestDb::migrated().await;
    let rec = Arc::new(Rec::default());
    let inbox = DbInbox::new(db.pool.clone(), rec.clone());
    let id = inbox
        .raise_exception(
            "bug #7",
            "Bug #7: fix step failed",
            "body",
            &["retry", "drop"],
        )
        .await
        .unwrap();
    assert_eq!(rec.0.lock().unwrap().len(), 1);
    assert_eq!(rec.0.lock().unwrap()[0].0, "bug #7 needs you");
    assert_eq!(inbox.answer(id).await.unwrap(), None);

    b42_inbox::store::answer(&db.pool, id, "retry", None)
        .await
        .unwrap();
    assert_eq!(inbox.answer(id).await.unwrap().as_deref(), Some("retry"));
    let (kind,): (String,) = sqlx::query_as("select kind from inbox_items where id = $1")
        .bind(id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(kind, "exception");
    assert!(inbox.answer(9999).await.is_err());
    db.drop().await;
}

#[tokio::test]
async fn sys20_the_feature_inbox_raises_an_intent_and_reads_the_answer_with_its_note() {
    use b42_feature::FeatureInbox;
    let db = TestDb::migrated().await;
    let rec = Arc::new(Rec::default());
    let inbox = DbInbox::new(db.pool.clone(), rec.clone());
    let id = inbox
        .raise(
            "intent",
            "feature #3",
            "Intent of feature #3: Export",
            "see the pull request",
            &["approve", "send back", "drop"],
        )
        .await
        .unwrap();
    assert_eq!(rec.0.lock().unwrap()[0].0, "feature #3 needs you");
    assert_eq!(FeatureInbox::answer(&inbox, id).await.unwrap(), None);
    // The store refuses `send back` without a note.
    let no_note = b42_inbox::store::answer(&db.pool, id, "send back", None).await;
    assert_eq!(no_note, Err(b42_inbox::store::AnswerError::NoteRequired));
    b42_inbox::store::answer(&db.pool, id, "send back", Some(" Also TSV "))
        .await
        .unwrap();
    let a = FeatureInbox::answer(&inbox, id).await.unwrap().unwrap();
    assert_eq!(
        (a.option.as_str(), a.note.as_deref()),
        ("send back", Some("Also TSV"))
    );
    db.drop().await;
}
