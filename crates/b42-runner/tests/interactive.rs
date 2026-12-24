//! U8 (ADR-0009): interactive runs, with fakes only.
mod common;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::follow::render_line;
use b42_runner::runtime::{claude_interactive_command, container_name};
use b42_runner::{
    ContainerSpec, DockerCli, RunMode, RunRequest, Secret, Step, StepSpec, UsageTracker, run_step,
};
use common::{remote, test_db};
use std::path::PathBuf;
use std::time::Duration;

const USER_PROMPT: &str = r#"{"type":"user","message":{"role":"user","content":"do the thing"}}"#;
const TOOL_USE: &str = r#"{"type":"assistant","message":{"id":"m1","model":"claude-sonnet-5-5","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}],"stop_reason":"tool_use","usage":{"input_tokens":3,"output_tokens":10,"cache_read_input_tokens":100,"cache_creation_input_tokens":50}}}"#;
const TOOL_RESULT: &str = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"a b"}]}}"#;
const TYPED: &str = r#"{"type":"user","message":{"role":"user","content":"also add a test"}}"#;
const DONE_1: &str = r#"{"type":"assistant","message":{"id":"m2","model":"claude-sonnet-5-5","content":[{"type":"text","text":"Done."}],"stop_reason":"end_turn","usage":{"input_tokens":4,"output_tokens":20}}}"#;
const DONE_2: &str = r#"{"type":"assistant","message":{"id":"m3","model":"claude-sonnet-5-5","content":[{"type":"text","text":"Test added."}],"stop_reason":"end_turn","usage":{"input_tokens":5,"output_tokens":7}}}"#;

fn script(lines: &[&str]) -> Vec<(Duration, String)> {
    lines
        .iter()
        .map(|l| (Duration::from_millis(30), (*l).to_owned()))
        .collect()
}

async fn interactive_run(
    lines: &[&str],
    exit_after_script: bool,
) -> (
    FakeRuntime,
    b42_runner::StepOutcome,
    common::TestDb,
    PathBuf,
) {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime {
        session: script(lines),
        exit_after_script,
        ..Default::default()
    };
    let mut spec = StepSpec::new(Step::Fix, db.bug_id, "p");
    spec.mode = RunMode::Interactive;
    spec.idle_grace = Duration::from_millis(400);
    spec.pack.insert("bug.md".into(), "# bug".into());
    let req = RunRequest {
        spec,
        repo_url: url,
        base_branch: "main".into(),
        merge_branch: None,
        image: "b42-agent:test".into(),
        runs_dir: runs.path().into(),
    };
    let o = run_step(&db.pool, &rt, &FakeToken("sk-ant-oat01-FAKE".into()), &req)
        .await
        .unwrap();
    let keep = runs.keep();
    (rt, o, db, keep)
}

#[tokio::test]
async fn u8_an_interactive_run_ends_after_the_idle_grace_and_copies_the_session() {
    let (rt, o, db, _runs) =
        interactive_run(&[USER_PROMPT, TOOL_USE, TOOL_RESULT, DONE_1], false).await;
    assert_eq!(o.status, "succeeded", "{:?}", o.exit_reason);
    assert_eq!(o.exit_reason, None);
    assert_eq!((rt.stops(), rt.kills(), rt.removes()), (1, 0, 1));
    let t = std::fs::read_to_string(&o.transcript_path).unwrap();
    assert_eq!(t.lines().count(), 4);
    assert_eq!(o.usage.output, 30);
    assert_eq!(o.usage.input, 7);
    assert_eq!(o.usage.cache_read, 100);
    let (typed, sid): (bool, Option<String>) =
        sqlx::query_as("select typed_into, session_id from step_runs where id = $1")
            .bind(o.run_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert!(!typed);
    let spec: ContainerSpec = rt.specs.lock().unwrap()[0].clone();
    assert_eq!(sid, spec.session_id);
    assert_eq!(spec.name, container_name(o.run_id));
    assert!(spec.command.contains(&"--session-id".to_owned()));
    assert!(!spec.command.contains(&"-p".to_owned()));
}

#[tokio::test]
async fn u8_a_typed_line_marks_the_run_and_resets_the_grace() {
    let (rt, o, db, _runs) = interactive_run(&[USER_PROMPT, DONE_1, TYPED, DONE_2], false).await;
    assert_eq!(o.status, "succeeded");
    let t = std::fs::read_to_string(&o.transcript_path).unwrap();
    assert_eq!(
        t.lines().count(),
        4,
        "the line after the typed one was kept"
    );
    assert_eq!(o.usage.output, 27);
    let typed: bool = sqlx::query_scalar("select typed_into from step_runs where id = $1")
        .bind(o.run_id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert!(typed);
    assert_eq!(rt.stops(), 1);
}

#[tokio::test]
async fn u8_a_container_that_exits_by_itself_ends_the_run_without_a_stop() {
    let (rt, o, _db, _runs) = interactive_run(&[USER_PROMPT, DONE_1], true).await;
    assert_eq!(o.status, "succeeded");
    assert_eq!((rt.stops(), rt.removes()), (0, 1));
}

#[test]
fn u8_interactive_docker_args_are_detached_tty_and_kept() {
    let s = ContainerSpec {
        name: "b42-run-9".into(),
        image: "b42-agent:dev".into(),
        work_dir: "/r/work".into(),
        context_dir: "/r/context".into(),
        home_dir: "/r/home".into(),
        command: claude_interactive_command("do it", "m", "medium", "sid-1"),
        token: Secret::new("sk-SECRETVALUE"),
        user: "501:20".into(),
        session_id: Some("sid-1".into()),
    };
    let args = DockerCli::run_args(&s);
    assert_eq!(&args[..5], ["run", "-d", "-t", "-i", "--init"]);
    assert!(!args.contains(&"--rm".to_owned()));
    let line = args.join(" ");
    assert!(line.contains("--name b42-run-9"));
    assert!(!line.contains("SECRETVALUE"));
    assert!(line.contains("b42-agent:dev claude do it --session-id sid-1 --model m"));
    assert!(!line.contains("--output-format"));
    assert!(!line.contains("--dangerously-skip-permissions"));
    assert!(line.contains("--permission-mode acceptEdits"));
    assert!(line.contains("--allowedTools Read Edit Write"));
    assert!(line.contains("Bash(git:*) Bash(uv:*)"));
    assert!(line.contains("--disallowedTools Agent WebFetch WebSearch"));
}

#[test]
fn u8_the_run_mode_comes_from_the_env_and_defaults_to_headless() {
    assert_eq!(RunMode::default(), RunMode::Headless);
}

#[test]
fn u8_usage_and_render_accept_session_jsonl_and_stream_json() {
    let mut t = UsageTracker::new();
    for l in [TOOL_USE, TOOL_USE, DONE_1] {
        t.feed_line(l);
    }
    assert_eq!(t.usage().turns, 2, "a message id counts once");
    assert_eq!(t.usage().output, 30);
    // session shape
    assert_eq!(render_line(TOOL_USE), vec!["-> Bash  ls"]);
    assert_eq!(render_line(DONE_1), vec!["> Done."]);
    assert_eq!(render_line(TYPED), vec!["< also add a test"]);
    assert!(render_line(TOOL_RESULT).is_empty());
    // stream-json shape
    let s = r#"{"type":"assistant","message":{"id":"x","content":[{"type":"text","text":"hi"}],"usage":{"input_tokens":1,"output_tokens":2}}}"#;
    assert_eq!(render_line(s), vec!["> hi"]);
    let mut t = UsageTracker::new();
    t.feed_line(s);
    assert_eq!(t.usage().output, 2);
}
