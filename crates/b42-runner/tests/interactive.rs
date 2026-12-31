//! U8 (ADR-0009): interactive runs, with fakes only.
mod common;
use b42_agent_claude::ClaudeAgent;
use b42_agent_claude::launch::claude_interactive_command;
use b42_agent_claude::render::render_line;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::runtime::container_name;
use b42_runner::{ContainerSpec, DockerCli, RunMode, RunRequest, Secret, Step, StepSpec, run_step};
use common::{UsageTracker, remote, test_db};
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
    let o = run_step(
        &db.pool,
        &rt,
        &FakeToken("sk-ant-oat01-FAKE".into()),
        &ClaudeAgent,
        &req,
    )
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
        token_env: "CLAUDE_CODE_OAUTH_TOKEN".into(),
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

/// Two runs of the same Fix step on one db; the second has an empty script (nothing typed).
async fn two_runs(
    first: &[&str],
) -> (
    Result<b42_runner::StepOutcome, anyhow::Error>,
    FakeRuntime,
    b42_runner::StepOutcome,
    common::TestDb,
) {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let mk = |rt: &FakeRuntime| {
        let _ = rt;
        let mut spec = StepSpec::new(Step::Fix, db.bug_id, "p");
        spec.mode = RunMode::Interactive;
        spec.idle_grace = Duration::from_millis(400);
        RunRequest {
            spec,
            repo_url: url.clone(),
            base_branch: "main".into(),
            merge_branch: None,
            image: "b42-agent:test".into(),
            runs_dir: runs.path().into(),
        }
    };
    let rt1 = FakeRuntime {
        session: script(first),
        ..Default::default()
    };
    let tok = FakeToken("sk-ant-oat01-FAKE".into());
    let o1 = run_step(&db.pool, &rt1, &tok, &ClaudeAgent, &mk(&rt1))
        .await
        .unwrap();
    let rt2 = FakeRuntime {
        session: script(&[USER_PROMPT, DONE_1]),
        ..Default::default()
    };
    let second = run_step(&db.pool, &rt2, &tok, &ClaudeAgent, &mk(&rt2)).await;
    let _ = runs.keep();
    (second, rt2, o1, db)
}

#[tokio::test]
async fn sys9_a_typed_into_run_adds_its_text_to_the_next_runs_input() {
    let (second, rt2, o1, db) = two_runs(&[USER_PROMPT, DONE_1, TYPED, DONE_2]).await;
    let o2 = second.expect("the rerun is not refused");
    assert_ne!(o1.run_id, o2.run_id);
    let hashes: Vec<String> = sqlx::query_scalar("select input_hash from step_runs order by id")
        .fetch_all(&db.pool)
        .await
        .unwrap();
    assert_eq!(hashes.len(), 2);
    assert_ne!(hashes[0], hashes[1], "different input hash");
    let cmd = rt2.specs.lock().unwrap()[0].command.join(" ");
    assert!(
        cmd.contains(&format!("What the owner typed into run {}:", o1.run_id))
            && cmd.contains("also add a test"),
        "{cmd}"
    );
}

#[tokio::test]
async fn sys9_the_typed_text_is_stored_on_the_run_and_survives_a_restart() {
    let (_second, _rt, o1, db) = two_runs(&[USER_PROMPT, DONE_1, TYPED, DONE_2]).await;
    // A fresh connection pool stands in for a restarted daemon: only the db is shared.
    let fresh = sqlx::postgres::PgPoolOptions::new()
        .connect(&db.schema.url)
        .await
        .unwrap();
    let t: Option<String> = sqlx::query_scalar("select typed_text from step_runs where id = $1")
        .bind(o1.run_id)
        .fetch_one(&fresh)
        .await
        .unwrap();
    assert_eq!(t.as_deref(), Some("also add a test"));
}

#[tokio::test]
async fn sys9_a_run_with_nothing_typed_is_still_refused_with_the_same_input() {
    let (second, _rt, o1, _db) = two_runs(&[USER_PROMPT, DONE_1]).await;
    let e = second.expect_err("same input is refused");
    assert!(
        matches!(
            e.downcast_ref::<b42_runner::RunnerError>(),
            Some(b42_runner::RunnerError::SameInput { existing, .. }) if *existing == o1.run_id
        ),
        "{e:#}"
    );
}

#[test]
fn perm_the_interactive_command_adds_context_cd_and_the_permission_hook() {
    let c = claude_interactive_command("do it", "m", "medium", "sid-1");
    let at = |f: &str| c.iter().position(|a| a == f).unwrap();
    assert_eq!(c[at("--add-dir") + 1], "/context");
    assert!(c.contains(&"Bash(cd:*)".to_owned()));
    assert!(c.contains(&"Bash(git:*)".to_owned()));
    let settings = &c[at("--settings") + 1];
    let v: serde_json::Value = serde_json::from_str(settings).unwrap();
    let h = &v["hooks"]["PermissionRequest"][0]["hooks"][0];
    assert_eq!(h["type"], "command");
    assert_eq!(h["command"], "sh /home/agent/.b42/permission-hook.sh");
    assert_eq!(h["timeout"], 86400);
    assert!(c.contains(&"--setting-sources".to_owned()));
}

#[test]
fn agent_user_the_container_of_a_run_has_home_agent_as_its_home() {
    let s = ContainerSpec {
        name: "b42-run-9".into(),
        image: "b42-agent:dev".into(),
        work_dir: "/r/work".into(),
        context_dir: "/r/context".into(),
        home_dir: "/r/home".into(),
        command: claude_interactive_command("do it", "m", "medium", "sid-1"),
        token: Secret::new("sk-SECRETVALUE"),
        token_env: "CLAUDE_CODE_OAUTH_TOKEN".into(),
        user: "501:20".into(),
        session_id: Some("sid-1".into()),
    };
    let args = DockerCli::run_args(&s);
    assert!(args.contains(&"HOME=/home/agent".to_owned()), "{args:?}");
    assert!(args.contains(&"/r/home:/home/agent".to_owned()), "{args:?}");
    let line = args.join(" ");
    for (at, _) in line.match_indices("/home/") {
        assert!(line[at..].starts_with("/home/agent"), "{line}");
    }
}

/// The instructions of an image's Dockerfile: comments dropped, continued lines joined.
fn dockerfile(image: &str) -> Vec<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../images")
        .join(image)
        .join("Dockerfile");
    let text = std::fs::read_to_string(&path).unwrap();
    let mut out = Vec::new();
    let mut current = String::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('#') {
            continue;
        }
        match line.strip_suffix('\\') {
            Some(head) => current.push_str(head),
            None => {
                current.push_str(line);
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
        }
    }
    out
}

/// The image creates `agent` (uid 1000, home `/home/agent`), runs as that user and installs
/// each CLI in one step with an exact pin.
fn assert_image_runs_as_agent(image: &str) {
    let steps = dockerfile(image);

    let created: Vec<Vec<&str>> = steps
        .iter()
        .filter_map(|s| s.strip_prefix("RUN "))
        .flat_map(|s| s.split("&&"))
        .map(|c| c.split_whitespace().collect::<Vec<_>>())
        .filter(|c| matches!(c.first(), Some(&"adduser" | &"useradd")))
        .collect();
    assert_eq!(created.len(), 1, "{image}: {created:?}");
    let user = &created[0];
    assert_eq!(user.last(), Some(&"agent"), "{image}: {user:?}");
    assert!(
        user.windows(2).any(|w| w == ["-u", "1000"]),
        "{image}: {user:?}"
    );
    if user[0] == "useradd" {
        assert!(user.contains(&"-m"), "{image}: no home made: {user:?}");
    } else {
        assert!(!user.contains(&"-H"), "{image}: no home made: {user:?}");
    }
    for w in user.windows(2) {
        if matches!(w[0], "-h" | "-d" | "--home" | "--home-dir") {
            assert_eq!(w[1], "/home/agent", "{image}: {user:?}");
        }
    }

    let runs_as = steps.iter().rev().find_map(|s| s.strip_prefix("USER "));
    assert_eq!(runs_as.map(str::trim), Some("agent"), "{image}");
    assert!(
        steps
            .iter()
            .filter_map(|s| s.strip_prefix("ENV "))
            .any(|s| s.split_whitespace().any(|v| v == "HOME=/home/agent")),
        "{image}: HOME is not /home/agent"
    );
    for s in &steps {
        for (at, _) in s.match_indices("/home/") {
            assert!(s[at..].starts_with("/home/agent"), "{image}: {s}");
        }
    }

    for (package, arg) in [
        ("@anthropic-ai/claude-code", "CLAUDE_CODE_VERSION"),
        ("@openai/codex", "CODEX_VERSION"),
    ] {
        let install = format!("npm install -g {package}@${{{arg}}}");
        let installs = steps.iter().filter(|s| s.contains(&install)).count();
        assert_eq!(installs, 1, "{image}: {install}");
        let pins: Vec<&str> = steps
            .iter()
            .filter_map(|s| s.strip_prefix("ARG ")?.strip_prefix(arg)?.strip_prefix('='))
            .collect();
        assert_eq!(pins.len(), 1, "{image}: {arg} {pins:?}");
        let parts: Vec<&str> = pins[0].split('.').collect();
        assert!(
            parts.len() == 3 && parts.iter().all(|p| p.parse::<u64>().is_ok()),
            "{image}: {arg} is not an exact version: {}",
            pins[0]
        );
    }
}

#[test]
fn agent_user_the_agent_image_creates_the_user_agent() {
    assert_image_runs_as_agent("agent");
}

#[test]
fn agent_user_the_rust_agent_image_creates_the_user_agent() {
    assert_image_runs_as_agent("agent-rust");
}
