//! Bug #403: a Codex run that breaks off on the tokens-per-minute (TPM) limit is a failed step,
//! records no tokens, and the failure's text is Codex's stdin notice.
//!
//! [`STDOUT`], [`SESSION`] and [`NOTICE`] are recorded from `codex exec --json` 0.180.0 against
//! a local mock of the Responses API (2027-01-01): one response that used 70,500 tokens, then
//! `rate_limit_exceeded` on every request. Of the `Reconnecting` lines one is kept, of the
//! session file two of its `token_count` lines, without their `rate_limits`.

mod common;

use anyhow::Result;
use b42_bug::ports::{FailReason, PlanWindowHeld, RepoRef, Step, StepRequest, StepStatus};
use b42_runner::fake::{FakeRun, FakeRuntime, FakeToken};
use b42_runner::{ContainerExit, ContainerRuntime, ContainerSpec, RunningContainer};
use b42_wire::agent::AgentRunner;
use common::*;
use std::sync::Arc;
use std::time::Duration;

const MODEL: &str = "gpt-6.2-sol";

const STDOUT: &str = r#"{"type":"thread.started","thread_id":"01a2d1af-c57b-7143-86fa-0692ed0557a2"}
{"type":"turn.started"}
{"type":"item.completed","item":{"id":"item_0","type":"tool_call","tool":"no_such_tool"}}
{"type":"error","message":"Reconnecting... 1/5 (rate limit exceeded: Rate limit reached for gpt-6.2-sol on tokens per min (TPM): Limit 1000000, Used 950000, Requested 74629. Please try again in 1.478s.)"}
{"type":"error","message":"rate limit exceeded: Rate limit reached for gpt-6.2-sol on tokens per min (TPM): Limit 1000000, Used 950000, Requested 74629. Please try again in 1.478s."}
{"type":"turn.failed","error":{"message":"rate limit exceeded: Rate limit reached for gpt-6.2-sol on tokens per min (TPM): Limit 1000000, Used 950000, Requested 74629. Please try again in 1.478s."}}"#;

/// The session file's place below the run's home.
const SESSION_FILE: &str = ".codex/sessions/2027/01/01/rollout-2027-01-01T14-38-07-01a2d1af-c57b-7143-86fa-0692ed0557a2.jsonl";

/// The totals are cumulative, and Codex repeats the line on every reconnect.
const SESSION: &str = r#"{"timestamp":"2027-01-01T14:38:07.283Z","ordinal":14,"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":70000,"cached_input_tokens":60000,"cache_write_input_tokens":0,"output_tokens":500,"reasoning_output_tokens":100,"total_tokens":70500},"last_token_usage":{"input_tokens":70000,"cached_input_tokens":60000,"cache_write_input_tokens":0,"output_tokens":500,"reasoning_output_tokens":100,"total_tokens":70500},"last_usage_includes_reasoning":true,"model_context_window":475000}}}
{"timestamp":"2027-01-01T14:38:08.775Z","ordinal":16,"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":70000,"cached_input_tokens":60000,"cache_write_input_tokens":0,"output_tokens":500,"reasoning_output_tokens":100,"total_tokens":70500},"last_token_usage":{"input_tokens":70000,"cached_input_tokens":60000,"cache_write_input_tokens":0,"output_tokens":500,"reasoning_output_tokens":100,"total_tokens":70500},"last_usage_includes_reasoning":true,"model_context_window":475000}}}
"#;

/// What Codex writes to stderr on every run with a prompt argument and an open stdin.
const NOTICE: &str = "Reading additional input from stdin. Close stdin to start the turn.\n";

/// A Codex that prints `lines`, leaves [`SESSION`] in its home, writes [`NOTICE`] to stderr and
/// exits with 1.
struct FailingCodex(FakeRuntime);

impl FailingCodex {
    fn new(lines: &str) -> Self {
        let mut rt = FakeRuntime::with_lines(lines.lines().map(String::from).collect());
        rt.exit_code = 1;
        rt.on_start = Some(Arc::new(|spec| {
            let file = spec.home_dir.join(SESSION_FILE);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, SESSION).unwrap();
        }));
        FailingCodex(rt)
    }
}

struct FailingRun(FakeRun);

impl ContainerRuntime for FailingCodex {
    type Running = FailingRun;

    async fn start(&self, spec: &ContainerSpec) -> Result<FailingRun> {
        self.0.start(spec).await.map(FailingRun)
    }
}

impl RunningContainer for FailingRun {
    async fn next_line(&mut self) -> Result<Option<String>> {
        self.0.next_line().await
    }

    async fn kill(&mut self) -> Result<()> {
        self.0.kill().await
    }

    async fn wait(&mut self) -> Result<ContainerExit> {
        let mut exit = self.0.wait().await?;
        exit.stderr_tail = NOTICE.into();
        Ok(exit)
    }
}

struct World {
    db: TestDb,
    req: StepRequest,
    runner: AgentRunner<FailingCodex, FakeToken>,
}

/// A bug's reproduce step on an API-key Codex, priced at 2, 0.5 and 8 dollars per million.
async fn world(name: &str, stdout: &str) -> World {
    static PRICES: std::sync::Once = std::sync::Once::new();
    PRICES.call_once(|| {
        let file = std::env::temp_dir().join(format!("b42-bug403-{}.toml", std::process::id()));
        std::fs::write(
            &file,
            format!("[codex_price.\"{MODEL}\"]\ninput = 2\ncached_input = 0.5\noutput = 8\n"),
        )
        .unwrap();
        b42_store::settings::enable_file(file);
    });
    let db = TestDb::migrated().await;
    let repo_id = db.repo("demo", "o/r").await;
    let bug_id: i64 = sqlx::query_scalar(
        "insert into bugs (repo_id, issue_number, title, state) values ($1, 7, 't', 'recorded') returning id",
    )
    .bind(repo_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let root = tmp(name);
    let (base, _bare, _clone) = remote_and_clone(&root);
    let req = StepRequest {
        repo: RepoRef {
            id: repo_id,
            name: "demo".into(),
            github: "o/r".into(),
            default_branch: "main".into(),
        },
        step: Step::Reproduce,
        bug_id,
        story_id: None,
        prompt: "write a test".into(),
        context_pack: vec![("issue.md".into(), "Bug #7".into())],
        base_branch: "main".into(),
        merge_branch: None,
        handoff: Some("docs/bugs/7/handoffs/reproduce.md".into()),
    };
    let runner = AgentRunner {
        pool: db.pool.clone(),
        runtime: FailingCodex::new(stdout),
        tokens: FakeToken("sk-fake-codex".into()),
        agent: b42_agents::recorded_agent(Some("codex")).unwrap(),
        image: "img".into(),
        runs_dir: root.join("runs"),
        budget_tokens: 5_000_000,
        timeout: Duration::from_secs(60),
        git_base: base,
    };
    World { db, req, runner }
}

/// A TPM limit lasts seconds: the step waits and runs again, with the same input.
///
/// ASSUMPTION: the runner reports it as a wait, as it does a hit usage limit (#159).
#[tokio::test]
async fn a_tokens_per_minute_limit_is_a_wait_and_not_a_failed_step() {
    let w = world("bug403-wait", STDOUT).await;
    for attempt in 1..=2 {
        let before = w.runner.runtime.0.starts();
        match w.runner.execute_with(&w.req, Some(MODEL), None).await {
            Ok(res) => panic!("attempt {attempt}: expected a wait, got {:?}", res.status),
            Err(e) => assert!(
                e.downcast_ref::<PlanWindowHeld>().is_some(),
                "attempt {attempt}: {e:#}"
            ),
        }
        assert!(
            w.runner.runtime.0.starts() > before,
            "attempt {attempt} started no container"
        );
    }
    w.db.drop().await;
}

/// `turn.failed` has no `usage`: the session file holds what the run used.
#[tokio::test]
async fn a_failed_codex_run_records_the_tokens_it_used() {
    let w = world("bug403-spend", STDOUT).await;
    // Whether this is a failure or a wait is the other test's matter.
    let _ = w.runner.execute_with(&w.req, Some(MODEL), None).await;

    let (tokens_in, tokens_out, cache_read, usd, estimated): (
        Option<i64>,
        Option<i64>,
        Option<i64>,
        Option<f64>,
        bool,
    ) = sqlx::query_as(
        "select tokens_in, tokens_out, cache_read, cost_usd::float8, cost_estimated is true \
         from step_runs order by id limit 1",
    )
    .fetch_one(&w.db.pool)
    .await
    .unwrap();
    assert_eq!(
        (tokens_in, tokens_out, cache_read),
        (Some(10_000), Some(500), Some(60_000))
    );
    let usd = usd.expect("the run has no cost");
    assert!((usd - 0.054).abs() < 1e-9, "cost {usd}, want 0.054");
    assert!(!estimated, "the cost is still the estimate");
    w.db.drop().await;
}

/// Any `turn.failed`, here not a rate limit: its message is the failure's text.
#[tokio::test]
async fn the_text_of_a_failed_codex_step_is_the_turn_failed_message() {
    let stdout = r#"{"type":"turn.started"}
{"type":"turn.failed","error":{"message":"stream disconnected before completion"}}"#;
    let w = world("bug403-text", stdout).await;
    let res = w
        .runner
        .execute_with(&w.req, Some(MODEL), None)
        .await
        .unwrap();
    let StepStatus::Failed { reason, detail } = &res.status else {
        panic!("expected a failure, got {:?}", res.status);
    };
    assert_eq!(*reason, FailReason::AgentError, "{detail}");
    assert!(
        detail.contains("stream disconnected before completion"),
        "{detail}"
    );
    w.db.drop().await;
}
