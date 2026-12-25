//! G3 B6: a three-story feature (A and B in parallel, C after both) from `planned` to `built`,
//! through the scheduler and the story lane with the fake runner, code host and Inbox.
//!
//! The fake queue merges every entry at once, so a story that turns green is shipped in the same
//! pass (B3).
//!
//! The default cap (3): A and B run at the same time, and the fake serves each run by its step
//! and story.

mod common;

use b42_bug::fakes::{Fake, StepScript, ci_green, ci_red, commit, failed_test};
use b42_bug::ports::CiStatus;
use b42_feature::cut::{Story, load_stories};
use b42_feature::fakes::FakeDesign;
use b42_feature::sched::Scheduler;
use b42_feature::store;
use b42_feature::story::branch;
use b42_feature::story::{Ports, StoryLane};
use common::TestDb;
use std::sync::Arc;
use std::time::Duration;

const ISSUE: i32 = 3;

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    sched: Scheduler,
    repo: i64,
    feature: i64,
}

fn story(id: &str, after: &[&str]) -> Story {
    Story {
        n: None,
        builds: vec![],
        changes_tests: vec![],
        id: id.into(),
        title: format!("Story {id}"),
        after: after.iter().map(|a| (*a).to_owned()).collect(),
        paths: vec![format!("src/{id}/**"), format!("tests/test_{id}.py")],
        spec: format!("Do the work of {id}."),
    }
}

/// A `planned` feature with stories a and b (no `after`) and c (after a and b).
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
    let plan = vec![story("a", &[]), story("b", &[]), story("c", &["a", "b"])];
    load_stories(&db.pool, feature, &plan).await.unwrap();
    fake.with(|f| {
        f.run_time = Duration::from_millis(200);
        f.files.insert(
            "docs/features/3/feature.md".into(),
            "# Export as CSV\n## Acceptance demo\nGiven a\nWhen b\nThen c\n".into(),
        );
    });
    let lane = StoryLane::new(
        db.pool.clone(),
        Ports {
            code: fake.clone(),
            runner: fake.clone(),
            queue: fake.clone(),
            inbox: design.clone(),
            host: design.clone(),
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
    /// The scripted Test and Build runs and the CI results of one story (red on the Test
    /// push, green on the Build push).
    fn script(&self, id: &str) {
        let test_file = format!("tests/test_{id}.py");
        let code_file = format!("src/{id}/main.py");
        let test_line = format!("def test_{id}_works():");
        self.fake.with(|f| {
            let test = StepScript::ok(vec![commit(
                &format!("Test 3/{id}: Story {id}"),
                &[(&test_file, &[&test_line, "    assert False"])],
            )]);
            let build = StepScript::ok(vec![commit(
                &format!("Build 3/{id}: Story {id}"),
                &[(&code_file, &["def run(): ..."])],
            )]);
            for (step, script) in [("test", test), ("build", build)] {
                f.story_scripts
                    .insert((step.into(), id.into()), [script].into());
            }
            let ci = [
                ci_red(vec![failed_test(
                    &format!("tests.test_{id}"),
                    &format!("test_{id}_works"),
                )]),
                ci_green(),
            ];
            f.ci_for_branches.insert(branch(ISSUE, id), ci.into());
        });
    }

    async fn pass(&self) {
        self.sched.run_repo(self.repo).await.unwrap();
        self.sched.idle().await;
    }

    async fn states(&self) -> Vec<(String, String)> {
        sqlx::query_as(
            "select story_id, state from stories where feature_id = $1 order by position",
        )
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
async fn b6_a_and_b_ship_in_one_pass_c_waits_and_the_feature_reaches_built() {
    let w = world().await;
    w.script("a");
    w.script("b");
    w.script("c");

    // One pass: the feature turns `building`; A and B start together, run to a green PR, and
    // the lane queues and ships them; C waits for both.
    w.pass().await;
    assert_eq!(w.fake.with(|f| f.max_running), 2, "A and B overlap");
    assert_eq!(w.feature_state().await, "building");
    let s = w.states().await;
    assert_eq!(state_of(&s, "a"), "shipped");
    assert_eq!(state_of(&s, "b"), "shipped");
    assert_eq!(state_of(&s, "c"), "waiting");
    let started: Vec<(String, bool)> = sqlx::query_as(
        "select story_id, started_at is not null from stories where feature_id = $1 order by position",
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

    w.fake.with(|f| assert_eq!(f.enqueued.len(), 2));

    // C is released once both are shipped, and runs to shipped.
    w.pass().await;
    assert_eq!(state_of(&w.states().await, "c"), "shipped");
    assert_eq!(w.feature_state().await, "building");
    w.fake.with(|f| assert_eq!(f.prs.len(), 3));

    // Everything shipped and CI on main green: `built`, with no Inbox item raised on the way.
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
    w.pass().await;
    w.fake.with(|f| f.main_ci = CiStatus::Pending);
    w.pass().await;
    assert_eq!(w.feature_state().await, "building");
    w.fake.with(|f| f.main_ci = ci_green());
    w.pass().await;
    assert_eq!(w.feature_state().await, "built");
    w.db.drop().await;
}

/// The lane queues each green story and marks it `shipped` when the queue merges it (B3), with
/// `pr_number` and `shipped_at` set for the `built` check.
#[tokio::test]
async fn b6_green_stories_are_queued_and_shipped_by_the_lane() {
    let w = world().await;
    for id in ["a", "b", "c"] {
        w.script(id);
    }
    for _ in 0..6 {
        w.pass().await;
    }
    assert_eq!(w.feature_state().await, "built");
    w.fake.with(|f| assert_eq!(f.enqueued.len(), 3));
    let (n,): (i64,) = sqlx::query_as(
        "select count(*) from stories where pr_number is not null and shipped_at is not null \
         and queue_entry_id is not null",
    )
    .fetch_one(&w.db.pool)
    .await
    .unwrap();
    assert_eq!(n, 3);
    w.db.drop().await;
}
