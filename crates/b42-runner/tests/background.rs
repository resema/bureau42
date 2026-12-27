//! Bug #168: a step is not finished while a background command of its agent still runs.
//! The fake agent starts one, ends its turn and, for a command that ends, goes on and commits.
//! ASSUMPTION: the session lines have the shape Claude Code writes for a background command.
mod common;
use b42_agent_claude::ClaudeAgent;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::{RunMode, RunRequest, Step, StepOutcome, StepSpec, run_step};
use common::{git, remote, test_db};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

const USER_PROMPT: &str = r#"{"type":"user","message":{"role":"user","content":"do the thing"}}"#;
const BG_USE: &str = r#"{"type":"assistant","message":{"id":"m1","model":"claude-sonnet-5-6","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cargo nextest run","run_in_background":true}}],"stop_reason":"tool_use","usage":{"input_tokens":3,"output_tokens":10}}}"#;
const BG_STARTED: &str = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"Command running in background with ID: bg1. Output is being written to: /tmp/bg1.output"}]},"toolUseResult":{"stdout":"","stderr":"","interrupted":false,"backgroundTaskId":"bg1"}}"#;
const WAITING: &str = r#"{"type":"assistant","message":{"id":"m2","model":"claude-sonnet-5-6","content":[{"type":"text","text":"I'll update the handoff when the run finishes."}],"stop_reason":"end_turn","usage":{"input_tokens":4,"output_tokens":20}}}"#;
const BG_ENDED: &str = r#"{"type":"user","origin":{"kind":"task-notification"},"message":{"role":"user","content":"<task-notification>\n<task-id>bg1</task-id>\n<tool-use-id>t1</tool-use-id>\n<status>completed</status>\n<summary>Background command completed (exit code 0)</summary>\n</task-notification>"}}"#;
const DONE: &str = r#"{"type":"assistant","message":{"id":"m3","model":"claude-sonnet-5-6","content":[{"type":"text","text":"Committed."}],"stop_reason":"end_turn","usage":{"input_tokens":5,"output_tokens":7}}}"#;

/// Longer than the idle grace: how long the background command of the first test runs.
const COMMAND_RUNS: Duration = Duration::from_millis(1500);
const IDLE_GRACE: Duration = Duration::from_millis(400);

/// The lines up to the end of the turn that leaves the background command running.
fn turn_with_background_command() -> Vec<(Duration, String)> {
    [USER_PROMPT, BG_USE, BG_STARTED, WAITING]
        .iter()
        .map(|l| (Duration::from_millis(30), (*l).to_owned()))
        .collect()
}

async fn run(rt: &FakeRuntime, wall_timeout: Duration) -> StepOutcome {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let mut spec = StepSpec::new(Step::Build, db.bug_id, "p");
    spec.mode = RunMode::Interactive;
    spec.idle_grace = IDLE_GRACE;
    spec.wall_timeout = wall_timeout;
    let req = RunRequest {
        spec,
        repo_url: url,
        base_branch: "main".into(),
        merge_branch: None,
        image: "b42-agent:test".into(),
        runs_dir: runs.path().into(),
    };
    run_step(
        &db.pool,
        rt,
        &FakeToken("sk-ant-oat01-FAKE".into()),
        &ClaudeAgent,
        &req,
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn bug168_a_step_waits_for_the_background_command_and_gets_the_commit() {
    let mut session = turn_with_background_command();
    session.push((COMMAND_RUNS, BG_ENDED.to_owned()));
    session.push((Duration::from_millis(400), DONE.to_owned()));
    let mut rt = FakeRuntime {
        session,
        ..Default::default()
    };
    // The agent commits once the command has ended, if its container is still there.
    let (stops, kills) = (rt.stops.clone(), rt.kills.clone());
    rt.on_start = Some(Arc::new(move |c| {
        let (stops, kills) = (stops.clone(), kills.clone());
        let work = c.work_dir.clone();
        tokio::spawn(async move {
            tokio::time::sleep(COMMAND_RUNS + Duration::from_millis(200)).await;
            if stops.load(Ordering::SeqCst) + kills.load(Ordering::SeqCst) > 0 {
                return;
            }
            std::fs::write(work.join("a.txt"), "x").unwrap();
            git(&work, &["add", "-A"]);
            git(&work, &["commit", "-qm", "agent commit"]);
        });
    }));

    let o = run(&rt, Duration::from_secs(30)).await;

    let subjects: Vec<_> = o.commits.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, ["agent commit"], "the step ended too early");
    assert_eq!((o.status.as_str(), o.exit_reason), ("succeeded", None));
    assert_eq!(rt.starts(), 1);
}

#[tokio::test]
async fn bug168_a_background_command_that_never_ends_stops_at_the_step_limit() {
    let rt = FakeRuntime {
        session: turn_with_background_command(),
        ..Default::default()
    };

    let o = run(&rt, Duration::from_secs(3)).await;

    assert_eq!(
        (o.status.as_str(), o.exit_reason.as_deref()),
        ("failed", Some("timeout"))
    );
    assert_eq!(rt.kills(), 1);
}
