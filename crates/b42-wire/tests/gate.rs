//! #190, story story-gate: the gate of `b42-wire` (SYS-122), alone, under the scheduler and in
//! the runner's rule for a bug put first. No Codex key and no call to OpenAI.
//!
//! ASSUMPTION: the names `RegistryGate::new(pool, registry, window_pu)`,
//! `Scheduler::with_gate` and `AgentRunner::execute_gated`.
mod common;

use anyhow::Result;
use async_trait::async_trait;
use b42_agents::{AgentTable, Registry};
use b42_bug::fakes::Fake;
use b42_bug::ports::{PlanWindowHeld, RepoRef, Step, StepRequest, StepStatus};
use b42_feature::Outcome;
use b42_feature::fakes::FakeDesign;
use b42_feature::ports::StepGate;
use b42_feature::sched::{Scheduler, StoryStepper};
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_wire::agent::AgentRunner;
use b42_wire::gate::RegistryGate;
use common::*;
use sqlx::PgPool;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MODEL: &str = "gpt-test.1";
const CODEX_STREAM: &str = include_str!("../../b42-agent-codex/tests/fixtures/exec-json.jsonl");
const PRICE: &str = "[codex_price.\"gpt-test.1\"]\ninput = 2000.0\ncached_input = 500.0\n\
                     output = 8000.0\n";
const WINDOW_PU: f64 = 2.0;

static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The settings file of this test program, and the turn to write it.
struct Config {
    file: PathBuf,
    _turn: tokio::sync::MutexGuard<'static, ()>,
}

impl Config {
    async fn with(text: &str) -> Config {
        let turn = TURN.lock().await;
        let file = std::env::temp_dir().join(format!("b42-wire-gate-{}.toml", std::process::id()));
        b42_store::settings::enable_file(file.clone());
        let config = Config { file, _turn: turn };
        config.write(text);
        config
    }

    fn write(&self, text: &str) {
        std::fs::write(&self.file, text).unwrap();
    }
}

/// `steps` routed to Codex with [`MODEL`], the rest to Claude.
fn codex_for(steps: &[&str]) -> Registry {
    let text: String = steps
        .iter()
        .map(|s| format!("[agent.steps.{s}]\nagent = \"codex\"\nmodel = \"{MODEL}\"\n"))
        .collect();
    Registry::from_table(AgentTable::parse(&text).unwrap()).unwrap()
}

fn gate(db: &TestDb, registry: Registry) -> RegistryGate {
    RegistryGate::new(db.pool.clone(), registry, WINDOW_PU)
}

async fn count(pool: &PgPool, table: &str) -> i64 {
    sqlx::query_scalar(&format!("select count(*) from {table}"))
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn bug(db: &TestDb, repo: i64, issue: i32, state: &str) -> i64 {
    sqlx::query_scalar(
        "insert into bugs (repo_id, issue_number, title, state) \
         values ($1, $2, 't', $3) returning id",
    )
    .bind(repo)
    .bind(issue)
    .bind(state)
    .fetch_one(&db.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn gate_judges_each_step_by_the_limit_of_its_cli_and_records_no_run() {
    let _config = Config::with(PRICE).await;
    let db = TestDb::migrated().await;
    b42_testdb::seed_usage_reading(&db.pool, 99.0).await;
    let gate = gate(&db, codex_for(&["test"]));

    assert_eq!(gate.waits(Step::Test).await.unwrap(), None);
    for step in [Step::Build, Step::Resolve] {
        let why = gate.waits(step).await.unwrap().expect("Claude's window");
        assert!(why.contains("99 %"), "{step:?}: {why}");
    }
    assert_eq!(count(&db.pool, "step_runs").await, 0);
    db.drop().await;
}

#[tokio::test]
async fn gate_gives_the_codex_budgets_reason_and_holds_no_claude_step() {
    let config = Config::with(PRICE).await;
    let db = TestDb::migrated().await;
    b42_testdb::seed_usage_reading(&db.pool, 10.0).await;
    let routed = gate(&db, codex_for(&["test"]));

    for (settings, named) in [
        (
            format!("codex_daily_budget_usd = 0\n{PRICE}"),
            "daily Codex budget",
        ),
        (
            format!("codex_monthly_budget_usd = 0\ncodex_daily_budget_usd = 5\n{PRICE}"),
            "monthly Codex budget",
        ),
        (String::new(), MODEL),
    ] {
        // Read at each use: the same gate sees the change.
        config.write(&settings);
        let why = routed.waits(Step::Test).await.unwrap().expect(named);
        assert!(why.contains(named), "{why}");
        assert_eq!(routed.waits(Step::Build).await.unwrap(), None, "{named}");
    }

    // A route that names no model has no price.
    config.write(PRICE);
    let table = AgentTable::parse("[agent.steps.test]\nagent = \"codex\"\n").unwrap();
    let unnamed = gate(&db, Registry::from_table(table).unwrap());
    let why = unnamed.waits(Step::Test).await.unwrap().expect("no model");
    assert!(why.contains("names no model"), "{why}");
    assert_eq!(count(&db.pool, "step_runs").await, 0);
    db.drop().await;
}

#[tokio::test]
async fn gate_counts_the_claude_runs_in_flight_as_the_runner_does() {
    let _config = Config::with("").await;
    let db = TestDb::migrated().await;
    let repo = db.repo("demo", "o/r").await;
    let id = bug(&db, repo, 7, "recorded").await;
    // Just under the limit of 85 %.
    b42_testdb::seed_usage_reading(&db.pool, 84.0).await;
    let gate = gate(&db, codex_for(&[]));
    assert_eq!(gate.waits(Step::Build).await.unwrap(), None);

    sqlx::query(
        "insert into step_runs (bug_id, step, input_hash, status, agent) \
         values ($1, 'fix', 'h', 'running', 'claude')",
    )
    .bind(id)
    .execute(&db.pool)
    .await
    .unwrap();
    let why = gate.waits(Step::Build).await.unwrap();
    assert!(why.is_some(), "no room beside the run in flight");
    db.drop().await;
}

#[tokio::test]
async fn gate_holds_a_claude_step_on_an_unread_window_with_its_reason_and_reads_nothing() {
    let _config = Config::with("").await;
    let db = TestDb::migrated().await;
    let gate = gate(&db, codex_for(&[]));

    assert!(gate.waits(Step::Build).await.unwrap().is_some());
    assert_eq!(count(&db.pool, "plan_usage_readings").await, 0);

    let mut conn = db.pool.acquire().await.unwrap();
    b42_store::usage::record_read_failure(&mut conn, "the login expired")
        .await
        .unwrap();
    drop(conn);
    let why = gate.waits(Step::Build).await.unwrap().expect("unread");
    assert!(why.contains("the login expired"), "{why}");
    assert_eq!(count(&db.pool, "plan_usage_readings").await, 1);
    assert_eq!(count(&db.pool, "step_runs").await, 0);

    // A later pass judges again.
    b42_testdb::seed_usage_reading(&db.pool, 10.0).await;
    assert_eq!(gate.waits(Step::Build).await.unwrap(), None);
    db.drop().await;
}

/// Moves a `ready` story to `testing`.
struct Stepper {
    pool: PgPool,
    ticks: Mutex<Vec<String>>,
}

#[async_trait]
impl StoryStepper for Stepper {
    async fn tick(&self, feature_id: i64, story_id: &str) -> Result<Outcome> {
        self.ticks.lock().unwrap().push(story_id.to_owned());
        let r = sqlx::query(
            "update stories set state = 'testing' \
             where feature_id = $1 and story_id = $2 and state = 'ready'",
        )
        .bind(feature_id)
        .bind(story_id)
        .execute(&self.pool)
        .await?;
        Ok(if r.rows_affected() == 1 {
            Outcome::Advanced
        } else {
            Outcome::Waiting
        })
    }
}

/// A `planned` feature with these stories, and a scheduler with the gate.
struct World {
    db: TestDb,
    repo: i64,
    stepper: Arc<Stepper>,
    sched: Scheduler,
}

async fn world(stories: &[&str], registry: Registry) -> World {
    let db = TestDb::migrated().await;
    let repo = db.repo("demo", "o/r").await;
    b42_feature::store::insert_new(&db.pool, repo, 3, "Export", "body")
        .await
        .unwrap();
    let feature: i64 = sqlx::query_scalar("update features set state = 'planned' returning id")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    for (i, id) in stories.iter().enumerate() {
        sqlx::query(
            "insert into stories (feature_id, story_id, position, title, after, paths, spec) \
             values ($1, $2, $3, $2, '{}', '{src/**}', 'spec')",
        )
        .bind(feature)
        .bind(*id)
        .bind(i as i32)
        .execute(&db.pool)
        .await
        .unwrap();
    }
    let stepper = Arc::new(Stepper {
        pool: db.pool.clone(),
        ticks: Mutex::default(),
    });
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.files
            .insert("docs/features/3/feature.md".into(), "# Export\n".into());
    });
    let sched = Scheduler::new(
        db.pool.clone(),
        fake,
        Arc::new(FakeDesign::default()),
        stepper.clone(),
        WINDOW_PU,
    )
    .with_gate(Arc::new(gate(&db, registry)));
    World {
        db,
        repo,
        stepper,
        sched,
    }
}

impl World {
    async fn pass(&self) {
        tokio::time::timeout(Duration::from_secs(10), async {
            self.sched.run_repo(self.repo).await.unwrap();
            self.sched.idle().await;
        })
        .await
        .expect("the pass ends");
    }

    async fn state(&self, story: &str) -> String {
        sqlx::query_scalar("select state from stories where story_id = $1")
            .bind(story)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn waiting_stories_do_not_block_codex() {
    let _config = Config::with(PRICE).await;
    let w = world(&["a", "b", "c", "d"], codex_for(&["test"])).await;
    sqlx::query("update stories set state = 'building' where story_id <> 'd'")
        .execute(&w.db.pool)
        .await
        .unwrap();
    b42_testdb::seed_usage_reading(&w.db.pool, 99.0).await;
    w.pass().await;
    assert_eq!(w.state("d").await, "testing");
    let ticks = w.stepper.ticks.lock().unwrap().clone();
    assert!(ticks.iter().all(|s| s == "d"), "{ticks:?}");
    w.db.drop().await;
}

#[tokio::test]
async fn gate_a_step_held_for_an_expired_reading_starts_after_a_current_one() {
    let _config = Config::with("").await;
    let w = world(&["a"], codex_for(&[])).await;
    sqlx::query(
        "insert into plan_usage_readings (at, five_hour_pct, five_hour_resets_at) \
         values (now() - interval '6 hours', 10, now() - interval '1 hour')",
    )
    .execute(&w.db.pool)
    .await
    .unwrap();
    w.pass().await;
    assert_eq!(w.state("a").await, "ready");
    assert!(w.stepper.ticks.lock().unwrap().is_empty());

    b42_testdb::seed_usage_reading(&w.db.pool, 10.0).await;
    w.pass().await;
    assert_eq!(w.state("a").await, "testing");
    w.db.drop().await;
}

#[tokio::test]
async fn a_waiting_bug_put_first_holds_no_codex_run() {
    let _config = Config::with(PRICE).await;
    let db = TestDb::migrated().await;
    let repo = db.repo("demo", "o/r").await;
    // The bug put first: its next step is fix, on Claude.
    let chosen = bug(&db, repo, 8, "red").await;
    let second = bug(&db, repo, 9, "recorded").await;
    let third = bug(&db, repo, 10, "recorded").await;
    b42_store::first::choose(&db.pool, 8, None).await.unwrap();
    b42_testdb::seed_usage_reading(&db.pool, 99.0).await;
    let gate = gate(&db, codex_for(&["reproduce"]));

    let root = tmp("gate-first");
    let (git_base, _bare, _clone) = remote_and_clone(&root);
    let rt = FakeRuntime::with_lines(CODEX_STREAM.lines().map(String::from).collect());
    let runner = AgentRunner {
        pool: db.pool.clone(),
        runtime: rt.clone(),
        tokens: FakeToken("sk-fake-codex".into()),
        agent: b42_agents::recorded_agent(Some("codex")).unwrap(),
        image: "img".into(),
        runs_dir: root.join("runs"),
        budget_tokens: 5_000_000,
        timeout: Duration::from_secs(5),
        git_base,
    };
    let reproduce = |bug_id| StepRequest {
        repo: RepoRef {
            id: repo,
            name: "demo".into(),
            github: "o/r".into(),
            default_branch: "main".into(),
        },
        step: Step::Reproduce,
        bug_id,
        story_id: None,
        prompt: "write a test".into(),
        context_pack: vec![],
        base_branch: "main".into(),
        merge_branch: None,
        handoff: None,
    };

    let done = runner
        .execute_gated(&reproduce(second), Some(MODEL), None, &gate)
        .await
        .unwrap();
    assert_eq!(done.status, StepStatus::Succeeded);
    assert_eq!(rt.starts(), 1);
    let still = b42_store::first::read(&db.pool).await.unwrap();
    assert_eq!(still.map(|f| f.bug_id), Some(chosen), "the choice stays");

    // Room in Claude's window again: the bug's fix could start, so it holds.
    b42_testdb::seed_usage_reading(&db.pool, 10.0).await;
    let err = match runner
        .execute_gated(&reproduce(third), Some(MODEL), None, &gate)
        .await
    {
        Ok(r) => panic!("expected to wait, got {:?}", r.status),
        Err(e) => e,
    };
    let held = err.downcast_ref::<PlanWindowHeld>();
    assert!(held.is_some_and(|h| h.0.contains("put first")), "{err:#}");
    assert_eq!(rt.starts(), 1);
    db.drop().await;
}

#[tokio::test]
async fn mixed_codex_plan_kimi_api_and_claude_windows() {
    let config = Config::with(
        "kimi_daily_budget_usd=0\n[kimi_price.'kimi-k3']\ninput=2.0\ncached_input=0.5\noutput=8.0",
    )
    .await;
    let db = TestDb::migrated().await;
    b42_testdb::seed_usage_reading(&db.pool, 99.0).await;
    let registry=Registry::from_table(AgentTable::parse("[agent.steps.test]\nagent='codex'\n[agent.login.codex]\nauth='plan'\nruns=1\nhours=5\n[agent.steps.build]\nagent='kimi'\nmodel='kimi-k3'").unwrap()).unwrap();
    let g = gate(&db, registry);
    assert!(g.waits(Step::Test).await.unwrap().is_none());
    let why = g.waits(Step::Build).await.unwrap().unwrap();
    assert!(why.contains("Kimi") && why.contains("daily"), "{why}");
    assert!(
        g.waits(Step::Resolve)
            .await
            .unwrap()
            .unwrap()
            .contains("99 %")
    );
    config.write("[kimi_price.'kimi-k3']\ninput=2.0\ncached_input=0.5\noutput=8.0");
    assert!(g.waits(Step::Build).await.unwrap().is_none());
    db.drop().await;
}
