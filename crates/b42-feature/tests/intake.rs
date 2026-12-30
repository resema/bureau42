mod common;

use async_trait::async_trait;
use b42_bug::ports::{Issue, RepoRef};
use b42_feature::fakes::FakeForge;
use b42_feature::ports::FeatureForge;
use b42_feature::state::State;
use b42_feature::{intake, intake_all, store};
use common::TestDb;
use std::sync::Mutex;

async fn world() -> (TestDb, FakeForge, i64) {
    let db = TestDb::migrated().await;
    let (repo_id,): (i64,) = sqlx::query_as(
        "insert into repos (name, github) values ('demo', 'resema/bureau42-demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    (db, FakeForge::default(), repo_id)
}

#[tokio::test]
async fn sys16_intake_records_open_feature_issues_once_as_idea() {
    let (db, forge, repo) = world().await;
    forge.add(3, "Export as CSV", &["feature"], true);
    forge.add(4, "Dark mode", &["feature", "ui"], true);
    assert_eq!(intake(&db.pool, &forge, repo).await.unwrap(), 2);
    assert_eq!(intake(&db.pool, &forge, repo).await.unwrap(), 0);
    let fs = store::list(&db.pool).await.unwrap();
    assert_eq!(fs.len(), 2);
    assert!(fs.iter().all(|f| f.state().unwrap() == State::Idea));
    assert_eq!(fs[0].issue_number, 3);
    assert_eq!(fs[0].title, "Export as CSV");
    assert_eq!(fs[0].repo_name, "demo");
    db.drop().await;
}

#[tokio::test]
async fn sys16_intake_without_new_issues_uses_no_feature_id() {
    let (db, forge, repo) = world().await;
    forge.add(3, "Export as CSV", &["feature"], true);
    intake(&db.pool, &forge, repo).await.unwrap();
    for _ in 0..3 {
        assert_eq!(intake(&db.pool, &forge, repo).await.unwrap(), 0);
    }
    forge.add(5, "Another", &["feature"], true);
    assert_eq!(intake(&db.pool, &forge, repo).await.unwrap(), 1);
    let ids: Vec<i64> = store::list(&db.pool)
        .await
        .unwrap()
        .iter()
        .map(|f| f.id)
        .collect();
    assert_eq!(ids, vec![1, 2]);
    db.drop().await;
}

#[tokio::test]
async fn sys16_intake_ignores_closed_and_unlabelled_issues() {
    let (db, forge, repo) = world().await;
    forge.add(1, "Closed idea", &["feature"], false);
    forge.add(2, "Not a feature", &["bug"], true);
    forge.add(3, "No label", &[], true);
    assert_eq!(intake(&db.pool, &forge, repo).await.unwrap(), 0);
    assert!(store::list(&db.pool).await.unwrap().is_empty());
    db.drop().await;
}

#[tokio::test]
async fn sys16_intake_all_covers_every_registered_repo() {
    let (db, forge, _) = world().await;
    sqlx::query("insert into repos (name, github) values ('two', 'resema/two')")
        .execute(&db.pool)
        .await
        .unwrap();
    forge.add(3, "Export as CSV", &["feature"], true);
    // The fake answers the same for both repos: one feature per repo.
    assert_eq!(intake_all(&db.pool, &forge).await.unwrap(), 2);
    assert_eq!(intake_all(&db.pool, &forge).await.unwrap(), 0);
    db.drop().await;
}

/// One open `feature` issue whose text can be edited between passes.
struct EditableForge(Mutex<Issue>);

#[async_trait]
impl FeatureForge for EditableForge {
    async fn open_features(&self, _repo: &RepoRef) -> anyhow::Result<Vec<Issue>> {
        Ok(vec![self.0.lock().unwrap().clone()])
    }
}

#[tokio::test]
async fn bug260_an_edit_of_an_idea_issue_updates_title_and_body() {
    let (db, _, repo) = world().await;
    let forge = EditableForge(Mutex::new(Issue {
        number: 257,
        title: "Old title".into(),
        body: "old body".into(),
    }));
    intake(&db.pool, &forge, repo).await.unwrap();
    {
        let mut issue = forge.0.lock().unwrap();
        issue.title = "New title".into();
        issue.body = "new body".into();
    }
    // An edit is not a new feature.
    assert_eq!(intake(&db.pool, &forge, repo).await.unwrap(), 0);
    let fs = store::list(&db.pool).await.unwrap();
    assert_eq!(fs.len(), 1);
    assert_eq!(fs[0].state().unwrap(), State::Idea);
    assert_eq!(
        (fs[0].title.as_str(), fs[0].body.as_str()),
        ("New title", "new body")
    );
    db.drop().await;
}

#[tokio::test]
async fn sys16_save_keeps_state_and_exception_resume_point() {
    let (db, forge, repo) = world().await;
    forge.add(3, "Export as CSV", &["feature"], true);
    intake(&db.pool, &forge, repo).await.unwrap();
    let mut f = store::list(&db.pool).await.unwrap().remove(0);
    f.transition(State::Shaped).unwrap();
    f.transition(State::Exception).unwrap();
    store::save(&db.pool, &f).await.unwrap();
    let mut f = store::get(&db.pool, f.id).await.unwrap().unwrap();
    assert_eq!(f.state, "exception");
    assert_eq!(f.resume_state.as_deref(), Some("shaped"));
    assert!(f.transition(State::Cut).is_err());
    f.transition(State::Shaped).unwrap();
    assert_eq!(f.resume_state, None);
    db.drop().await;
}
