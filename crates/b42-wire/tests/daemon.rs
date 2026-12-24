mod common;

use async_trait::async_trait;
use b42_bug::fakes::*;
use b42_bug::ports::*;
use b42_bug::{Lane, Ports};
use b42_wire::daemon::{BugLoop, run_lane};
use common::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::Semaphore;

/// The repository named `slow` waits at the gate before its step runs.
struct SlowRunner {
    fake: Arc<Fake>,
    gate: Arc<Semaphore>,
    entered: Arc<AtomicUsize>,
}

#[async_trait]
impl StepRunner for SlowRunner {
    async fn run(&self, req: &StepRequest) -> anyhow::Result<StepResult> {
        if req.repo.name == "slow" {
            self.entered.fetch_add(1, Ordering::SeqCst);
            self.gate.acquire().await?.forget();
        }
        self.fake.run(req).await
    }
}

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    gate: Arc<Semaphore>,
    entered: Arc<AtomicUsize>,
    bugs: BugLoop,
    slow: i64,
    fast: i64,
}

fn reproduce() -> StepScript {
    StepScript::ok(vec![commit(
        "Reproduce #7: t",
        &[(
            "tests/test_model.py",
            &["def test_x():", "    assert False"],
        )],
    )])
}

async fn world() -> World {
    let db = TestDb::migrated().await;
    let slow = db.repo("slow", "o/slow").await;
    let fast = db.repo("fast", "o/fast").await;
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.issues.push(Issue {
            number: 7,
            title: "t".into(),
            body: "b".into(),
        });
        s.config = Some("test = \"uv run pytest\"\n".into());
        s.reproduce.push_back(reproduce());
        s.reproduce.push_back(reproduce());
    });
    let gate = Arc::new(Semaphore::new(0));
    let entered = Arc::new(AtomicUsize::new(0));
    let ports = Ports {
        forge: fake.clone(),
        code: fake.clone(),
        runner: Arc::new(SlowRunner {
            fake: fake.clone(),
            gate: gate.clone(),
            entered: entered.clone(),
        }),
        queue: fake.clone(),
        inbox: fake.clone(),
    };
    let bugs = BugLoop::new(db.pool.clone(), Lane::new(db.pool.clone(), ports));
    World {
        db,
        fake,
        gate,
        entered,
        bugs,
        slow,
        fast,
    }
}

impl World {
    async fn state(&self, repo: i64) -> Option<String> {
        sqlx::query_scalar("select state from bugs where repo_id = $1")
            .bind(repo)
            .fetch_optional(&self.db.pool)
            .await
            .unwrap()
    }

    async fn until(&self, repo: i64, state: &str) {
        for _ in 0..200 {
            if self.state(repo).await.as_deref() == Some(state) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!(
            "repo {repo} never reached {state}: {:?}",
            self.state(repo).await
        );
    }
}

#[tokio::test]
async fn sys14_a_long_step_of_one_repo_does_not_block_another_and_is_not_started_twice() {
    let w = world().await;
    let handles = w.bugs.pass().await.unwrap();
    assert_eq!(handles.len(), 2);

    // The fast repo gets through while the slow one waits inside its step.
    w.until(w.fast, "reproducing").await;
    // The slow repo's tick runs concurrently: its bug row may not exist yet
    // when the fast one is through. Wait until its step is inside the gate,
    // which happens only after the bug is recorded.
    for _ in 0..200 {
        if w.entered.load(Ordering::SeqCst) == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(
        w.entered.load(Ordering::SeqCst),
        1,
        "the slow step never started"
    );
    assert_eq!(w.state(w.slow).await.as_deref(), Some("recorded"));
    assert!(w.bugs.is_running(w.slow));

    // The next pass skips the repo whose tick is still running.
    for _ in 0..100 {
        if !w.bugs.is_running(w.fast) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let second = w.bugs.pass().await.unwrap();
    assert_eq!(second.len(), 1, "only the fast repo starts again");
    for h in second {
        h.await.unwrap();
    }
    assert_eq!(w.entered.load(Ordering::SeqCst), 1);

    // Let the slow step finish.
    w.gate.add_permits(1);
    for h in handles {
        h.await.unwrap();
    }
    assert_eq!(w.state(w.slow).await.as_deref(), Some("reproducing"));
    assert!(!w.bugs.is_running(w.slow));
    assert_eq!(w.fake.with(|f| f.runs.len()), 2);
    w.db.drop().await;
}

#[tokio::test]
async fn sys14_a_repo_whose_lane_another_process_holds_is_left_alone() {
    let w = world().await;
    w.gate.add_permits(10);
    let mut other = w.db.pool.acquire().await.unwrap();
    let got: bool =
        sqlx::query_scalar("select pg_try_advisory_lock(hashtext(current_schema() || ':bug'), $1)")
            .bind(w.fast as i32)
            .fetch_one(&mut *other)
            .await
            .unwrap();
    assert!(got);
    let lane = Lane::new(
        w.db.pool.clone(),
        Ports {
            forge: w.fake.clone(),
            code: w.fake.clone(),
            runner: w.fake.clone(),
            queue: w.fake.clone(),
            inbox: w.fake.clone(),
        },
    );
    run_lane(&w.db.pool, &lane, w.fast).await.unwrap();
    assert_eq!(w.state(w.fast).await, None, "no intake without the lock");

    // The merge queue's lock on the same repository is another namespace.
    let queue_lock: bool = sqlx::query_scalar(
        "select pg_try_advisory_lock(hashtext(current_schema() || ':queue'), $1)",
    )
    .bind(w.slow as i32)
    .fetch_one(&mut *other)
    .await
    .unwrap();
    assert!(queue_lock);
    run_lane(&w.db.pool, &lane, w.slow).await.unwrap();
    assert_eq!(w.state(w.slow).await.as_deref(), Some("reproducing"));
    drop(other.detach());
    w.db.drop().await;
}

#[tokio::test]
async fn a_failing_tick_is_reported_and_the_loop_goes_on() {
    let w = world().await;
    // no reproduce script for the second run: the fake errors for one repo
    w.fake.with(|f| {
        f.reproduce.clear();
        f.reproduce.push_back(reproduce());
    });
    w.gate.add_permits(10);
    for h in w.bugs.pass().await.unwrap() {
        h.await.unwrap();
    }
    let states = [w.state(w.slow).await, w.state(w.fast).await];
    assert!(states.contains(&Some("reproducing".into())));
    assert!(states.contains(&Some("recorded".into())));
    w.db.drop().await;
}
