//! Bug #387: F367 reached `built` with `satisfied` stories that no step ran and no spec on
//! main. The stories are written as they were found: `satisfied`, with no row in `step_runs`.

mod common;

use anyhow::Result;
use async_trait::async_trait;
use b42_bug::fakes::{Fake, ci_green};
use b42_feature::Outcome;
use b42_feature::fakes::FakeDesign;
use b42_feature::sched::{Scheduler, StoryStepper};
use b42_feature::store;
use common::TestDb;
use std::sync::{Arc, Mutex};

/// Records which stories were ticked, and runs nothing.
#[derive(Default)]
struct IdleStepper {
    ticks: Mutex<Vec<String>>,
}

#[async_trait]
impl StoryStepper for IdleStepper {
    async fn tick(&self, _feature_id: i64, story_id: &str) -> Result<Outcome> {
        self.ticks.lock().unwrap().push(story_id.to_owned());
        Ok(Outcome::Waiting)
    }
}

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    design: Arc<FakeDesign>,
    stepper: Arc<IdleStepper>,
    sched: Scheduler,
    repo: i64,
}

/// Feature #367, `planned`, with the stories `design`, `adapter` and `budget`, all `waiting`.
/// CI on main is green. No spec is on main.
async fn world() -> World {
    let db = TestDb::migrated().await;
    let fake = Arc::new(Fake::default());
    fake.with(|s| s.main_ci = ci_green());
    let design = Arc::new(FakeDesign::default());
    let stepper = Arc::new(IdleStepper::default());
    let repo: i64 = sqlx::query_scalar(
        "insert into repos (name, github) values ('demo', 'o/demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    store::insert_new(&db.pool, repo, 367, "Kimi 3", "body")
        .await
        .unwrap();
    db.exec("update features set state = 'planned'")
        .await
        .unwrap();
    db.exec(
        "insert into stories (feature_id, story_id, position, title, after, paths, spec) \
         select f.id, v.id, v.pos, v.id, '{}', '{src/**}', 'spec' from features f, \
         (values ('design', 0), ('adapter', 1), ('budget', 2)) as v (id, pos)",
    )
    .await
    .unwrap();
    let sched = Scheduler::new(
        db.pool.clone(),
        fake.clone(),
        design.clone(),
        stepper.clone(),
        2.0,
    );
    World {
        db,
        fake,
        design,
        stepper,
        sched,
        repo,
    }
}

impl World {
    async fn pass(&self) {
        self.sched.run_repo(self.repo).await.unwrap();
        self.sched.idle().await;
    }

    async fn feature_state(&self) -> String {
        sqlx::query_scalar("select state from features")
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn bug387_satisfied_stories_that_no_step_ran_do_not_build_the_feature() {
    let w = world().await;
    // The spec is on main, so only the missing runs are wrong here.
    w.fake.with(|s| {
        s.files.insert(
            "docs/features/367/feature.md".into(),
            "# Kimi 3\n\n## Acceptance demo\n".into(),
        );
    });
    w.db.exec("update stories set state = 'satisfied'")
        .await
        .unwrap();

    w.pass().await;
    w.pass().await;

    assert_ne!(
        w.feature_state().await,
        "built",
        "no step ran for any story"
    );
    assert!(
        w.design.with(|d| !d.items.is_empty()),
        "the Inbox says nothing about satisfied stories that no step ran"
    );
    w.db.drop().await;
}

#[tokio::test]
async fn bug387_a_feature_without_its_spec_on_main_does_not_reach_building() {
    let w = world().await;

    w.pass().await;
    w.pass().await;

    assert_ne!(w.feature_state().await, "building", "no spec is on main");
    let ticks = w.stepper.ticks.lock().unwrap().clone();
    assert!(
        ticks.is_empty(),
        "stories of a feature without a spec ran: {ticks:?}"
    );
    assert!(
        w.design.with(|d| !d.items.is_empty()),
        "the Inbox says nothing about the missing spec"
    );
    w.db.drop().await;
}
