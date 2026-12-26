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
use tokio::task::JoinHandle;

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

impl World {
    async fn issue_state(&self, repo: i64, issue: i32) -> Option<String> {
        sqlx::query_scalar("select state from bugs where repo_id = $1 and issue_number = $2")
            .bind(repo)
            .bind(issue)
            .fetch_optional(&self.db.pool)
            .await
            .unwrap()
    }

    /// One pass; returns once the reproduce step of issue 7 of the slow repo
    /// waits at the gate.
    async fn hold_the_slow_step(&self) -> Vec<JoinHandle<()>> {
        let handles = self.bugs.pass().await.unwrap();
        for _ in 0..200 {
            if self.entered.load(Ordering::SeqCst) == 1 {
                return handles;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("the slow step never started");
    }

    /// Passes go on, the gate stays shut, until `done` holds or 5 s are over.
    async fn passes_until(
        &self,
        repo: i64,
        issue: i32,
        handles: &mut Vec<JoinHandle<()>>,
        done: impl Fn(Option<&str>) -> bool,
    ) -> Option<String> {
        let mut state = self.issue_state(repo, issue).await;
        for _ in 0..200 {
            if done(state.as_deref()) {
                break;
            }
            handles.extend(self.bugs.pass().await.unwrap());
            tokio::time::sleep(Duration::from_millis(25)).await;
            state = self.issue_state(repo, issue).await;
        }
        state
    }

    async fn open_the_gate(self, handles: Vec<JoinHandle<()>>) {
        self.gate.add_permits(100);
        for h in handles {
            h.await.unwrap();
        }
        self.db.drop().await;
    }
}

#[tokio::test]
async fn bug143_a_green_fix_moves_on_while_another_bug_of_the_repo_runs_a_step() {
    let w = world().await;
    // Recorded before issue 7, its fix pushed, CI still running.
    sqlx::query(
        "insert into bugs (repo_id, issue_number, title, body, state, branch, green_sha) \
         values ($1, 8, 't', 'b', 'fixing', 'bug/8', 'fix8')",
    )
    .bind(w.slow)
    .execute(&w.db.pool)
    .await
    .unwrap();
    let mut handles = w.hold_the_slow_step().await;
    assert_eq!(w.issue_state(w.slow, 8).await.as_deref(), Some("fixing"));

    w.fake.with(|f| f.ci.insert("fix8".into(), ci_green()));
    let state = w
        .passes_until(w.slow, 8, &mut handles, |s| s != Some("fixing"))
        .await;
    assert_ne!(
        state.as_deref(),
        Some("fixing"),
        "the green fix waits for the other bug's step"
    );
    assert_eq!(w.entered.load(Ordering::SeqCst), 1, "one step at a time");
    w.open_the_gate(handles).await;
}

#[tokio::test]
async fn bug143_a_new_issue_is_recorded_while_a_step_of_the_repo_runs() {
    let w = world().await;
    let mut handles = w.hold_the_slow_step().await;

    w.fake.with(|f| {
        f.issues.push(Issue {
            number: 9,
            title: "t".into(),
            body: "b".into(),
        })
    });
    let state = w
        .passes_until(w.slow, 9, &mut handles, |s| s.is_some())
        .await;
    assert_eq!(state.as_deref(), Some("recorded"), "SYS-1: no intake");
    assert_eq!(w.entered.load(Ordering::SeqCst), 1, "one step at a time");
    w.open_the_gate(handles).await;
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
