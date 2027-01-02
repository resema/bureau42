//! Story `limits` of feature #230: the plan window or money budget, and the holds, are those of
//! the run's agent. The adapters here are fake ones.
//!
//! `codex` stands for a CLI that is neither billed nor read, `kimi` for a billed one (the
//! settings file takes the budget keys of these two names), `alpha` and `bravo` for CLIs with
//! usage readings of their own.

mod common;

use anyhow::{Context, Result};
use b42_agent::{
    AgentCli, AgentEvent, AgentId, Capabilities, CredentialSpec, EventDecoder, Launch,
    PermissionPrompt, PlanUsage, ResetClock, ResetTime, RunMode, SessionArg, StepRequest, Usage,
    UsageQuery, UsageWindow,
};
use b42_agent_claude::ClaudeAgent;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::runner::run_step_with_window;
use b42_runner::{RunRequest, RunnerError, Step, StepOutcome, StepSpec};
use common::{TestDb, remote, test_db_unread};
use std::path::{Path, PathBuf};
use std::sync::Once;

/// `codex` may spend nothing and `kimi` 5 dollars a month.
const SETTINGS: &str = "codex_monthly_budget_usd = 0\n\
                        kimi_monthly_budget_usd = 5\n\
                        [kimi_price.\"paid-model\"]\n\
                        input = 1.0\ncached_input = 1.0\noutput = 1.0\n";

fn settings() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let dir = std::env::temp_dir().join(format!("b42-usage-per-agent-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        std::fs::write(&file, SETTINGS).unwrap();
        b42_store::settings::enable_file(file);
    });
}

/// A fake adapter. Its lines are `usage <input> <output>`, `limit` (the usage limit is hit, no
/// reset time) and `limit <hour> <minute>` (it resets then, UTC).
struct Cli {
    id: &'static str,
    billed: bool,
    /// The shell script that answers the usage query; `None`: no usage readings.
    query: Option<String>,
}

impl Cli {
    /// Neither billed per token nor read for usage.
    fn unread() -> Cli {
        Cli {
            id: "codex",
            billed: false,
            query: None,
        }
    }

    /// Billed per token, no usage readings.
    fn billed() -> Cli {
        Cli {
            id: "kimi",
            billed: true,
            query: None,
        }
    }

    /// Usage readings: it reads `pct` percent, the window two hours from its reset.
    async fn reading(db: &TestDb, id: &'static str, pct: u32) -> Cli {
        let resets: String = sqlx::query_scalar(
            "select to_char((now() + interval '2 hours') at time zone 'UTC', 'MM DD HH24 MI')",
        )
        .fetch_one(&db.pool)
        .await
        .unwrap();
        Cli {
            id,
            billed: false,
            query: Some(format!("echo {pct} {resets}")),
        }
    }

    /// Usage readings that cannot be read.
    fn broken(id: &'static str) -> Cli {
        Cli {
            id,
            billed: false,
            query: Some("echo broken-read >&2; exit 3".into()),
        }
    }
}

fn parse_usage(text: &str) -> Result<PlanUsage> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let number =
        |i: usize| -> Result<u32> { Ok(words.get(i).context("a word is missing")?.parse()?) };
    Ok(PlanUsage {
        five_hour: UsageWindow {
            pct: f64::from(number(0)?),
            resets: ResetTime {
                month: number(1)?,
                day: number(2)?,
                hour: number(3)?,
                minute: number(4)?,
                zone: "UTC".into(),
            },
        },
        seven_day: None,
    })
}

struct Lines;

impl EventDecoder for Lines {
    fn feed(&mut self, line: &str) -> Vec<AgentEvent> {
        let mut words = line.split(' ');
        let word = words.next().unwrap_or_default();
        let numbers: Vec<u32> = words.map(|w| w.parse().unwrap()).collect();
        match (word, numbers.as_slice()) {
            ("usage", &[input, output]) => vec![AgentEvent::Usage(Usage {
                turns: 1,
                input: input.into(),
                output: output.into(),
                ..Usage::default()
            })],
            ("limit", &[hour, minute]) => vec![AgentEvent::UsageLimit(Some(ResetClock {
                hour,
                minute,
                zone: "UTC".into(),
                window_hours: None,
            }))],
            ("limit", _) => vec![AgentEvent::UsageLimit(None)],
            _ => vec![],
        }
    }
}

impl AgentCli for Cli {
    fn id(&self) -> AgentId {
        AgentId(self.id)
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            interactive: false,
            permission_prompts: false,
            usage_readings: self.query.is_some(),
            chooses_session_id: false,
            billed_per_token: self.billed,
        }
    }

    fn defaults(&self) -> (&'static str, &'static str) {
        ("paid-model", "medium")
    }

    fn api_hosts(&self) -> &'static [&'static str] {
        &[]
    }

    fn login_forms(&self, _login: &str) -> Vec<String> {
        Vec::new()
    }

    fn launch(&self, req: &StepRequest, _mode: RunMode) -> Result<Launch> {
        Ok(Launch {
            command: vec![self.id.into(), req.prompt.clone()],
            dirs: vec![],
            files: vec![],
        })
    }

    fn credential(&self) -> CredentialSpec {
        CredentialSpec {
            env: "FAKE_CLI_TOKEN",
            keychain_item: "bureau42-fake-cli-test-token",
            label: "Fake",
        }
    }

    fn decoder(&self) -> Box<dyn EventDecoder> {
        Box::new(Lines)
    }

    fn transcript(&self, _home: &Path, _session: SessionArg<'_>) -> Option<PathBuf> {
        None
    }

    fn plan_reading_file(&self) -> Option<&'static str> {
        None
    }

    fn usage_query(&self) -> Option<UsageQuery> {
        self.query.as_ref().map(|script| UsageQuery {
            command: vec!["sh".into(), "-c".into(), script.clone()],
            parse: parse_usage,
        })
    }

    fn permission_prompt(&self, request: &str) -> PermissionPrompt {
        PermissionPrompt {
            tool: "fake".into(),
            summary: request.into(),
            detail: request.into(),
        }
    }

    fn render_line(&self, line: &str) -> Vec<String> {
        vec![line.to_owned()]
    }
}

struct Lab {
    db: TestDb,
    url: String,
    _remote: tempfile::TempDir,
    runs: tempfile::TempDir,
}

impl Lab {
    /// A database whose only reading is Claude's, at `claude_pct` percent.
    async fn new(claude_pct: f64) -> Lab {
        settings();
        let db = test_db_unread().await;
        b42_testdb::seed_usage_reading(&db.pool, claude_pct).await;
        let (_remote, url, _) = remote();
        Lab {
            db,
            url,
            _remote,
            runs: tempfile::tempdir().unwrap(),
        }
    }

    /// One Fix run of `agent` whose CLI prints `lines`. Each needs a `prompt` of its own.
    async fn run(
        &self,
        agent: &dyn AgentCli,
        prompt: &str,
        lines: &[&str],
        mode: RunMode,
    ) -> Result<StepOutcome> {
        let mut spec = StepSpec::new(Step::Fix, self.db.bug_id, prompt);
        spec.mode = mode;
        let rt = FakeRuntime::with_lines(lines.iter().map(|l| (*l).to_owned()).collect());
        run_step_with_window(
            &self.db.pool,
            &rt,
            &FakeToken("sk-test".into()),
            agent,
            &RunRequest {
                spec,
                repo_url: self.url.clone(),
                base_branch: "main".into(),
                merge_branch: None,
                image: "b42-agent:test".into(),
                runs_dir: self.runs.path().into(),
            },
            1.0,
        )
        .await
    }

    /// A run that must start and succeed.
    async fn starts(&self, agent: &dyn AgentCli, prompt: &str) -> StepOutcome {
        let out = self
            .run(agent, prompt, &["usage 10 5"], RunMode::Headless)
            .await
            .unwrap_or_else(|e| panic!("{} must start: {e:#}", agent.id()));
        assert_eq!(out.status, "succeeded", "{:?}", out.exit_reason);
        out
    }

    /// The refusal of a run that must wait.
    async fn waits(&self, agent: &dyn AgentCli, prompt: &str) -> RunnerError {
        match self
            .run(agent, prompt, &["usage 10 5"], RunMode::Headless)
            .await
        {
            Ok(out) => panic!("{} must wait, but run {} started", agent.id(), out.run_id),
            Err(e) => e
                .downcast::<RunnerError>()
                .unwrap_or_else(|e| panic!("not a refusal: {e:#}")),
        }
    }

    /// A run that hits its CLI's usage limit with `line`.
    async fn hits_the_limit(&self, agent: &dyn AgentCli, prompt: &str, line: &str) -> i64 {
        let out = self
            .run(agent, prompt, &[line], RunMode::Headless)
            .await
            .unwrap_or_else(|e| panic!("{} must start: {e:#}", agent.id()));
        assert_eq!(out.exit_reason.as_deref(), Some("usage-limit"));
        out.run_id
    }

    async fn plan_usage(&self, run_id: i64) -> Option<f64> {
        sqlx::query_scalar("select plan_usage::float8 from step_runs where id = $1")
            .bind(run_id)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    async fn exec(&self, sql: &str, run_id: i64) {
        sqlx::query(sql)
            .bind(run_id)
            .execute(&self.db.pool)
            .await
            .unwrap();
    }

    /// An earlier run of `agent` that cost `usd`.
    async fn spent(&self, agent: &str, usd: f64) {
        sqlx::query(
            "insert into step_runs (bug_id, step, input_hash, status, agent, cost_usd) \
             values ($1, 'fix', 'spent-' || $2, 'succeeded', $2, $3)",
        )
        .bind(self.db.bug_id)
        .bind(agent)
        .bind(usd)
        .execute(&self.db.pool)
        .await
        .unwrap();
    }

    /// `count` runs of `agent` in flight.
    async fn in_flight(&self, agent: &str, count: i32) {
        sqlx::query(
            "insert into step_runs (bug_id, step, input_hash, status, agent) \
             select $1, 'fix', 'flight-' || $2 || '-' || n, 'running', $2 \
             from generate_series(1, $3) n",
        )
        .bind(self.db.bug_id)
        .bind(agent)
        .bind(count)
        .execute(&self.db.pool)
        .await
        .unwrap();
    }
}

/// `text` names the agent `id` and not Claude.
fn assert_names(text: &str, id: &str) {
    let lower = text.to_lowercase();
    assert!(lower.contains(id), "{id} is not named: {text}");
    assert!(!lower.contains("claude"), "Claude is named: {text}");
}

/// The hold of a reported limit, which is that of the agent `id`.
fn assert_limit_hold(refusal: &RunnerError, id: &str) {
    let RunnerError::UsageLimit(hold) = refusal else {
        panic!("not a usage limit hold: {refusal:?}");
    };
    let debug = format!("{hold:?}");
    let agent = debug
        .split_once("agent: ")
        .and_then(|(_, rest)| rest.split([',', '}']).next())
        .unwrap_or_else(|| panic!("the hold carries no agent: {debug}"));
    assert!(agent.contains(id), "the hold is not {id}'s: {debug}");
    assert_names(&refusal.to_string(), id);
}

#[tokio::test]
async fn a_full_claude_window_and_no_budget_hold_a_cli_without_readings_and_its_plan_usage_is_null()
{
    let lab = Lab::new(100.0).await;
    let cli = Cli::unread();
    // Its name has a budget of 0 dollars, and it has "spent" far more: it is not billed.
    lab.spent(cli.id, 1000.0).await;
    lab.waits(&ClaudeAgent, "claude").await;
    let out = lab.starts(&cli, "first").await;
    assert_eq!(lab.plan_usage(out.run_id).await, None);
    // Nor do its own runs, in flight or done, hold it.
    lab.in_flight(cli.id, 3).await;
    lab.starts(&cli, "second").await;
}

#[tokio::test]
async fn a_cli_with_fewer_capabilities_still_runs_with_no_plan_window_and_its_money_budget() {
    let lab = Lab::new(100.0).await;
    let cli = Cli::billed();
    let out = lab
        .run(&cli, "first", &["usage 10 5"], RunMode::Interactive)
        .await
        .unwrap();
    assert_eq!(out.status, "succeeded", "{:?}", out.exit_reason);
    let interactive: bool = sqlx::query_scalar("select interactive from step_runs where id = $1")
        .bind(out.run_id)
        .fetch_one(&lab.db.pool)
        .await
        .unwrap();
    assert!(!interactive, "it has no live chat");
    assert_eq!(lab.plan_usage(out.run_id).await, None);
    lab.spent(cli.id, 6.0).await;
    let refusal = lab.waits(&cli, "second").await;
    assert!(matches!(refusal, RunnerError::Budget(_)), "{refusal:?}");
    assert_names(&refusal.to_string(), "kimi");
}

#[tokio::test]
async fn a_reported_limit_holds_a_cli_without_a_window_until_the_named_reset_time() {
    let lab = Lab::new(10.0).await;
    let cli = Cli::unread();
    let (hour, minute): (i32, i32) = sqlx::query_as(
        "select extract(hour from t)::int, extract(minute from t)::int \
         from (select (now() + interval '2 hours') at time zone 'UTC' as t) x",
    )
    .fetch_one(&lab.db.pool)
    .await
    .unwrap();
    let hit = lab
        .hits_the_limit(&cli, "hit", &format!("limit {hour} {minute}"))
        .await;
    assert_eq!(lab.plan_usage(hit).await, None);
    assert_limit_hold(&lab.waits(&cli, "held").await, "codex");
    // Only its own agent's runs wait.
    lab.starts(&ClaudeAgent, "claude").await;
    lab.starts(&Cli::billed(), "billed").await;
    // The named time counts, not the 30 minutes.
    lab.exec(
        "update step_runs set ended_at = now() - interval '40 minutes' where id = $1",
        hit,
    )
    .await;
    assert_limit_hold(&lab.waits(&cli, "still held").await, "codex");
    lab.exec(
        "update step_runs set limit_reset_at = now() - interval '1 minute' where id = $1",
        hit,
    )
    .await;
    lab.starts(&cli, "after the reset").await;
}

#[tokio::test]
async fn a_reported_limit_without_a_reset_time_holds_a_billed_cli_for_30_minutes() {
    let lab = Lab::new(10.0).await;
    let cli = Cli::billed();
    let hit = lab.hits_the_limit(&cli, "hit", "limit").await;
    assert_limit_hold(&lab.waits(&cli, "held").await, "kimi");
    lab.starts(&ClaudeAgent, "claude").await;
    lab.starts(&Cli::unread(), "unread").await;
    // A reading of Claude's usage says nothing about this CLI's limit.
    b42_testdb::seed_usage_reading(&lab.db.pool, 10.0).await;
    lab.exec(
        "update step_runs set ended_at = now() - interval '29 minutes' where id = $1",
        hit,
    )
    .await;
    assert_limit_hold(&lab.waits(&cli, "still held").await, "kimi");
    lab.exec(
        "update step_runs set ended_at = now() - interval '31 minutes' where id = $1",
        hit,
    )
    .await;
    lab.starts(&cli, "after 30 minutes").await;
}

#[tokio::test]
async fn a_reported_claude_limit_holds_claude_runs_only() {
    let lab = Lab::new(10.0).await;
    let line = r#"{"type":"assistant","message":{"id":"s1","model":"<synthetic>","role":"assistant","content":[{"type":"text","text":"You've hit your 5-hour limit · resets 10pm (UTC)"}],"stop_reason":"stop_sequence","usage":{"input_tokens":0,"output_tokens":0}}}"#;
    lab.hits_the_limit(&ClaudeAgent, "hit", line).await;
    let refusal = lab.waits(&ClaudeAgent, "held").await;
    assert!(matches!(refusal, RunnerError::UsageLimit(_)), "{refusal:?}");
    lab.starts(&Cli::billed(), "billed").await;
    lab.starts(&Cli::unread(), "unread").await;
    let alpha = Cli::reading(&lab.db, "alpha", 10).await;
    lab.starts(&alpha, "read").await;
}

#[tokio::test]
async fn a_cli_with_readings_is_held_by_its_own_plan_window_only() {
    // Claude's window is full, alpha's is not.
    let lab = Lab::new(100.0).await;
    let alpha = Cli::reading(&lab.db, "alpha", 10).await;
    lab.starts(&alpha, "free").await;
    lab.waits(&ClaudeAgent, "claude").await;

    // Alpha's window is full, Claude's is not.
    let lab = Lab::new(10.0).await;
    let alpha = Cli::reading(&lab.db, "alpha", 90).await;
    let refusal = lab.waits(&alpha, "full").await;
    assert!(
        matches!(refusal, RunnerError::UsageGuard { .. }),
        "{refusal:?}"
    );
    assert_names(&refusal.to_string(), "alpha");
    assert!(refusal.to_string().contains("90 %"), "{refusal}");
    let claude = b42_store::usage::plan_window(&lab.db.pool, 1.0)
        .await
        .unwrap();
    assert_eq!(claude.claude_pct, Some(10.0), "Claude's window: {claude:?}");
    lab.starts(&ClaudeAgent, "claude").await;
}

#[tokio::test]
async fn a_failed_usage_read_holds_only_that_agent() {
    let lab = Lab::new(10.0).await;
    let alpha = Cli::broken("alpha");
    let refusal = lab.waits(&alpha, "unread").await;
    let text = refusal.to_string();
    assert!(text.contains("cannot be read"), "{text}");
    assert!(text.contains("broken-read"), "{text}");
    assert_names(&text, "alpha");
    let bravo = Cli::reading(&lab.db, "bravo", 10).await;
    lab.starts(&bravo, "bravo").await;
    lab.starts(&ClaudeAgent, "claude").await;
}

#[tokio::test]
async fn the_expected_usage_of_runs_counts_only_those_of_the_same_agent() {
    let lab = Lab::new(10.0).await;
    let alpha = Cli::reading(&lab.db, "alpha", 50).await;
    // Three Claude runs in flight would fill alpha's window if they counted in it.
    lab.in_flight("claude", 3).await;
    lab.starts(&alpha, "beside claude's").await;
    lab.in_flight("alpha", 2).await;
    let refusal = lab.waits(&alpha, "beside its own").await;
    let text = refusal.to_string();
    assert!(text.contains("50 %"), "{text}");
    assert!(text.contains("expected"), "{text}");
    assert_names(&text, "alpha");
}

#[tokio::test]
async fn a_usage_limit_of_a_cli_with_readings_is_not_ended_by_another_agents_reading() {
    let lab = Lab::new(10.0).await;
    let alpha = Cli::reading(&lab.db, "alpha", 10).await;
    lab.hits_the_limit(&alpha, "hit", "limit").await;
    b42_testdb::seed_usage_reading(&lab.db.pool, 10.0).await;
    assert_limit_hold(&lab.waits(&alpha, "held").await, "alpha");
    lab.starts(&ClaudeAgent, "claude").await;
}
