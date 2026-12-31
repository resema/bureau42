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

/// bureau42 answers `item` as auto mode does: the row and the record of the decision.
/// Returns the words that name it.
async fn bureau42_answers(db: &TestDb, item: i64, option: &str, note: &str) -> String {
    let mut conn = db.pool.acquire().await.unwrap();
    b42_inbox::store::answer_as_bureau42(&mut conn, item, option, Some(note))
        .await
        .unwrap();
    let decision: i64 = sqlx::query_scalar(
        "insert into auto_decisions \
         (period, item_id, item_case, thing, asked, answer, note, why, undo, critical) \
         values (1, $1, 'c', 't', 'a', $2, $3, 'w', 'u', false) returning number",
    )
    .bind(item)
    .bind(option)
    .bind(note)
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    b42_inbox::author_words(b42_inbox::Author::Bureau42 {
        decision,
        kept: false,
    })
}

#[tokio::test]
async fn f179_the_bug_lanes_inbox_passes_note_and_author_into_the_rerun() {
    use b42_bug::fakes::{Fake, StepScript};
    let db = TestDb::migrated().await;
    let repo_id = db.repo("demo", "o/r").await;
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.issues.push(Issue {
            number: 7,
            title: "t".into(),
            body: "b".into(),
        });
        for _ in 0..2 {
            s.reproduce
                .push_back(StepScript::failed(FailReason::Budget, "over budget"));
        }
    });
    let lane = b42_bug::Lane::new(
        db.pool.clone(),
        b42_bug::Ports {
            forge: fake.clone(),
            code: fake.clone(),
            runner: fake.clone(),
            queue: fake.clone(),
            inbox: Arc::new(DbInbox::new(db.pool.clone(), Arc::new(Rec::default()))),
        },
    );
    lane.intake(repo_id).await.unwrap();
    let id = b42_bug::store::list(&db.pool).await.unwrap()[0].id;
    lane.tick(id).await.unwrap();
    let item = b42_bug::store::get(&db.pool, id)
        .await
        .unwrap()
        .unwrap()
        .inbox_item_id
        .unwrap();
    let words = bureau42_answers(&db, item, "retry", "try a smaller test").await;
    lane.tick(id).await.unwrap();
    lane.tick(id).await.unwrap();
    let runs = fake.with(|s| s.runs.clone());
    assert_eq!(runs.len(), 2);
    assert!(runs[1].prompt.contains(&words), "{}", runs[1].prompt);
    assert!(runs[1].prompt.contains("try a smaller test"));
    db.drop().await;
}

#[tokio::test]
async fn f179_the_feature_inbox_passes_the_author_into_the_shape_rerun() {
    use b42_bug::fakes::{Fake, StepScript};
    let db = TestDb::migrated().await;
    let repo_id = db.repo("demo", "o/r").await;
    b42_feature::store::insert_new(&db.pool, repo_id, 3, "Export", "body")
        .await
        .unwrap();
    let id = b42_feature::store::list(&db.pool).await.unwrap()[0].id;
    sqlx::query("update features set state = 'shaped', pr_number = 101 where id = $1")
        .bind(id)
        .execute(&db.pool)
        .await
        .unwrap();
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.shape
            .push_back(StepScript::failed(FailReason::Budget, "over budget"));
    });
    let design = Arc::new(b42_feature::fakes::FakeDesign::default());
    let lane = b42_feature::FeatureLane::new(
        db.pool.clone(),
        b42_feature::Ports {
            forge: fake.clone(),
            code: fake.clone(),
            runner: fake.clone(),
            inbox: Arc::new(DbInbox::new(db.pool.clone(), Arc::new(Rec::default()))),
            host: design.clone(),
            queue: fake.clone(),
        },
    );
    lane.tick(id).await.unwrap();
    let item = b42_feature::store::get(&db.pool, id)
        .await
        .unwrap()
        .unwrap()
        .inbox_item_id
        .unwrap();
    let words = bureau42_answers(&db, item, "send back", "Also TSV").await;
    lane.tick(id).await.unwrap();
    lane.tick(id).await.unwrap();
    let runs = fake.with(|s| s.runs.clone());
    let shape = runs.iter().find(|r| r.step == Step::Shape).unwrap();
    let note = shape
        .context_pack
        .iter()
        .find(|(n, _)| n == "30-auto-note.md")
        .unwrap_or_else(|| panic!("no 30-auto-note.md"));
    assert!(
        note.1.contains(&words) && note.1.contains("Also TSV"),
        "{}",
        note.1
    );
    db.drop().await;
}
