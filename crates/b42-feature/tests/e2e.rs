//! G3 B6: a three-slice feature (A and B in parallel, C after both) from `planned` to `built`,
//! through the scheduler and the slice lane with the fake runner, code host and Inbox.
//!
//! B3 (slice queueing) is not on main yet, so the lane leaves a slice `green`. The first test
//! plays the queue by hand (`shipped`); the ignored one is the same run with no hand and waits
//! for B3.

mod common;

use b42_bug::fakes::{Fake, StepScript, ci_green, ci_red, commit, failed_test};
use b42_bug::ports::CiStatus;
use b42_feature::cut::{Slice, load_slices};
use b42_feature::fakes::FakeDesign;
use b42_feature::sched::Scheduler;
use b42_feature::slice::{Ports, SliceLane};
use b42_feature::store;
use common::TestDb;
use std::sync::Arc;

const ISSUE: i32 = 3;

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    sched: Scheduler,
    repo: i64,
    feature: i64,
}

fn slice(id: &str, after: &[&str]) -> Slice {
    Slice {
        id: id.into(),
        title: format!("Slice {id}"),
        after: after.iter().map(|a| (*a).to_owned()).collect(),
        paths: vec![format!("src/{id}/**"), format!("tests/test_{id}.py")],
        spec: format!("Do the work of {id}."),
    }
}

/// A `planned` feature with slices a and b (no `after`) and c (after a and b).
async fn world() -> World {
    let db = TestDb::migrated().await;
    let fake = Arc::new(Fake::default());
    let design = Arc::new(FakeDesign::default());
    let (repo,): (i64,) = sqlx::query_as(
        "insert into repos (name, github) values ('demo', 'resema/bureau42-demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    store::insert_new(&db.pool, repo, ISSUE, "Export as CSV", "Users want a CSV.")
        .await
        .unwrap();
    let feature = store::list(&db.pool).await.unwrap()[0].id;
    sqlx::query("update features set state = 'planned' where id = $1")
        .bind(feature)
        .execute(&db.pool)
        .await
        .unwrap();
    let plan = vec![slice("a", &[]), slice("b", &[]), slice("c", &["a", "b"])];
    load_slices(&db.pool, feature, &plan).await.unwrap();
    fake.with(|f| {
        f.files.insert(
            "docs/features/3/feature.md".into(),
            "# Export as CSV\n## Acceptance demo\nGiven a\nWhen b\nThen c\n".into(),
        );
    });
    let lane = SliceLane::new(
        db.pool.clone(),
        Ports {
            code: fake.clone(),
            runner: fake.clone(),
            inbox: design.clone(),
        },
    );
    let sched = Scheduler::new(
        db.pool.clone(),
        fake.clone(),
        design.clone(),
        Arc::new(lane),
        2.0,
    );
    World {
        db,
        fake,
        sched,
        repo,
        feature,
    }
}

impl World {
    /// The scripted Test and Build runs and the CI results of one slice, in the order the
    /// scheduler reaches it (red on the Test push, green on the Build push).
    fn script(&self, id: &str) {
        let test_file = format!("tests/test_{id}.py");
        let code_file = format!("src/{id}/main.py");
        let test_line = format!("def test_{id}_works():");
        self.fake.with(|f| {
            f.test.push_back(StepScript::ok(vec![commit(
                &format!("Test 3/{id}: Slice {id}"),
                &[(&test_file, &[&test_line, "    assert False"])],
            )]));
            f.build.push_back(StepScript::ok(vec![commit(
                &format!("Build 3/{id}: Slice {id}"),
                &[(&code_file, &["def run(): ..."])],
            )]));
            f.ci_for_pushes.extend([
                ci_red(vec![failed_test(
                    &format!("tests.test_{id}"),
                    &format!("test_{id}_works"),
                )]),
                ci_green(),
            ]);
        });
    }

    async fn pass(&self) {
        self.sched.run_repo(self.repo).await.unwrap();
    }

    async fn states(&self) -> Vec<(String, String)> {
        sqlx::query_as("select slice_id, state from slices where feature_id = $1 order by position")
            .bind(self.feature)
            .fetch_all(&self.db.pool)
            .await
            .unwrap()
    }

    async fn feature_state(&self) -> String {
        store::get(&self.db.pool, self.feature)
            .await
            .unwrap()
            .unwrap()
            .state
    }
}

fn state_of(v: &[(String, String)], id: &str) -> String {
    v.iter().find(|(i, _)| i == id).unwrap().1.clone()
}

#[tokio::test]
async fn b6_a_and_b_start_together_c_waits_and_the_feature_reaches_built() {
    let w = world().await;
    w.script("a");
    w.script("b");
    w.script("c");

    // One pass: the feature turns `building`; A and B both start (the cap is 3) and run to a
    // green PR; C waits for both.
    w.pass().await;
    assert_eq!(w.feature_state().await, "building");
    let s = w.states().await;
    assert_eq!(state_of(&s, "a"), "green");
    assert_eq!(state_of(&s, "b"), "green");
    assert_eq!(state_of(&s, "c"), "waiting");
    let started: Vec<(String, bool)> = sqlx::query_as(
        "select slice_id, started_at is not null from slices where feature_id = $1 order by position",
    )
    .bind(w.feature)
    .fetch_all(&w.db.pool)
    .await
    .unwrap();
    assert_eq!(
        started,
        [("a".into(), true), ("b".into(), true), ("c".into(), false)]
    );
    w.fake.with(|f| assert_eq!(f.prs.len(), 2));

    // TODO(B3): the queue ships a green slice. Played by hand here: PR merged -> `shipped`.
    ship(&w, &["a", "b"]).await;

    // C is released once both are shipped, and runs to green.
    w.pass().await;
    assert_eq!(state_of(&w.states().await, "c"), "green");
    assert_eq!(w.feature_state().await, "building");
    w.fake.with(|f| assert_eq!(f.prs.len(), 3));

    // Everything shipped and CI on main green: `built`, with no Inbox item raised on the way.
    ship(&w, &["c"]).await;
    w.pass().await;
    assert_eq!(w.feature_state().await, "built");
    let (n,): (i64,) = sqlx::query_as("select count(*) from inbox_items")
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
    assert_eq!(n, 0, "the run needs no touch");
    w.db.drop().await;
}

#[tokio::test]
async fn b6_main_ci_not_green_keeps_the_feature_building() {
    let w = world().await;
    for id in ["a", "b", "c"] {
        w.script(id);
    }
    w.pass().await;
    ship(&w, &["a", "b"]).await;
    w.pass().await;
    ship(&w, &["c"]).await;
    w.fake.with(|f| f.main_ci = CiStatus::Pending);
    w.pass().await;
    assert_eq!(w.feature_state().await, "building");
    w.fake.with(|f| f.main_ci = ci_green());
    w.pass().await;
    assert_eq!(w.feature_state().await, "built");
    w.db.drop().await;
}

/// The same run with no hand: the lane must queue each green slice and mark it `shipped` when
/// the queue merges it. Needs B3 (slice queueing).
#[tokio::test]
#[ignore = "TODO(B3): slice queueing; the lane leaves a green slice green until B3"]
async fn b6_todo_b3_green_slices_are_queued_and_shipped_by_the_lane() {
    let w = world().await;
    for id in ["a", "b", "c"] {
        w.script(id);
    }
    for _ in 0..6 {
        w.pass().await;
    }
    assert_eq!(w.feature_state().await, "built");
    w.fake.with(|f| assert_eq!(f.enqueued.len(), 3));
    w.db.drop().await;
}

/// Stand in for the merge queue: the slices' pull requests are merged.
async fn ship(w: &World, ids: &[&str]) {
    for id in ids {
        sqlx::query(
            "update slices set state = 'shipped', shipped_at = now() \
             where feature_id = $1 and slice_id = $2 and state = 'green'",
        )
        .bind(w.feature)
        .bind(*id)
        .execute(&w.db.pool)
        .await
        .unwrap();
    }
}
