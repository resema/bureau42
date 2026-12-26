//! Bug #159: a step that hits Claude's usage limit must end soon, with its own reason, and
//! never as `timeout`. Fakes only.
//!
//! ASSUMPTION: the form of the transcript lines (model `<synthetic>`; only the 5 hour message
//! was seen) and the name of the reason, `usage-limit`.
mod common;
use b42_agent_claude::ClaudeAgent;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::{RunMode, RunRequest, Step, StepOutcome, StepSpec, run_step};
use common::{remote, test_db};
use std::time::Duration;

const TOOL_USE: &str = r#"{"type":"assistant","message":{"id":"m1","model":"claude-sonnet-5-5","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}],"stop_reason":"tool_use","usage":{"input_tokens":3,"output_tokens":10}}}"#;
const TOOL_RESULT: &str = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"a b"}]}}"#;
const HIT: &str = r#"{"type":"assistant","message":{"id":"s1","model":"<synthetic>","role":"assistant","content":[{"type":"text","text":"You've hit your 5-hour limit · resets 10pm (UTC)"}],"stop_reason":"stop_sequence","usage":{"input_tokens":0,"output_tokens":0}}}"#;
const CONTINUE: &str = r#"{"type":"assistant","message":{"id":"s2","model":"<synthetic>","role":"assistant","content":[{"type":"text","text":"Usage limit reached · set to continue automatically at 10pm"}],"stop_reason":"stop_sequence","usage":{"input_tokens":0,"output_tokens":0}}}"#;

const STEP_LIMIT: Duration = Duration::from_secs(5);

async fn run(rt: FakeRuntime, mode: RunMode) -> StepOutcome {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let mut spec = StepSpec::new(Step::Fix, db.bug_id, "p");
    spec.mode = mode;
    spec.wall_timeout = STEP_LIMIT;
    spec.idle_grace = Duration::from_millis(400);
    let req = RunRequest {
        spec,
        repo_url: url,
        base_branch: "main".into(),
        merge_branch: None,
        image: "b42-agent:test".into(),
        runs_dir: runs.path().into(),
    };
    run_step(&db.pool, &rt, &FakeToken("t".into()), &ClaudeAgent, &req)
        .await
        .unwrap()
}

fn assert_ended_by_the_limit(o: &StepOutcome) {
    assert_eq!(o.exit_reason.as_deref(), Some("usage-limit"));
    assert!(o.wall_s < STEP_LIMIT.as_secs_f64(), "{} s", o.wall_s);
}

#[tokio::test]
async fn bug159_a_headless_run_at_the_usage_limit_ends_soon_with_its_own_reason() {
    let mut rt = FakeRuntime::with_lines(vec![HIT.into(), CONTINUE.into()]);
    rt.hang = true; // Claude Code waits for the reset
    assert_ended_by_the_limit(&run(rt, RunMode::Headless).await);
}

#[tokio::test]
async fn bug159_an_interactive_run_that_hits_the_limit_midway_ends_soon_with_its_own_reason() {
    let rt = FakeRuntime {
        session: [TOOL_USE, TOOL_RESULT, HIT, CONTINUE]
            .iter()
            .map(|l| (Duration::from_millis(30), (*l).to_owned()))
            .collect(),
        ..Default::default()
    };
    assert_ended_by_the_limit(&run(rt, RunMode::Interactive).await);
}
