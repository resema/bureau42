//! ADR-0010: permission prompts of an interactive run become inbox items. Fakes only: the hook
//! script runs with plain `sh` in a temp dir, the runner with the fake runtime.
mod common;
use b42_agent_claude::ClaudeAgent;
use b42_agent_claude::permission::{self, HOOK_SCRIPT};
use b42_inbox::store;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::{RunMode, RunRequest, Step, StepSpec, run_step};
use common::{remote, test_db};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const REQUEST: &str = r#"{"session_id":"s","cwd":"/work","hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{"command":"cat /context/*.md; cd /work; ls","description":"read"}}"#;
const USER_PROMPT: &str = r#"{"type":"user","message":{"role":"user","content":"do the thing"}}"#;
const TOOL_USE: &str = r#"{"type":"assistant","message":{"id":"m1","model":"claude-sonnet-5-5","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}],"stop_reason":"tool_use","usage":{"input_tokens":3,"output_tokens":10}}}"#;
const DONE: &str = r#"{"type":"assistant","message":{"id":"m2","model":"claude-sonnet-5-5","content":[{"type":"text","text":"Done."}],"stop_reason":"end_turn","usage":{"input_tokens":4,"output_tokens":20}}}"#;

fn wait_for(what: &str, mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(10), "timeout: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn request_file(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .find(|p| p.to_string_lossy().ends_with(".request.json"))
}

struct Hook {
    child: std::process::Child,
    dir: PathBuf,
    script: PathBuf,
}

/// Start the hook script with `REQUEST` on stdin, waiting until it wrote its request file.
fn start_hook(root: &Path) -> (Hook, PathBuf) {
    let dir = root.join("permission");
    let script = root.join("hook.sh");
    std::fs::write(&script, HOOK_SCRIPT).unwrap();
    let mut child = Command::new("sh")
        .arg(&script)
        .env("B42_PERM_DIR", &dir)
        .env("B42_PERM_POLL", "0.05")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::Write;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(REQUEST.as_bytes())
        .unwrap();
    wait_for("request file", || request_file(&dir).is_some());
    let req = request_file(&dir).unwrap();
    (Hook { child, dir, script }, req)
}

fn answer_path(req: &Path) -> PathBuf {
    PathBuf::from(req.to_string_lossy().replace(".request.json", ".answer"))
}

fn finish(h: Hook) -> (String, PathBuf) {
    let out = h.child.wait_with_output().unwrap();
    assert!(out.status.success());
    let _ = &h.script;
    (String::from_utf8(out.stdout).unwrap(), h.dir)
}

#[test]
fn perm_hook_writes_the_request_and_prints_allow_for_an_allow_answer() {
    let root = tempfile::tempdir().unwrap();
    let (h, req) = start_hook(root.path());
    assert_eq!(std::fs::read_to_string(&req).unwrap(), REQUEST);
    std::fs::write(answer_path(&req), "allow\n").unwrap();
    let (out, dir) = finish(h);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        v,
        serde_json::json!({"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}})
    );
    assert!(request_file(&dir).is_none(), "the request file is removed");
    assert!(!answer_path(&req).exists());
}

#[test]
fn perm_hook_deny_carries_the_note_as_message_with_quotes_escaped() {
    let root = tempfile::tempdir().unwrap();
    let (h, req) = start_hook(root.path());
    std::fs::write(
        answer_path(&req),
        "deny\nnot \"now\" \\ please\nsecond line\n",
    )
    .unwrap();
    let (out, dir) = finish(h);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let d = &v["hookSpecificOutput"]["decision"];
    assert_eq!(d["behavior"], "deny");
    assert_eq!(d["message"], "not \"now\" \\ please second line ");
    assert_eq!(d["interrupt"], false);
    assert!(request_file(&dir).is_none());
}

#[test]
fn perm_hook_denies_without_a_note_and_never_allows_on_an_unknown_answer() {
    for answer in ["deny\n", "yes please\n", "\n"] {
        let root = tempfile::tempdir().unwrap();
        let (h, req) = start_hook(root.path());
        std::fs::write(answer_path(&req), answer).unwrap();
        let (out, _) = finish(h);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        let d = &v["hookSpecificOutput"]["decision"];
        assert_eq!(d["behavior"], "deny", "{answer:?}");
        assert_eq!(d["message"], "Denied by the owner");
    }
}

#[test]
fn perm_hook_removes_its_request_when_it_is_killed() {
    let root = tempfile::tempdir().unwrap();
    let (mut h, _req) = start_hook(root.path());
    let status = Command::new("kill")
        .arg(h.child.id().to_string())
        .status()
        .unwrap();
    assert!(status.success());
    h.child.wait().unwrap();
    assert!(request_file(&h.dir).is_none());
}

#[test]
fn perm_describe_names_the_tool_and_the_command_or_path_clipped() {
    let v: serde_json::Value = serde_json::from_str(REQUEST).unwrap();
    assert_eq!(
        permission::describe(&v),
        "Bash cat /context/*.md; cd /work; ls"
    );
    let long = serde_json::json!({"tool_name":"Bash","tool_input":{"command": "x".repeat(300)}});
    let d = permission::describe(&long);
    assert_eq!(d.chars().count(), 80);
    assert!(d.ends_with('…'));
    let edit = serde_json::json!({"tool_name":"Edit","tool_input":{"file_path":"/etc/hosts"}});
    assert_eq!(permission::describe(&edit), "Edit /etc/hosts");
}

/// What the fake "hook" in the container did.
#[derive(Default, Clone)]
struct HookLog(Arc<Mutex<Option<String>>>);

#[derive(Clone, Copy, PartialEq)]
enum Hook2 {
    /// Waits for the answer file like the real hook, then removes its request.
    WaitForAnswer,
    /// The owner answers in the pane: the request file is removed without an answer.
    PaneAnswer,
}

/// A fake runtime whose container runs a fake hook thread against the mounted home.
fn runtime(mode: Hook2, log: HookLog, script: Vec<(Duration, String)>) -> FakeRuntime {
    FakeRuntime {
        session: script,
        on_start: Some(Arc::new(move |spec| {
            let dir = spec.home_dir.join(b42_runner::permission::DIR_REL);
            assert!(spec.home_dir.join(permission::HOOK_REL).is_file());
            let log = log.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(50));
                let req = dir.join("1-77.request.json");
                std::fs::write(&req, REQUEST).unwrap();
                match mode {
                    Hook2::WaitForAnswer => {
                        let ans = dir.join("1-77.answer");
                        wait_for("answer file", || ans.exists());
                        *log.0.lock().unwrap() = Some(std::fs::read_to_string(&ans).unwrap());
                        std::fs::remove_file(&req).unwrap();
                    }
                    Hook2::PaneAnswer => {
                        std::thread::sleep(Duration::from_millis(900));
                        std::fs::remove_file(&req).unwrap();
                        *log.0.lock().unwrap() = Some("pane".into());
                    }
                }
            });
        })),
        ..Default::default()
    }
}

fn script() -> Vec<(Duration, String)> {
    vec![
        (Duration::from_millis(30), USER_PROMPT.to_owned()),
        (Duration::from_millis(30), TOOL_USE.to_owned()),
        (Duration::from_millis(2000), DONE.to_owned()),
    ]
}

async fn run_with_owner(
    mode: Hook2,
    owner: Option<(&'static str, Option<&'static str>)>,
) -> (HookLog, Option<store::Item>, store::Item, i64) {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let log = HookLog::default();
    let rt = runtime(mode, log.clone(), script());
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
    let pool = db.pool.clone();
    let owner_task = async {
        let (option, note) = owner?;
        for _ in 0..500 {
            let open = store::list(&pool, false).await.unwrap();
            if let Some(item) = open.into_iter().find(|i| i.kind == "permission") {
                store::answer(&pool, item.id, option, note).await.unwrap();
                return Some(item);
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("no permission item appeared");
    };
    let token = FakeToken("sk-ant-oat01-FAKE".into());
    let (outcome, seen) = tokio::join!(
        run_step(&db.pool, &rt, &token, &ClaudeAgent, &req),
        owner_task
    );
    let o = outcome.unwrap();
    assert_eq!(o.status, "succeeded", "{:?}", o.exit_reason);
    let all = store::list(&db.pool, true).await.unwrap();
    assert_eq!(all.len(), 1, "one request, one item");
    (log, seen, all.into_iter().next().unwrap(), o.run_id)
}

#[tokio::test]
async fn perm_a_request_becomes_an_inbox_item_and_allow_writes_the_answer_file() {
    let (log, seen, item, run) = run_with_owner(Hook2::WaitForAnswer, Some(("allow", None))).await;
    let seen = seen.unwrap();
    assert_eq!(seen.kind, "permission");
    assert_eq!(seen.subject, format!("run {run}"));
    assert_eq!(seen.options, ["allow", "deny"]);
    assert_eq!(
        seen.title,
        "Fix demo#1 asks: Bash cat /context/*.md; cd /work; ls"
    );
    assert!(
        seen.body.contains("cat /context/*.md; cd /work; ls"),
        "{}",
        seen.body
    );
    assert_eq!(item.answer.as_deref(), Some("allow"));
    assert_eq!(log.0.lock().unwrap().as_deref(), Some("allow\n"));
}

#[tokio::test]
async fn perm_deny_with_a_note_writes_the_note_as_the_message() {
    let (log, _seen, item, _run) = run_with_owner(
        Hook2::WaitForAnswer,
        Some(("deny", Some("use /work instead"))),
    )
    .await;
    assert_eq!(item.answer.as_deref(), Some("deny"));
    assert_eq!(
        log.0.lock().unwrap().as_deref(),
        Some("deny\nuse /work instead\n")
    );
}

#[tokio::test]
async fn perm_an_answer_given_in_the_pane_closes_the_item() {
    let (log, _seen, item, _run) = run_with_owner(Hook2::PaneAnswer, None).await;
    assert_eq!(log.0.lock().unwrap().as_deref(), Some("pane"));
    assert_eq!(item.answer.as_deref(), Some("answered in pane"));
    assert_eq!(item.note.as_deref(), Some("answered in the run pane"));
    assert_eq!(item.options, ["allow", "deny", "answered in pane"]);
}

#[tokio::test]
async fn perm_no_code_answers_allow_by_itself_an_unanswered_item_stays_open_until_the_run_ends() {
    // The fake hook waits for an answer that never comes; the run ends first.
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let rt = FakeRuntime {
        session: script(),
        on_start: Some(Arc::new(|spec| {
            let dir = spec.home_dir.join(b42_runner::permission::DIR_REL);
            std::fs::write(dir.join("1-5.request.json"), REQUEST).unwrap();
        })),
        ..Default::default()
    };
    let mut spec = StepSpec::new(Step::Fix, db.bug_id, "p");
    spec.mode = RunMode::Interactive;
    spec.idle_grace = Duration::from_millis(300);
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
        &rt,
        &FakeToken("sk-ant-oat01-FAKE".into()),
        &ClaudeAgent,
        &req,
    )
    .await
    .unwrap();
    let all = store::list(&db.pool, true).await.unwrap();
    assert_eq!(all.len(), 1);
    assert_ne!(all[0].answer.as_deref(), Some("allow"));
    assert_eq!(all[0].answer.as_deref(), Some("run ended"));
    let answers = runs
        .path()
        .join("1/home")
        .join(b42_runner::permission::DIR_REL);
    assert!(
        std::fs::read_dir(answers).unwrap().all(|e| !e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".answer")),
        "no answer file was written"
    );
}
