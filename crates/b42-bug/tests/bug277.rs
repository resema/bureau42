//! Bug #277: Reproduce force-pushed a bug branch that held someone else's
//! commit.

mod common;

use b42_bug::fakes::*;
use b42_bug::ports::*;
use b42_bug::store;
use b42_bug::{Lane, Outcome, Ports};
use common::TestDb;
use std::sync::Arc;

#[tokio::test]
async fn bug277_reproduce_does_not_force_push_over_a_commit_it_did_not_make() {
    let db = TestDb::migrated().await;
    let fake = Arc::new(Fake::default());
    fake.with(|f| {
        f.issues.push(Issue {
            number: 7,
            title: "Wrong total".into(),
            body: "The total is wrong.".into(),
        });
        f.config = Some("test = \"uv run pytest\"\n".into());
        // `bug/7` is on the remote already, with a fix made by hand.
        f.branch_commits.push(BranchCommit {
            message: "Correct the total by hand".into(),
            merge: false,
        });
        f.reproduce.push_back(StepScript::ok(vec![commit(
            "Reproduce #7: Wrong total",
            &[(
                "tests/test_total.py",
                &["def test_total():", "    assert 0"],
            )],
        )]));
    });
    let (repo_id,): (i64,) =
        sqlx::query_as("insert into repos (name, github) values ('demo', 'o/r') returning id")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let lane = Lane::new(
        db.pool.clone(),
        Ports {
            forge: fake.clone(),
            code: fake.clone(),
            runner: fake.clone(),
            queue: fake.clone(),
            inbox: fake.clone(),
        },
    );
    lane.intake(repo_id).await.unwrap();
    let id = store::list(&db.pool).await.unwrap()[0].id;

    for _ in 0..10 {
        if lane.tick(id).await.unwrap() != Outcome::Advanced {
            break;
        }
    }

    let pushes = fake.with(|f| f.pushes.clone());
    assert!(
        !pushes
            .iter()
            .any(|(branch, _, force)| branch == "bug/7" && *force),
        "Reproduce force-pushed over a commit it did not make: {pushes:?}"
    );
    db.drop().await;
}
