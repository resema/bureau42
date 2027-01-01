//! Bug #401: the scenario "a waiting bug put first holds no Codex run" of
//! #190, as passes of the daemon's bug loop. Claude's window is full, the bug
//! put first waits to fix, and a second bug is filed: its reproduce run must
//! start on Codex, within 10 s.
mod common;

use anyhow::Result;
use async_trait::async_trait;
use b42_agents::{AgentTable, Registry};
use b42_bug::fakes::Fake;
use b42_bug::ports::{Issue, Step, StepRequest, StepResult, StepRunner};
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_wire::agent::AgentRunner;
use b42_wire::daemon::BugLoop;
use b42_wire::gate::RegistryGate;
use common::*;
use std::sync::Arc;
use std::time::Duration;

const MODEL: &str = "gpt-test.1";
const CODEX_STREAM: &str = include_str!("../../b42-agent-codex/tests/fixtures/exec-json.jsonl");
const SETTINGS: &str = "usage_limit_percent = 1\n\
                        [codex_price.\"gpt-test.1\"]\ninput = 2000.0\ncached_input = 500.0\n\
                        output = 8000.0\n";

/// As `RoutedRunner` does, on a fake container runtime.
struct Routed {
    claude: AgentRunner<FakeRuntime, FakeToken>,
    codex: AgentRunner<FakeRuntime, FakeToken>,
    gate: RegistryGate,
}

#[async_trait]
impl StepRunner for Routed {
    async fn run(&self, req: &StepRequest) -> Result<StepResult> {
        let (runner, model) = match req.step {
            Step::Reproduce => (&self.codex, Some(MODEL)),
            _ => (&self.claude, None),
        };
        runner.execute_gated(req, model, None, &self.gate).await
    }
}

async fn runs(db: &TestDb) -> Vec<(i32, String, String)> {
    sqlx::query_as(
        "select b.issue_number, s.step, s.agent from step_runs s \
         join bugs b on b.id = s.bug_id order by s.id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn bug401_a_waiting_bug_put_first_holds_no_codex_run() {
    let config = std::env::temp_dir().join(format!("b42-wire-bug401-{}.toml", std::process::id()));
    std::fs::write(&config, SETTINGS).unwrap();
    b42_store::settings::enable_file(config);
    let db = TestDb::migrated().await;
    db.repo("demo", "o/r").await;
    // Given Claude's window is full, and a bug put first whose next step is fix.
    b42_testdb::seed_usage_reading(&db.pool, 5.0).await;
    sqlx::query(
        "insert into bugs (repo_id, issue_number, title, state, branch) \
         select id, 1, 'bug 1', 'red', 'bug/1' from repos",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    b42_store::first::choose(&db.pool, 1, None).await.unwrap();

    let root = tmp("bug401");
    let (git_base, _bare, _clone) = remote_and_clone(&root);
    let containers = FakeRuntime::with_lines(CODEX_STREAM.lines().map(String::from).collect());
    let agent_runner = |agent: &str| AgentRunner {
        pool: db.pool.clone(),
        runtime: containers.clone(),
        tokens: FakeToken("fake".into()),
        agent: b42_agents::recorded_agent(Some(agent)).unwrap(),
        image: "img".into(),
        runs_dir: root.join("runs"),
        budget_tokens: 5_000_000,
        timeout: Duration::from_secs(5),
        git_base: git_base.clone(),
    };
    let table = format!("[agent.steps.reproduce]\nagent = \"codex\"\nmodel = \"{MODEL}\"\n");
    let registry = Registry::from_table(AgentTable::parse(&table).unwrap()).unwrap();
    let runner = Arc::new(Routed {
        claude: agent_runner("claude"),
        codex: agent_runner("codex"),
        gate: RegistryGate::new(db.pool.clone(), registry, 2.0),
    });
    let github = Arc::new(Fake::default());
    let bugs = BugLoop::new(
        db.pool.clone(),
        b42_bug::Lane::new(
            db.pool.clone(),
            b42_bug::Ports {
                forge: github.clone(),
                code: github.clone(),
                runner,
                queue: github.clone(),
                inbox: github.clone(),
            },
        ),
    );
    let pass = async || {
        tokio::time::timeout(Duration::from_secs(10), async {
            for task in bugs.pass().await.unwrap() {
                task.await.unwrap();
            }
        })
        .await
        .expect("the pass of the bug loop ends within 10 s");
    };
    pass().await;
    assert_eq!(runs(&db).await, [], "the fix of #1 waits for the window");

    // When a second bug is filed.
    github.with(|s| {
        s.issues.push(Issue {
            number: 2,
            title: "bug 2".into(),
            body: "it breaks".into(),
        })
    });
    pass().await;

    // Then its reproduce run starts on Codex.
    let started = runs(&db).await;
    assert_eq!(
        started.first(),
        Some(&(2, "reproduce".to_owned(), "codex".to_owned())),
        "{started:?}"
    );
    assert!(started.iter().all(|r| r.1 != "fix"), "{started:?}");
    let first = b42_store::first::read(&db.pool).await.unwrap();
    assert_eq!(first.map(|f| f.issue), Some(1), "the choice stays");
    db.drop().await;
}
