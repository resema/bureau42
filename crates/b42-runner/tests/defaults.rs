//! Story `registry` of feature #230: model and effort that nobody names come from the adapter's
//! `defaults`. The runner keeps none of its own.

mod common;

use anyhow::Result;
use b42_agent::{
    AgentCli, AgentEvent, AgentId, Capabilities, CredentialSpec, EventDecoder, Launch,
    PermissionPrompt, RunMode, SessionArg, StepRequest,
};
use b42_agent_claude::ClaudeAgent;
use b42_runner::cli::StepRunArgs;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::{RunRequest, RunnerError, Step, StepSpec, run_step};
use clap::Args as _;
use common::{TestDb, remote, test_db};
use std::path::{Path, PathBuf};

const MODEL: &str = "other-model-7";
const EFFORT: &str = "high";

/// An adapter whose defaults are not Claude's.
struct OtherAgent;

struct Silent;

impl EventDecoder for Silent {
    fn feed(&mut self, _line: &str) -> Vec<AgentEvent> {
        Vec::new()
    }
}

impl AgentCli for OtherAgent {
    fn id(&self) -> AgentId {
        AgentId("other")
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            interactive: false,
            permission_prompts: false,
            usage_readings: false,
            chooses_session_id: false,
            billed_per_token: false,
        }
    }

    fn defaults(&self) -> (&'static str, &'static str) {
        (MODEL, EFFORT)
    }

    fn api_hosts(&self) -> &'static [&'static str] {
        &[]
    }

    fn login_forms(&self, _login: &str) -> Vec<String> {
        Vec::new()
    }

    fn launch(&self, req: &StepRequest, _mode: RunMode) -> Result<Launch> {
        Ok(Launch {
            command: vec!["other".into(), req.model.clone(), req.effort.clone()],
            dirs: vec![],
            files: vec![],
        })
    }

    fn credential(&self) -> CredentialSpec {
        CredentialSpec {
            env: "OTHER_TOKEN",
            keychain_item: "bureau42-other-test-token",
            label: "Other",
        }
    }

    fn decoder(&self) -> Box<dyn EventDecoder> {
        Box::new(Silent)
    }

    fn transcript(&self, _home: &Path, _session: SessionArg<'_>) -> Option<PathBuf> {
        None
    }

    fn plan_reading_file(&self) -> Option<&'static str> {
        None
    }

    fn permission_prompt(&self, request: &str) -> PermissionPrompt {
        PermissionPrompt {
            tool: "other".into(),
            summary: request.into(),
            detail: request.into(),
        }
    }

    fn render_line(&self, line: &str) -> Vec<String> {
        vec![line.to_owned()]
    }
}

fn spec(db: &TestDb) -> StepSpec {
    let mut spec = StepSpec::new(Step::Reproduce, db.bug_id, "p");
    spec.mode = RunMode::Headless;
    spec.pack.insert("bug.md".into(), "# the bug".into());
    spec
}

fn request(url: &str, runs: &Path, spec: StepSpec) -> RunRequest {
    RunRequest {
        spec,
        repo_url: url.into(),
        base_branch: "main".into(),
        merge_branch: None,
        image: "img".into(),
        runs_dir: runs.into(),
    }
}

/// Run `spec` on `agent`: the model and effort of the run's row, its input hash and the
/// command the container got.
async fn run(
    db: &TestDb,
    url: &str,
    agent: &dyn AgentCli,
    spec: StepSpec,
) -> (String, String, Vec<String>) {
    let runs = tempfile::tempdir().unwrap();
    let runtime = FakeRuntime::with_lines(vec![]);
    let out = run_step(
        &db.pool,
        &runtime,
        &FakeToken("sk-test".into()),
        agent,
        &request(url, runs.path(), spec),
    )
    .await
    .unwrap();
    assert_eq!(out.status, "succeeded", "{}", out.agent_stderr);
    let (model, hash): (String, String) =
        sqlx::query_as("select model, input_hash from step_runs where id = $1")
            .bind(out.run_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let command = runtime.specs.lock().unwrap()[0].command.clone();
    (model, hash, command)
}

#[test]
fn a_new_step_spec_names_no_model_and_no_effort() {
    for spec in [
        StepSpec::new(Step::Fix, 1, "p"),
        StepSpec::for_feature(Step::Build, 1, "p"),
    ] {
        assert_eq!((spec.model.as_str(), spec.effort.as_str()), ("", ""));
    }
}

#[tokio::test]
async fn a_run_with_no_model_named_records_the_adapters_defaults() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let (model, _, command) = run(&db, &url, &OtherAgent, spec(&db)).await;
    assert_eq!(model, MODEL);
    assert_eq!(command, ["other", MODEL, EFFORT]);
}

#[tokio::test]
async fn only_what_is_not_named_comes_from_the_adapters_defaults() {
    let db = test_db().await;
    let (_r, url, _) = remote();

    let mut named_model = spec(&db);
    named_model.model = "named-model".into();
    let (model, _, command) = run(&db, &url, &OtherAgent, named_model).await;
    assert_eq!(model, "named-model");
    assert_eq!(command, ["other", "named-model", EFFORT]);

    let mut named_effort = spec(&db);
    named_effort.effort = "low".into();
    let (model, _, command) = run(&db, &url, &OtherAgent, named_effort).await;
    assert_eq!(model, MODEL);
    assert_eq!(command, ["other", MODEL, "low"]);
}

#[tokio::test]
async fn the_defaults_are_filled_in_before_the_input_hash() {
    let db = test_db().await;
    let (_r, url, sha) = remote();
    let (_, hash, _) = run(&db, &url, &OtherAgent, spec(&db)).await;

    let mut named = spec(&db);
    named.model = MODEL.into();
    named.effort = EFFORT.into();
    assert_eq!(hash, named.input_hash(&sha));

    // So naming the defaults is the same input again.
    let runs = tempfile::tempdir().unwrap();
    let err = run_step(
        &db.pool,
        &FakeRuntime::with_lines(vec![]),
        &FakeToken("sk-test".into()),
        &OtherAgent,
        &request(&url, runs.path(), named),
    )
    .await
    .unwrap_err();
    assert!(
        matches!(
            err.downcast_ref::<RunnerError>(),
            Some(RunnerError::SameInput { .. })
        ),
        "{err:#}"
    );
}

#[tokio::test]
async fn a_claude_step_still_gets_the_model_and_effort_of_today() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let spec = spec(&db);
    assert_eq!((spec.model.as_str(), spec.effort.as_str()), ("", ""));
    let (model, _, command) = run(&db, &url, &ClaudeAgent, spec).await;
    assert_eq!(model, "claude-sonnet-5-6");
    let command = command.join(" ");
    assert!(command.contains("--model claude-sonnet-5-6"), "{command}");
    assert!(command.contains("--effort medium"), "{command}");
}

/// `b42 step run` without `--model` and `--effort` is the same input as a run that names the
/// adapter's defaults. It is refused as such (exit code 3), before the Keychain and Docker.
#[tokio::test]
async fn b42_step_run_with_no_model_named_takes_the_adapters_defaults() {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let mut named = spec(&db);
    named.model = MODEL.into();
    named.effort = EFFORT.into();
    run(&db, &url, &OtherAgent, named).await;

    let dir = tempfile::tempdir().unwrap();
    let prompt_file = dir.path().join("prompt.md");
    std::fs::write(&prompt_file, "p").unwrap();
    let pack_dir = dir.path().join("pack");
    std::fs::create_dir(&pack_dir).unwrap();
    std::fs::write(pack_dir.join("bug.md"), "# the bug").unwrap();
    // SAFETY: nextest runs each test in a process of its own, and nothing else here reads
    // these while they are set.
    unsafe {
        std::env::set_var("B42_DATABASE_URL", &db.schema.url);
        std::env::set_var("B42_RUNS_DIR", dir.path().join("runs"));
    }
    let args = StepRunArgs {
        bug: db.bug_id,
        step: Step::Reproduce,
        repo_url: url,
        base: "main".into(),
        prompt_file,
        pack_dir,
        budget_tokens: 5_000_000,
        agent: None,
        model: None,
        effort: None,
        image: "img".into(),
        timeout_s: 60,
    };
    let code = b42_runner::cli::run(args, &OtherAgent).await.unwrap();
    assert_eq!(code, 3);
}

#[test]
fn the_help_of_b42_step_run_names_no_model() {
    let help = StepRunArgs::augment_args(clap::Command::new("run"))
        .render_long_help()
        .to_string()
        .to_lowercase();
    assert!(help.contains("--model"), "{help}");
    for name in ["claude", "sonnet", "opus", "haiku", "gpt"] {
        assert!(!help.contains(name), "{name} in:\n{help}");
    }
}
