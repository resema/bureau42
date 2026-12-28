//! Story `requirements-daemon` of F149: `FeatureLoop::requirements_pass` runs
//! the pass of `requirements.rs` for every registered repository.

mod common;

use anyhow::{Result, bail};
use async_trait::async_trait;
use b42_bug::fakes::Fake;
use b42_bug::ports::*;
use b42_feature::fakes::FakeDesign;
use b42_feature::{FeatureLane, Ports};
use b42_wire::features::FeatureLoop;
use common::TestDb;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

const SYS: &str = "docs/requirements/system.md";
const STR: &str = "docs/requirements/stakeholder.md";

/// The default branch of one repository.
struct Main {
    default_branch: String,
    head: String,
    files: HashMap<String, String>,
}

/// A code host with the default branches of several repositories, by their
/// `github` name. It knows nothing about pull requests.
#[derive(Default)]
struct Host {
    repos: Mutex<HashMap<String, Main>>,
    /// Repositories for which every call fails.
    down: Mutex<HashSet<String>>,
    /// Reading `bureau42.toml` never returns, so a lane run does not end.
    hang_config: bool,
    /// Notified when a read of `bureau42.toml` hangs.
    hanging: Notify,
}

impl Host {
    /// The default branch of `github` has one StR and one SYS, both numbered
    /// `n`.
    fn add(&self, github: &str, default_branch: &str, n: u32) {
        let files = HashMap::from([
            (
                STR.to_owned(),
                format!("# Stakeholder requirements\n\n### StR-{n} Need {n}\n\nA need.\n"),
            ),
            (
                SYS.to_owned(),
                format!("# System requirements\n\n### SYS-{n} Do {n}\n\nIt does. (StR-{n}.)\n"),
            ),
        ]);
        self.repos.lock().unwrap().insert(
            github.into(),
            Main {
                default_branch: default_branch.into(),
                head: format!("head-{n}"),
                files,
            },
        );
    }

    fn set_down(&self, github: &str) {
        self.down.lock().unwrap().insert(github.into());
    }

    fn main<R>(&self, repo: &RepoRef, f: impl FnOnce(&Main) -> R) -> Result<R> {
        if self.down.lock().unwrap().contains(&repo.github) {
            bail!("fake: GitHub is down for {}", repo.github);
        }
        let repos = self.repos.lock().unwrap();
        let Some(main) = repos.get(&repo.github) else {
            bail!("fake: no repository {}", repo.github);
        };
        if repo.default_branch != main.default_branch {
            bail!("fake: no branch {}", repo.default_branch);
        }
        Ok(f(main))
    }
}

#[async_trait]
impl CodeHost for Host {
    async fn read_file(&self, repo: &RepoRef, git_ref: &str, path: &str) -> Result<Option<String>> {
        if path == "bureau42.toml" && self.hang_config {
            self.hanging.notify_one();
            return std::future::pending().await;
        }
        self.main(repo, |m| {
            if git_ref != m.head && git_ref != m.default_branch {
                bail!("fake: no ref {git_ref}");
            }
            Ok(m.files.get(path).cloned())
        })?
    }

    async fn main_head(&self, repo: &RepoRef) -> Result<String> {
        self.main(repo, |m| m.head.clone())
    }

    async fn list_dir(&self, _: &RepoRef, _: &str, _: &str) -> Result<Vec<String>> {
        unimplemented!()
    }

    async fn push_branch(&self, _: &RepoRef, _: &Path, _: &str, _: bool) -> Result<String> {
        unimplemented!()
    }

    async fn pr_files(&self, _: &RepoRef, _: i32) -> Result<Vec<String>> {
        unimplemented!()
    }

    async fn pr_head_sha(&self, _: &RepoRef, _: i32) -> Result<String> {
        unimplemented!()
    }

    async fn ci_status(&self, _: &RepoRef, _: &str) -> Result<CiStatus> {
        unimplemented!()
    }

    async fn ci_tests(&self, _: &RepoRef, _: &str) -> Result<Result<Vec<TestCase>, String>> {
        unimplemented!()
    }

    async fn test_report(&self, _: &RepoRef, _: &str) -> Result<Report> {
        unimplemented!()
    }

    async fn parent_sha(&self, _: &RepoRef, _: &str) -> Result<String> {
        unimplemented!()
    }

    async fn open_pr(&self, _: &RepoRef, _: &str, _: &str, _: &str) -> Result<i32> {
        unimplemented!()
    }

    async fn edit_pr_body(&self, _: &RepoRef, _: i32, _: &str) -> Result<()> {
        unimplemented!()
    }

    async fn branch_commits(&self, _: &RepoRef, _: &str) -> Result<Vec<BranchCommit>> {
        unimplemented!()
    }

    async fn pr_merge_sha(&self, _: &RepoRef, _: i32) -> Result<Option<String>> {
        unimplemented!()
    }

    async fn main_ci_status(&self, _: &RepoRef, _: &str) -> Result<CiStatus> {
        unimplemented!()
    }
}

fn feature_loop(db: &TestDb, host: Arc<Host>) -> FeatureLoop {
    let fake = Arc::new(Fake::default());
    let design = Arc::new(FakeDesign::default());
    let lane = FeatureLane::new(
        db.pool.clone(),
        Ports {
            forge: fake.clone(),
            code: host,
            runner: fake.clone(),
            inbox: design.clone(),
            host: design,
            queue: fake,
        },
    );
    FeatureLoop::new(db.pool.clone(), lane)
}

async fn requirements_pass(features: &FeatureLoop) {
    tokio::time::timeout(Duration::from_secs(30), features.requirements_pass())
        .await
        .expect("the requirements pass ends")
        .unwrap();
}

/// The ids of the default branch's requirements of `repo` in Postgres, sorted
/// by bytes (`SYS` before `StR`).
async fn ids(db: &TestDb, repo: i64) -> Vec<String> {
    let mut ids: Vec<String> =
        sqlx::query_scalar("select id from requirements where repo_id = $1 and feature_id is null")
            .bind(repo)
            .fetch_all(&db.pool)
            .await
            .unwrap();
    ids.sort();
    ids
}

#[tokio::test]
async fn the_requirements_pass_runs_for_every_registered_repository() {
    let db = TestDb::migrated().await;
    let host = Arc::new(Host::default());
    let one = db.repo("one", "o/one").await;
    host.add("o/one", "main", 1);
    // Its default branch is not `main`: the pass gets it as registered.
    let two: i64 = sqlx::query_scalar(
        "insert into repos (name, github, default_branch) \
         values ('two', 'o/two', 'trunk') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    host.add("o/two", "trunk", 2);

    requirements_pass(&feature_loop(&db, host)).await;

    assert_eq!(ids(&db, one).await, ["SYS-1", "StR-1"]);
    assert_eq!(ids(&db, two).await, ["SYS-2", "StR-2"]);
    db.drop().await;
}

#[tokio::test]
async fn one_failing_repository_does_not_stop_the_requirements_pass_of_the_other() {
    let db = TestDb::migrated().await;
    let host = Arc::new(Host::default());
    // The failing one is registered first, so it comes first.
    let broken = db.repo("broken", "o/broken").await;
    host.add("o/broken", "main", 1);
    host.set_down("o/broken");
    let fine = db.repo("fine", "o/fine").await;
    host.add("o/fine", "main", 2);

    // The error is logged, not returned.
    requirements_pass(&feature_loop(&db, host)).await;

    assert_eq!(ids(&db, fine).await, ["SYS-2", "StR-2"]);
    assert_eq!(ids(&db, broken).await, Vec::<String>::new());
    db.drop().await;
}

#[tokio::test]
async fn a_running_lane_step_does_not_hold_up_the_requirements_pass() {
    let db = TestDb::migrated().await;
    let host = Arc::new(Host {
        hang_config: true,
        ..Host::default()
    });
    let repo = db.repo("demo", "o/demo").await;
    host.add("o/demo", "main", 1);
    let features = feature_loop(&db, host.clone());

    let running = features.pass().await.unwrap();
    tokio::time::timeout(Duration::from_secs(30), host.hanging.notified())
        .await
        .expect("the lane run is under way");

    requirements_pass(&features).await;

    assert_eq!(ids(&db, repo).await, ["SYS-1", "StR-1"]);
    for task in running {
        task.abort();
        let _ = task.await;
    }
    db.drop().await;
}
