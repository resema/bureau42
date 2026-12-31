//! Story 209/s3: the bug lane takes in what `intake_bugs` accepts, not what `open_bugs` lists.

mod common;

use anyhow::{Result, bail};
use async_trait::async_trait;
use b42_bug::fakes::Fake;
use b42_bug::ports::*;
use b42_bug::{Lane, Ports};
use common::TestDb;
use std::sync::Arc;

/// Issues 7 and 8 are open; intake accepts 7 only.
struct Forge;

fn issue(number: i32, text: &str) -> Issue {
    Issue {
        number,
        title: format!("{text} title {number}"),
        body: format!("{text} body {number}"),
    }
}

#[async_trait]
impl IssueForge for Forge {
    async fn open_bugs(&self, _repo: &RepoRef) -> Result<Vec<Issue>> {
        Ok(vec![issue(7, "listed"), issue(8, "listed")])
    }

    async fn intake_bugs(&self, _repo: &RepoRef) -> Result<Vec<Issue>> {
        Ok(vec![issue(7, "checked")])
    }

    async fn create_bug(&self, _repo: &RepoRef, _title: &str, _body: &str) -> Result<i32> {
        bail!("intake opens no issue")
    }

    async fn comment(&self, _repo: &RepoRef, _issue: i32, _body: &str) -> Result<()> {
        bail!("intake writes no comment")
    }

    async fn close(&self, _repo: &RepoRef, _issue: i32, _comment: &str) -> Result<()> {
        bail!("intake closes no issue")
    }
}

#[tokio::test]
async fn sys157_bug_intake_records_only_the_accepted_bugs() {
    let db = TestDb::migrated().await;
    let repo: i64 =
        sqlx::query_scalar("insert into repos (name, github) values ('demo', 'o/r') returning id")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let fake = Arc::new(Fake::default());
    let lane = Lane::new(
        db.pool.clone(),
        Ports {
            forge: Arc::new(Forge),
            code: fake.clone(),
            runner: fake.clone(),
            queue: fake.clone(),
            inbox: fake.clone(),
        },
    );

    assert_eq!(lane.intake(repo).await.unwrap(), 1);
    assert_eq!(lane.intake(repo).await.unwrap(), 0);

    let bugs: Vec<(i32, String, String)> =
        sqlx::query_as("select issue_number, title, body from bugs order by issue_number")
            .fetch_all(&db.pool)
            .await
            .unwrap();
    assert_eq!(
        bugs,
        [(7, "checked title 7".into(), "checked body 7".into())]
    );
    db.drop().await;
}
