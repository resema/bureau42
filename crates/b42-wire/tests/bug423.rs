//! #423: a lane lock held for the length of a step keeps a connection of the daemon's pool, so
//! enough runs leave none for the next run, the loops and the reads of a deploy's wait.

use async_trait::async_trait;
use b42_bug::fakes::*;
use b42_bug::ports::*;
use b42_bug::{Lane, Ports};
use b42_testdb::TestSchema;
use b42_wire::daemon::BugLoop;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::Semaphore;

/// Every step waits at the gate, as a long agent run does.
struct LongRunner {
    fake: Arc<Fake>,
    gate: Arc<Semaphore>,
    entered: Arc<AtomicUsize>,
}

#[async_trait]
impl StepRunner for LongRunner {
    async fn run(&self, req: &StepRequest) -> anyhow::Result<StepResult> {
        self.entered.fetch_add(1, Ordering::SeqCst);
        self.gate.acquire().await?.forget();
        self.fake.run(req).await
    }
}

/// `ASSUMPTION`: as many bug runs, one per repository, as the pool had connections when the bug
/// was filed. The story runs of the report hold no pooled connection of their own.
const RUNS: usize = 10;

#[tokio::test]
async fn bug423_long_runs_leave_the_daemons_pool_to_the_loops() {
    let schema = TestSchema::create("wire423").await;
    // The daemon's own pool: its size and its acquire timeout.
    let pool = b42_store::connect(&schema.url).await.unwrap();
    b42_store::migrate(&pool).await.unwrap();
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.issues.push(Issue {
            number: 7,
            title: "t".into(),
            body: "b".into(),
        });
        s.config = Some("test = \"uv run pytest\"\n".into());
    });
    let gate = Arc::new(Semaphore::new(0));
    let entered = Arc::new(AtomicUsize::new(0));
    let ports = Ports {
        forge: fake.clone(),
        code: fake.clone(),
        runner: Arc::new(LongRunner {
            fake: fake.clone(),
            gate: gate.clone(),
            entered: entered.clone(),
        }),
        queue: fake.clone(),
        inbox: fake.clone(),
    };
    let bugs = BugLoop::new(pool.clone(), Lane::new(pool.clone(), ports));

    // One after the other, so that each run is in its step before the next one starts.
    let mut handles = Vec::new();
    for run in 1..=RUNS {
        sqlx::query("insert into repos (name, github) values ($1, $2)")
            .bind(format!("r{run}"))
            .bind(format!("o/r{run}"))
            .execute(&pool)
            .await
            .expect("no connection to add a repository");
        handles.extend(bugs.pass().await.expect("the bug loop got no connection"));
        // Longer than the acquire timeout of the pool.
        for _ in 0..600 {
            if entered.load(Ordering::SeqCst) == run {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert_eq!(
            entered.load(Ordering::SeqCst),
            run,
            "bug run {run} never reached its step while {} others were going",
            run - 1
        );
    }

    // With every run going: a loop's pass, the heartbeat and the read of a deploy's wait.
    let (pass, beat, unsaved) = tokio::join!(
        bugs.pass(),
        b42_store::heartbeat::beat(&pool),
        b42_store::unsaved::any(&pool),
    );
    handles.extend(pass.expect("the bug loop got no connection"));
    beat.expect("the heartbeat got no connection");
    unsaved.expect("the deploy's wait got no connection");

    // The runs end without a script to answer them: only that they end matters.
    gate.add_permits(RUNS);
    for h in handles {
        h.await.unwrap();
    }
    pool.close().await;
}
