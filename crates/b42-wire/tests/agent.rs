mod common;

use b42_agent_claude::ClaudeAgent;
use b42_bug::ports::*;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_wire::agent::{AgentRunner, parse_show};
use common::*;
use std::sync::Arc;
use std::time::Duration;

const USAGE: &str = include_str!("../../b42-runner/tests/fixtures/spike_usage.stream.jsonl");

struct World {
    db: TestDb,
    root: std::path::PathBuf,
    base: String,
    req: StepRequest,
}

async fn world(name: &str) -> World {
    let db = TestDb::migrated().await;
    let repo_id = db.repo("demo", "o/r").await;
    b42_testdb::seed_usage_reading(&db.pool, 10.0).await;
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
    World {
        db,
        root,
        base,
        req,
    }
}

fn runner(w: &World, rt: FakeRuntime) -> AgentRunner<FakeRuntime, FakeToken> {
    AgentRunner {
        pool: w.db.pool.clone(),
        runtime: rt,
        tokens: FakeToken("sk-test-secret".into()),
        agent: Arc::new(ClaudeAgent),
        image: "img".into(),
        runs_dir: w.root.join("runs"),
        budget_tokens: 5_000_000,
        timeout: Duration::from_secs(60),
        git_base: w.base.clone(),
    }
}

fn commit_in_work(spec: &b42_runner::ContainerSpec, steps: &[(&str, Option<&str>, &str)]) {
    for (file, content, msg) in steps {
        let p = spec.work_dir.join(file);
        match content {
            Some(c) => {
                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                std::fs::write(&p, c).unwrap();
            }
            None => std::fs::remove_file(&p).unwrap(),
        }
        git(&spec.work_dir, &["add", "-A"]);
        git(&spec.work_dir, &["commit", "-m", msg]);
    }
}

#[tokio::test]
async fn a_succeeded_step_returns_its_commits_oldest_first_with_files_and_added_lines() {
    let w = world("agent-ok").await;
    let rt = FakeRuntime {
        lines: vec![r#"{"type":"result","subtype":"success"}"#.into()],
        on_start: Some(Arc::new(|spec| {
            commit_in_work(
                spec,
                &[
                    (
                        "tests/test_x.py",
                        Some("def test_x():\n    assert False\n"),
                        "Reproduce #7: t",
                    ),
                    ("a.txt", None, "drop a"),
                ],
            );
        })),
        ..Default::default()
    };
    let res = runner(&w, rt).execute(&w.req).await.unwrap();
    assert_eq!(res.status, StepStatus::Succeeded);
    assert_eq!(res.commits.len(), 2);
    let c0 = &res.commits[0];
    assert_eq!(c0.message, "Reproduce #7: t");
    assert_eq!(c0.files, ["tests/test_x.py"]);
    assert_eq!(
        c0.added["tests/test_x.py"],
        ["def test_x():", "    assert False"]
    );
    assert_eq!(res.commits[1].files, ["a.txt"]);
    assert!(res.commits[1].added["a.txt"].is_empty());
    assert_eq!(
        git(&res.repo_dir, &["rev-parse", "HEAD"]),
        res.commits[1].sha
    );
    assert_eq!(
        git(&res.repo_dir, &["rev-parse", &format!("{}^", c0.sha)]),
        res.base_sha
    );
    w.db.drop().await;
}

#[tokio::test]
async fn the_step_runs_with_the_model_effort_budget_and_timeout_of_the_runner() {
    let w = world("agent-spec").await;
    let rt = FakeRuntime::with_lines(vec![r#"{"type":"result","subtype":"success"}"#.into()]);
    let r = runner(&w, rt.clone());
    r.execute(&w.req).await.unwrap();
    let spec = rt.specs.lock().unwrap()[0].clone();
    let cmd = spec.command.join(" ");
    assert!(cmd.contains("--model claude-sonnet-5-6"), "{cmd}");
    assert!(cmd.contains("--effort medium"), "{cmd}");
    assert_eq!(spec.image, "img");
    let (model,): (String,) = sqlx::query_as("select model from step_runs")
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
    assert_eq!(model, "claude-sonnet-5-6");
    w.db.drop().await;
}

#[tokio::test]
async fn budget_timeout_and_agent_error_map_to_the_ports_reasons() {
    let cases: [(&str, FakeRuntime, u64, u64); 3] = [
        (
            "budget",
            FakeRuntime::with_lines(USAGE.lines().map(String::from).collect()),
            10,
            60_000,
        ),
        (
            "timeout",
            FakeRuntime {
                hang: true,
                ..Default::default()
            },
            5_000_000,
            100,
        ),
        (
            "error",
            FakeRuntime {
                exit_code: 1,
                ..Default::default()
            },
            5_000_000,
            60_000,
        ),
    ];
    for (name, rt, budget, timeout_ms) in cases {
        let w = world(&format!("agent-{name}")).await;
        let mut r = runner(&w, rt);
        r.budget_tokens = budget;
        r.timeout = Duration::from_millis(timeout_ms);
        let res = r.execute(&w.req).await.unwrap();
        let StepStatus::Failed { reason, detail } = &res.status else {
            panic!("{name}: expected a failure, got {:?}", res.status);
        };
        let want = match name {
            "budget" => FailReason::Budget,
            "timeout" => FailReason::Timeout,
            _ => FailReason::AgentError,
        };
        assert_eq!(*reason, want, "{name}: {detail}");
        assert!(!detail.is_empty());
        w.db.drop().await;
    }
}

#[tokio::test]
async fn sys9_the_same_input_twice_is_a_same_input_failure_and_starts_nothing() {
    let w = world("agent-same").await;
    let rt = FakeRuntime::with_lines(vec![r#"{"type":"result","subtype":"success"}"#.into()]);
    let r = runner(&w, rt.clone());
    r.execute(&w.req).await.unwrap();
    let res = r.execute(&w.req).await.unwrap();
    let StepStatus::Failed { reason, detail } = res.status else {
        panic!("expected a refusal");
    };
    assert_eq!(reason, FailReason::SameInput);
    assert!(detail.contains("same input"), "{detail}");
    assert_eq!(rt.starts(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn f188_a_run_held_by_a_bug_put_first_is_a_wait_not_a_failed_run() {
    let w = world("agent-first").await;
    // Bug #8 is put first; the step asked for is bug #7's.
    sqlx::query(
        "insert into bugs (repo_id, issue_number, title, state) values ($1, 8, 't', 'recorded')",
    )
    .bind(w.req.repo.id)
    .execute(&w.db.pool)
    .await
    .unwrap();
    b42_store::first::choose(&w.db.pool, 8, None).await.unwrap();
    let rt = FakeRuntime::with_lines(vec![r#"{"type":"result","subtype":"success"}"#.into()]);
    let err = match runner(&w, rt.clone()).execute(&w.req).await {
        Ok(res) => panic!("expected a wait, got {:?}", res.status),
        Err(e) => e,
    };
    assert!(err.downcast_ref::<PlanWindowHeld>().is_some(), "{err:#}");
    assert_eq!(rt.starts(), 0);
    let (runs, items): (i64, i64) = sqlx::query_as(
        "select (select count(*) from step_runs), (select count(*) from inbox_items)",
    )
    .fetch_one(&w.db.pool)
    .await
    .unwrap();
    assert_eq!((runs, items), (0, 0));
    w.db.drop().await;
}

const DONE: &str = r#"{"type":"result","subtype":"success"}"#;

/// A feature of the world's repository.
async fn feature(w: &World) -> i64 {
    sqlx::query_scalar(
        "insert into features (repo_id, issue_number, title, body, state) \
         values ($1, 9, 't', 'b', 'cut-ok') returning id",
    )
    .bind(w.req.repo.id)
    .fetch_one(&w.db.pool)
    .await
    .unwrap()
}

/// `bug_slot` of the latest run.
async fn latest_slot(w: &World) -> bool {
    sqlx::query_scalar("select bug_slot from step_runs order by id desc limit 1")
        .fetch_one(&w.db.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn sys221_every_bug_lane_run_takes_a_slot_and_no_feature_run_does() {
    let mut w = world("agent-slot").await;
    let rt = FakeRuntime::with_lines(vec![DONE.into()]);
    let r = runner(&w, rt.clone());
    let bug_runs = [
        ("reproduce", Step::Reproduce, None),
        ("fix", Step::Fix, None),
        ("merge of the default branch", Step::Fix, Some("main")),
        ("approved test change", Step::Reproduce, None),
    ];
    for (name, step, merge) in bug_runs {
        w.req.step = step;
        w.req.prompt = name.into();
        w.req.merge_branch = merge.map(str::to_owned);
        let res = r.execute(&w.req).await.unwrap();
        assert_eq!(res.status, StepStatus::Succeeded, "{name}");
        assert!(latest_slot(&w).await, "{name} took no bug slot");
    }
    w.req.bug_id = feature(&w).await;
    w.req.merge_branch = None;
    for step in [Step::Shape, Step::Rebase, Step::Test, Step::Build] {
        w.req.step = step;
        w.req.prompt = format!("{step:?}");
        let res = r.execute(&w.req).await.unwrap();
        assert_eq!(res.status, StepStatus::Succeeded, "{step:?}");
        assert!(!latest_slot(&w).await, "{step:?} took a bug slot");
    }
    w.db.drop().await;
}

/// The step is a wait: no run, failure or Inbox item.
async fn assert_wait(w: &World, rt: &FakeRuntime, runs_before: i64) {
    let err = match runner(w, rt.clone()).execute(&w.req).await {
        Ok(res) => panic!("expected a wait, got {:?}", res.status),
        Err(e) => e,
    };
    assert!(err.downcast_ref::<PlanWindowHeld>().is_some(), "{err:#}");
    assert_eq!(rt.starts(), 0);
    let (runs, items): (i64, i64) = sqlx::query_as(
        "select (select count(*) from step_runs), (select count(*) from inbox_items)",
    )
    .fetch_one(&w.db.pool)
    .await
    .unwrap();
    assert_eq!((runs, items), (runs_before, 0));
}

#[tokio::test]
async fn sys221_no_free_bug_slot_is_a_wait_not_a_failed_run() {
    let mut w = world("agent-no-slot").await;
    sqlx::query("update repos set bug_cap = 1")
        .execute(&w.db.pool)
        .await
        .unwrap();
    sqlx::query(
        "with b as (insert into bugs (repo_id, issue_number, title, state) \
             values ($1, 8, 't', 'recorded') returning id) \
         insert into step_runs (bug_id, step, input_hash, status, bug_slot) \
         select id, 'fix', 'going', 'running', true from b",
    )
    .bind(w.req.repo.id)
    .execute(&w.db.pool)
    .await
    .unwrap();
    let rt = FakeRuntime::with_lines(vec![DONE.into()]);
    assert_wait(&w, &rt, 1).await;

    // A feature's step needs no slot.
    w.req.bug_id = feature(&w).await;
    w.req.step = Step::Shape;
    let res = runner(&w, rt).execute(&w.req).await.unwrap();
    assert_eq!(res.status, StepStatus::Succeeded);
    w.db.drop().await;
}

#[tokio::test]
async fn sys222_a_second_run_of_one_bug_is_a_wait_not_a_failed_run() {
    let w = world("agent-second").await;
    sqlx::query(
        "insert into step_runs (bug_id, step, input_hash, status) \
         values ($1, 'fix', 'going', 'running')",
    )
    .bind(w.req.bug_id)
    .execute(&w.db.pool)
    .await
    .unwrap();
    let rt = FakeRuntime::with_lines(vec![DONE.into()]);
    assert_wait(&w, &rt, 1).await;
    w.db.drop().await;
}

#[test]
fn parse_show_reads_files_from_headers_and_added_lines_from_hunks() {
    let text = "\
diff --git a/tests/t.py b/tests/t.py
new file mode 100644
index 0000000..e69de29
--- /dev/null
+++ b/tests/t.py
@@ -0,0 +1,3 @@
+def test():
++ looks like a header
+    assert False
diff --git a/old.txt b/old.txt
deleted file mode 100644
--- a/old.txt
+++ /dev/null
@@ -1 +0,0 @@
-gone
diff --git a/img.png b/img.png
Binary files differ
";
    let (files, added, removed) = parse_show(text);
    assert_eq!(files, ["tests/t.py", "old.txt", "img.png"]);
    assert_eq!(
        added["tests/t.py"],
        ["def test():", "+ looks like a header", "    assert False"]
    );
    assert!(added["old.txt"].is_empty() && added["img.png"].is_empty());
    assert_eq!(removed.len(), 1);
    assert_eq!(removed["old.txt"], ["gone"]);
}

#[test]
fn parse_show_reads_removed_lines_and_renamed_paths() {
    let text = "\
diff --git a/t.py b/t.py
--- a/t.py
+++ b/t.py
@@ -2 +2,2 @@
-    assert True
\\ No newline at end of file
+    assert True
+    pass
diff --git a/u.py b/u.py
--- a/u.py
+++ b/u.py
@@ -1 +1 @@
--- a comment
+x
diff --git a/a.py b/b.py
similarity index 100%
rename from a.py
rename to b.py
";
    let (files, _, removed) = parse_show(text);
    assert_eq!(files, ["t.py", "u.py", "b.py"]);
    assert_eq!(removed.keys().collect::<Vec<_>>(), ["a.py", "u.py"]);
    assert_eq!(removed["u.py"], ["-- a comment"]);
    assert!(removed["a.py"].is_empty());
}

#[tokio::test]
async fn a_rebase_step_gets_the_default_branch_head_and_returns_its_merge_commit() {
    let mut w = world("agent-rebase").await;
    // `feature/7` and `main` both change `a.txt` after the base commit.
    let clone = w.root.join("clone");
    let bare = w.root.join("remote/o/r.git").display().to_string();
    git(&clone, &["checkout", "-b", "feature/7"]);
    std::fs::write(clone.join("a.txt"), "a\nfeature\n").unwrap();
    std::fs::write(clone.join("f.txt"), "f\n").unwrap();
    git(&clone, &["add", "."]);
    git(&clone, &["commit", "-m", "feature"]);
    git(&clone, &["push", &bare, "feature/7"]);
    git(&clone, &["checkout", "main"]);
    std::fs::write(clone.join("a.txt"), "a\nmain\n").unwrap();
    git(&clone, &["add", "."]);
    git(&clone, &["commit", "-m", "main moves"]);
    git(&clone, &["push", &bare, "main"]);
    let main_head = git(&clone, &["rev-parse", "HEAD"]);

    // A feature's step: `bug_id` is the feature's id.
    let feature_id: i64 = sqlx::query_scalar(
        "insert into features (repo_id, issue_number, title, body, state) \
         values ($1, 7, 't', 'b', 'cut-ok') returning id",
    )
    .bind(w.req.repo.id)
    .fetch_one(&w.db.pool)
    .await
    .unwrap();
    w.req.bug_id = feature_id;
    w.req.step = Step::Rebase;
    w.req.base_branch = "feature/7".into();
    w.req.merge_branch = Some("main".into());
    let rt = FakeRuntime {
        lines: vec![r#"{"type":"result","subtype":"success"}"#.into()],
        on_start: Some(Arc::new(|spec| {
            let d = &spec.work_dir;
            // The agent merges the fetched head; both sides changed a.txt.
            let out = std::process::Command::new("git")
                .arg("-C")
                .arg(d)
                .args(["-c", "user.name=t", "-c", "user.email=t@localhost"])
                .args(["merge", "--no-commit", "origin/main"])
                .output()
                .unwrap();
            // A real conflict, not a merge that failed to start (CI has no
            // git identity of its own).
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(said.contains("CONFLICT"), "a conflict was expected: {said}");
            std::fs::write(d.join("a.txt"), "a\nmain\nfeature\n").unwrap();
            git(d, &["add", "-A"]);
            git(d, &["commit", "-m", "Merge main"]);
        })),
        ..Default::default()
    };
    let res = runner(&w, rt).execute(&w.req).await.unwrap();
    assert_eq!(res.status, StepStatus::Succeeded);
    assert_eq!(res.merge_head.as_deref(), Some(main_head.as_str()));
    // One commit along the first parent: the merge, not main's own commit.
    assert_eq!(res.commits.len(), 1);
    let c = &res.commits[0];
    assert_eq!(c.parents, [res.base_sha.clone(), main_head]);
    // Files and added lines are against the second parent (main).
    let mut files = c.files.clone();
    files.sort();
    assert_eq!(files, ["a.txt", "f.txt"]);
    assert_eq!(c.added["a.txt"], ["feature"]);
    w.db.drop().await;
}

#[tokio::test]
async fn image_comes_from_bureau42_toml_of_the_default_branch_only() {
    let mut w = world("agent-image").await;
    let clone = w.root.join("clone");
    let bare = w.root.join("remote/o/r.git").display().to_string();
    let push = |branch: &str, toml: &str| {
        std::fs::write(clone.join("bureau42.toml"), toml).unwrap();
        git(&clone, &["add", "bureau42.toml"]);
        git(&clone, &["commit", "-m", "config"]);
        git(&clone, &["push", &bare, &format!("HEAD:{branch}")]);
    };
    push("main", "image = \"b42-rust:dev\"");
    // A branch an agent wrote: its file must not count.
    push("bug/7", "image = \"b42-evil\"");
    w.req.base_branch = "bug/7".into();
    let rt = FakeRuntime::with_lines(vec![r#"{"type":"result","subtype":"success"}"#.into()]);
    runner(&w, rt.clone()).execute(&w.req).await.unwrap();
    assert_eq!(rt.specs.lock().unwrap()[0].image, "b42-rust:dev");
    w.db.drop().await;
}

#[tokio::test]
async fn sys69_the_notes_of_the_default_branch_end_the_prompt() {
    let w = world("agent-notes").await;
    let clone = w.root.join("clone");
    let bare = w.root.join("remote/o/r.git").display().to_string();
    std::fs::write(
        clone.join("bureau42.toml"),
        "notes = \"Python only through uv.\"",
    )
    .unwrap();
    git(&clone, &["add", "bureau42.toml"]);
    git(&clone, &["commit", "-m", "config"]);
    git(&clone, &["push", &bare, "HEAD:main"]);
    let rt = FakeRuntime::with_lines(vec![r#"{"type":"result","subtype":"success"}"#.into()]);
    runner(&w, rt.clone()).execute(&w.req).await.unwrap();
    let command = rt.specs.lock().unwrap()[0].command.join("\u{0}");
    assert!(
        command.contains("write a test\n\nRules of this repository"),
        "{command}"
    );
    assert!(command.contains("Python only through uv."), "{command}");
    w.db.drop().await;
}

/// #190, story runner-limit: the runner picks the limit and the run mode per CLI and records
/// cost. No Codex key and no call to OpenAI: the container runtime is a fake and the stream is
/// the Codex adapter's recorded fixture.
mod runner_limit {
    use super::*;
    use anyhow::Result;
    use b42_agent::{
        AgentCli, AgentId, Capabilities, CredentialSpec, EventDecoder, Launch, PermissionPrompt,
        RunMode, SessionRef, StepRequest as CliRequest, UsageQuery,
    };
    use b42_agent_claude::ClaudeAgent;
    use b42_runner::{RunRequest, RunnerError, StepOutcome, StepSpec, run_step};
    use b42_store::budget::{self, Judgment};
    use std::path::{Path, PathBuf};
    use tokio::sync::{Mutex, MutexGuard};

    const MODEL: &str = "gpt-test.1";
    const CODEX_STREAM: &str = include_str!("../../b42-agent-codex/tests/fixtures/exec-json.jsonl");
    /// What [`CODEX_STREAM`] costs at [`prices`] of 2000, 500 and 8000: 1315 uncached input,
    /// 24448 cached input and 172 output tokens.
    const STREAM_USD: f64 = 16.23;

    fn codex() -> Arc<dyn AgentCli> {
        b42_agents::recorded_agent(Some("codex")).unwrap()
    }

    fn prices(agent: &str, input: f64, cached: f64, output: f64) -> String {
        format!(
            "[{agent}_price.\"{MODEL}\"]\ninput = {input}\ncached_input = {cached}\n\
             output = {output}\n"
        )
    }

    static TURN: Mutex<()> = Mutex::const_new(());

    /// The settings file of this test program, and the turn to write it.
    struct Config {
        file: PathBuf,
        _turn: MutexGuard<'static, ()>,
    }

    impl Config {
        /// Wait for the turn, then write `keys` followed by the price of [`MODEL`].
        async fn priced(keys: &str) -> Config {
            let turn = TURN.lock().await;
            let file =
                std::env::temp_dir().join(format!("b42-runner-limit-{}.toml", std::process::id()));
            b42_store::settings::enable_file(file.clone());
            let config = Config { file, _turn: turn };
            config.write(&format!(
                "{keys}\n{}",
                prices("codex", 2000.0, 500.0, 8000.0)
            ));
            config
        }

        fn write(&self, text: &str) {
            std::fs::write(&self.file, text).unwrap();
        }
    }

    /// One CLI under another name, with another's capabilities. `asked`: it can say the plan
    /// usage; asking leaves this file behind and fails.
    struct Probe {
        inner: Arc<dyn AgentCli>,
        id: &'static str,
        capabilities: Capabilities,
        asked: Option<PathBuf>,
    }

    impl Probe {
        fn of(inner: Arc<dyn AgentCli>, id: &'static str) -> Probe {
            let capabilities = inner.capabilities();
            Probe {
                inner,
                id,
                capabilities,
                asked: None,
            }
        }
    }

    impl AgentCli for Probe {
        fn id(&self) -> AgentId {
            AgentId(self.id)
        }
        fn capabilities(&self) -> Capabilities {
            self.capabilities
        }
        fn launch(&self, req: &CliRequest, mode: RunMode) -> Result<Launch> {
            self.inner.launch(req, mode)
        }
        fn credential(&self) -> CredentialSpec {
            self.inner.credential()
        }
        fn decoder(&self) -> Box<dyn EventDecoder> {
            self.inner.decoder()
        }
        fn transcript(&self, home: &Path, session: Option<&SessionRef>) -> Option<PathBuf> {
            self.inner.transcript(home, session)
        }
        fn defaults(&self) -> (&'static str, &'static str) {
            self.inner.defaults()
        }
        fn api_hosts(&self) -> &'static [&'static str] {
            self.inner.api_hosts()
        }
        fn login_forms(&self, login: &str) -> Vec<String> {
            self.inner.login_forms(login)
        }
        fn plan_reading_file(&self) -> Option<&'static str> {
            None
        }
        fn usage_query(&self) -> Option<UsageQuery> {
            self.asked.as_ref().map(|marker| UsageQuery {
                command: vec![
                    "sh".into(),
                    "-c".into(),
                    format!("touch '{}'; exit 1", marker.display()),
                ],
                parse: |_| anyhow::bail!("nothing to read"),
            })
        }
        fn permission_prompt(&self, request: &str) -> PermissionPrompt {
            self.inner.permission_prompt(request)
        }
        fn render_line(&self, line: &str) -> Vec<String> {
            self.inner.render_line(line)
        }
    }

    fn stream() -> FakeRuntime {
        FakeRuntime::with_lines(CODEX_STREAM.lines().map(String::from).collect())
    }

    fn claude_stream() -> FakeRuntime {
        FakeRuntime::with_lines(USAGE.lines().map(String::from).collect())
    }

    fn spec(w: &World, step: b42_runner::Step, model: Option<&str>) -> StepSpec {
        let mut spec = StepSpec::new(step, w.req.bug_id, "do it");
        spec.mode = RunMode::Headless;
        if let Some(model) = model {
            spec.model = model.into();
        }
        spec
    }

    fn codex_spec(w: &World, step: b42_runner::Step) -> StepSpec {
        spec(w, step, Some(MODEL))
    }

    fn request(w: &World, spec: StepSpec) -> RunRequest {
        RunRequest {
            spec,
            repo_url: format!("{}/o/r.git", w.base),
            base_branch: "main".into(),
            merge_branch: None,
            image: "img".into(),
            runs_dir: w.root.join("runs"),
        }
    }

    async fn run(
        w: &World,
        rt: &FakeRuntime,
        agent: &dyn AgentCli,
        spec: StepSpec,
    ) -> Result<StepOutcome> {
        let token = FakeToken("sk-fake-codex".into());
        run_step(&w.db.pool, rt, &token, agent, &request(w, spec)).await
    }

    async fn set_window(w: &World, pct: Option<f64>) {
        sqlx::query("delete from plan_usage_readings")
            .execute(&w.db.pool)
            .await
            .unwrap();
        if let Some(pct) = pct {
            b42_testdb::seed_usage_reading(&w.db.pool, pct).await;
        }
    }

    /// A Codex run of `step` from long ago that cost `usd`: history, and no spend of today.
    async fn history(w: &World, step: &str, usd: f64) {
        sqlx::query(
            "insert into step_runs \
                 (bug_id, step, input_hash, status, agent, cost_usd, cost_estimated, \
                  started_at, ended_at) \
             values ($1, $2, 'history', 'succeeded', 'codex', $3, false, \
                     now() - interval '400 days', now() - interval '400 days')",
        )
        .bind(w.req.bug_id)
        .bind(step)
        .bind(usd)
        .execute(&w.db.pool)
        .await
        .unwrap();
    }

    async fn runs(w: &World) -> i64 {
        sqlx::query_scalar("select count(*) from step_runs")
            .fetch_one(&w.db.pool)
            .await
            .unwrap()
    }

    /// Status, cost and estimate mark of a run.
    async fn cost(w: &World, run_id: i64) -> (String, Option<f64>, bool) {
        sqlx::query_as(
            "select status, cost_usd, cost_estimated is true from step_runs where id = $1",
        )
        .bind(run_id)
        .fetch_one(&w.db.pool)
        .await
        .unwrap()
    }

    fn assert_usd(got: Option<f64>, want: f64) {
        let got = got.expect("the run has no cost");
        assert!((got - want).abs() < 1e-9, "cost {got}, want {want}");
    }

    /// Why the budget itself says a `reproduce` run with `model` waits.
    async fn budget_reason(w: &World, model: &str) -> String {
        let mut tx = w.db.pool.begin().await.unwrap();
        let judgment = budget::judge(&mut tx, "reproduce", Some(model))
            .await
            .unwrap();
        tx.rollback().await.unwrap();
        match judgment {
            Judgment::Wait(why) => why,
            start => panic!("the budget has room: {start:?}"),
        }
    }

    /// The refusal is a `RunnerError` of its own whose text is the budget's reason.
    fn assert_budget_refusal(err: &anyhow::Error, reason: &str) {
        let refusal = err.downcast_ref::<RunnerError>();
        assert!(refusal.is_some(), "not a RunnerError: {err:#}");
        assert!(
            !matches!(
                refusal,
                Some(
                    RunnerError::UsageGuard { .. }
                        | RunnerError::UsageLimit(_)
                        | RunnerError::Held { .. }
                        | RunnerError::BugFirst { .. }
                        | RunnerError::SameInput { .. }
                )
            ),
            "{err:#}"
        );
        assert_eq!(err.to_string(), reason);
    }

    fn assert_window_refusal(err: &anyhow::Error) {
        assert!(
            matches!(
                err.downcast_ref::<RunnerError>(),
                Some(RunnerError::UsageGuard { .. })
            ),
            "{err:#}"
        );
    }

    #[test]
    fn capabilities_say_codex_is_billed_per_token_and_claude_is_not() {
        let claude = format!("{:?}", ClaudeAgent.capabilities());
        let codex = format!("{:?}", codex().capabilities());
        assert!(claude.contains("billed_per_token: false"), "{claude}");
        assert!(codex.contains("billed_per_token: true"), "{codex}");
    }

    #[tokio::test]
    async fn with_claudes_window_full_a_codex_run_starts_and_a_claude_run_does_not() {
        let _config = Config::priced("").await;
        let w = world("limit-full").await;
        set_window(&w, Some(99.0)).await;

        let rt = claude_stream();
        let err = run(&w, &rt, &ClaudeAgent, spec(&w, b42_runner::Step::Fix, None))
            .await
            .unwrap_err();
        assert_window_refusal(&err);
        assert_eq!((rt.starts(), runs(&w).await), (0, 0));

        let rt = stream();
        let spec = codex_spec(&w, b42_runner::Step::Reproduce);
        let o = run(&w, &rt, codex().as_ref(), spec).await.unwrap();
        assert_eq!((o.status.as_str(), rt.starts()), ("succeeded", 1));
        w.db.drop().await;
    }

    #[tokio::test]
    async fn with_claudes_window_unread_a_codex_run_starts_and_reads_no_plan_usage() {
        let _config = Config::priced("").await;
        let w = world("limit-unread").await;
        set_window(&w, None).await;

        let mut billed = Probe::of(codex(), "codex");
        let asked_for_codex = w.root.join("asked-for-codex");
        billed.asked = Some(asked_for_codex.clone());
        let rt = stream();
        let o = run(
            &w,
            &rt,
            &billed,
            codex_spec(&w, b42_runner::Step::Reproduce),
        )
        .await
        .unwrap();
        assert_eq!((o.status.as_str(), rt.starts()), ("succeeded", 1));
        assert!(!asked_for_codex.exists(), "the plan usage was read");

        let mut claude = Probe::of(Arc::new(ClaudeAgent), "claude");
        claude.asked = Some(w.root.join("asked-for-claude"));
        let rt = claude_stream();
        let err = run(&w, &rt, &claude, spec(&w, b42_runner::Step::Fix, None))
            .await
            .unwrap_err();
        assert_window_refusal(&err);
        assert_eq!(rt.starts(), 0);
        w.db.drop().await;
    }

    #[tokio::test]
    async fn a_hit_usage_limit_holds_a_claude_run_and_no_codex_run() {
        let _config = Config::priced("").await;
        let w = world("limit-hit").await;
        sqlx::query(
            "insert into step_runs \
                 (bug_id, step, input_hash, status, agent, exit_reason, ended_at, \
                  limit_reset_at) \
             values ($1, 'shape', 'hit', 'failed', 'claude', 'usage-limit', now(), \
                     now() + interval '1 hour')",
        )
        .bind(w.req.bug_id)
        .execute(&w.db.pool)
        .await
        .unwrap();

        let rt = claude_stream();
        let err = run(&w, &rt, &ClaudeAgent, spec(&w, b42_runner::Step::Fix, None))
            .await
            .unwrap_err();
        assert!(
            matches!(
                err.downcast_ref::<RunnerError>(),
                Some(RunnerError::UsageLimit(_))
            ),
            "{err:#}"
        );

        let rt = stream();
        let spec = codex_spec(&w, b42_runner::Step::Reproduce);
        let o = run(&w, &rt, codex().as_ref(), spec).await.unwrap();
        assert_eq!((o.status.as_str(), rt.starts()), ("succeeded", 1));
        w.db.drop().await;
    }

    #[tokio::test]
    async fn the_runner_branches_on_billed_per_token_and_not_on_the_name() {
        let config = Config::priced("").await;
        let w = world("limit-name").await;
        set_window(&w, Some(99.0)).await;

        // Claude's capabilities under Codex's name: Claude's window holds it.
        let mut not_billed = Probe::of(codex(), "codex");
        not_billed.capabilities = ClaudeAgent.capabilities();
        let rt = stream();
        let spec = codex_spec(&w, b42_runner::Step::Fix);
        let err = run(&w, &rt, &not_billed, spec).await.unwrap_err();
        assert_window_refusal(&err);
        assert_eq!(rt.starts(), 0);

        // Codex's capabilities under another name: it asks the budget only. The budget
        // settings are its own keys of the file (`other-cli_price` here), read by its name
        // with no special-casing (F367): every billed agent judges under its own keys.
        config.write(&format!(
            "{}{}",
            prices("codex", 2000.0, 500.0, 8000.0),
            prices("other-cli", 2000.0, 500.0, 8000.0)
        ));
        let billed = Probe::of(codex(), "other-cli");
        let rt = stream();
        let spec = codex_spec(&w, b42_runner::Step::Reproduce);
        let o = run(&w, &rt, &billed, spec).await.unwrap();
        assert_eq!((o.status.as_str(), rt.starts()), ("succeeded", 1));
        w.db.drop().await;
    }

    #[tokio::test]
    async fn a_running_codex_run_is_estimated_and_holds_no_claude_run() {
        let _config = Config::priced("").await;
        let w = world("limit-beside").await;
        // Just under the limit of 85 %: one more Claude run in flight would hold the next.
        set_window(&w, Some(84.0)).await;
        history(&w, "reproduce", 3.0).await;

        let mut hanging = FakeRuntime {
            hang: true,
            ..Default::default()
        };
        hanging.lines = vec![];
        // The run in flight is another bug's: one bug runs one step at a time.
        let other: i64 = sqlx::query_scalar(
            "insert into bugs (repo_id, issue_number, title, state) \
             values ($1, 8, 't', 'recorded') returning id",
        )
        .bind(w.req.repo.id)
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
        let mut first = codex_spec(&w, b42_runner::Step::Reproduce).taking_bug_slot();
        first.bug_id = other;
        first.wall_timeout = Duration::from_secs(5);
        let codex = codex();
        let running = run(&w, &hanging, codex.as_ref(), first);
        let beside = async {
            for _ in 0..1000 {
                if hanging.starts() == 1 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            assert_eq!(hanging.starts(), 1, "the Codex container never started");
            let seen: (String, Option<f64>, bool) = sqlx::query_as(
                "select status, cost_usd, cost_estimated from step_runs \
                 where agent = 'codex' and input_hash <> 'history'",
            )
            .fetch_one(&w.db.pool)
            .await
            .unwrap();
            let rt = claude_stream();
            let fix = spec(&w, b42_runner::Step::Fix, None).taking_bug_slot();
            let claude = run(&w, &rt, &ClaudeAgent, fix).await;
            (seen, claude.map(|o| o.status), rt.starts())
        };
        let (_, (seen, claude, claude_starts)) = tokio::join!(running, beside);
        assert_eq!(seen.0, "running");
        assert_usd(seen.1, 3.0);
        assert!(seen.2, "the expected spend is not marked estimated");
        assert_eq!((claude.unwrap().as_str(), claude_starts), ("succeeded", 1));
        let slots: i64 = sqlx::query_scalar("select count(*) from step_runs where bug_slot")
            .fetch_one(&w.db.pool)
            .await
            .unwrap();
        assert_eq!(slots, 2, "both bug runs take a slot");
        w.db.drop().await;
    }

    /// A Codex run is refused with the budget's reason and leaves no record; a Claude run
    /// under the same settings starts.
    async fn assert_codex_waits_and_claude_starts(w: &World, model: &str, named: &str) {
        let reason = budget_reason(w, model).await;
        assert!(reason.contains(named), "{reason}");

        let rt = stream();
        let waiting = spec(w, b42_runner::Step::Reproduce, Some(model));
        let err = run(w, &rt, codex().as_ref(), waiting).await.unwrap_err();
        assert_budget_refusal(&err, &reason);
        assert_eq!((rt.starts(), runs(w).await), (0, 0));

        let rt = claude_stream();
        let o = run(w, &rt, &ClaudeAgent, spec(w, b42_runner::Step::Shape, None))
            .await
            .unwrap();
        assert_eq!((o.status.as_str(), rt.starts()), ("succeeded", 1));
    }

    #[tokio::test]
    async fn a_daily_budget_of_0_refuses_a_codex_run_and_holds_no_claude_run() {
        let _config = Config::priced("codex_daily_budget_usd = 0").await;
        let w = world("limit-day").await;
        assert_codex_waits_and_claude_starts(&w, MODEL, "daily Codex budget").await;
        w.db.drop().await;
    }

    #[tokio::test]
    async fn a_monthly_budget_of_0_refuses_a_codex_run_though_the_day_has_room() {
        let _config =
            Config::priced("codex_monthly_budget_usd = 0\ncodex_daily_budget_usd = 5").await;
        let w = world("limit-month").await;
        assert_codex_waits_and_claude_starts(&w, MODEL, "monthly Codex budget").await;
        w.db.drop().await;
    }

    #[tokio::test]
    async fn a_missing_price_refuses_a_codex_run_and_holds_no_claude_run() {
        let _config = Config::priced("").await;
        let w = world("limit-price").await;
        assert_codex_waits_and_claude_starts(&w, "gpt-unpriced", "gpt-unpriced").await;
        w.db.drop().await;
    }

    #[tokio::test]
    async fn a_codex_budget_is_judged_early_before_anything_is_cloned() {
        let _config = Config::priced("codex_daily_budget_usd = 0").await;
        let w = world("limit-early").await;
        let reason = budget_reason(&w, MODEL).await;
        let rt = stream();
        let mut req = request(&w, codex_spec(&w, b42_runner::Step::Reproduce));
        // A clone of this would fail with another error.
        req.repo_url = format!("{}/o/missing.git", w.base);
        let token = FakeToken("sk-fake-codex".into());
        let err = run_step(&w.db.pool, &rt, &token, codex().as_ref(), &req)
            .await
            .unwrap_err();
        assert_budget_refusal(&err, &reason);
        assert_eq!((rt.starts(), runs(&w).await), (0, 0));
        w.db.drop().await;
    }

    #[tokio::test]
    async fn a_codex_budget_is_judged_again_when_the_run_is_recorded() {
        // Room for one run of the expected $1, not for two.
        let _config = Config::priced("codex_daily_budget_usd = 1.5").await;
        let w = world("limit-twice").await;
        let rt = FakeRuntime {
            hang: true,
            ..Default::default()
        };
        let mut first = codex_spec(&w, b42_runner::Step::Reproduce);
        first.wall_timeout = Duration::from_secs(5);
        let mut second = codex_spec(&w, b42_runner::Step::Fix);
        second.wall_timeout = Duration::from_secs(5);
        let codex = codex();
        // Both pass the early judgment before either is recorded.
        let (a, b) = tokio::join!(
            run(&w, &rt, codex.as_ref(), first),
            run(&w, &rt, codex.as_ref(), second)
        );
        let refused: Vec<String> = [a, b]
            .into_iter()
            .filter_map(|r| r.err())
            .map(|e| {
                assert!(e.downcast_ref::<RunnerError>().is_some(), "{e:#}");
                e.to_string()
            })
            .collect();
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert!(refused[0].contains("daily Codex budget"), "{refused:?}");
        assert_eq!((rt.starts(), runs(&w).await), (1, 1));
        w.db.drop().await;
    }

    #[tokio::test]
    async fn a_finished_codex_run_costs_its_tokens_at_the_price_read_at_the_start() {
        let config = Config::priced("").await;
        let w = world("limit-cost").await;
        let file = config.file.clone();
        let mut rt = stream();
        // The price changes while the run goes on.
        rt.on_start = Some(Arc::new(move |_| {
            std::fs::write(&file, prices("codex", 1.0, 1.0, 1.0)).unwrap();
        }));
        let spec = codex_spec(&w, b42_runner::Step::Reproduce);
        let o = run(&w, &rt, codex().as_ref(), spec).await.unwrap();
        let (status, usd, estimated) = cost(&w, o.run_id).await;
        assert_eq!(status, "succeeded");
        assert_usd(usd, STREAM_USD);
        assert!(!estimated);
        w.db.drop().await;
    }

    #[tokio::test]
    async fn a_killed_codex_run_keeps_its_estimate() {
        let _config = Config::priced("").await;
        let w = world("limit-killed").await;
        history(&w, "reproduce", 3.0).await;
        let rt = FakeRuntime {
            hang: true,
            ..Default::default()
        };
        let mut spec = codex_spec(&w, b42_runner::Step::Reproduce);
        spec.wall_timeout = Duration::from_millis(200);
        let o = run(&w, &rt, codex().as_ref(), spec).await.unwrap();
        assert_eq!(o.exit_reason.as_deref(), Some("timeout"));
        let (status, usd, estimated) = cost(&w, o.run_id).await;
        assert_eq!(status, "failed");
        assert_usd(usd, 3.0);
        assert!(estimated);
        w.db.drop().await;
    }

    #[tokio::test]
    async fn a_killed_codex_run_that_reported_tokens_costs_them() {
        let _config = Config::priced("").await;
        let w = world("limit-reported").await;
        history(&w, "reproduce", 3.0).await;
        let mut rt = stream();
        rt.hang = true;
        let mut spec = codex_spec(&w, b42_runner::Step::Reproduce);
        spec.wall_timeout = Duration::from_millis(500);
        let o = run(&w, &rt, codex().as_ref(), spec).await.unwrap();
        assert_eq!(o.exit_reason.as_deref(), Some("timeout"));
        let (_, usd, estimated) = cost(&w, o.run_id).await;
        assert_usd(usd, STREAM_USD);
        assert!(!estimated);
        w.db.drop().await;
    }

    #[tokio::test]
    async fn a_deploy_hold_holds_a_codex_run_that_claudes_full_window_does_not() {
        let _config = Config::priced("").await;
        let w = world("limit-deploy").await;
        set_window(&w, Some(99.0)).await;
        let rt = stream();
        let before = codex_spec(&w, b42_runner::Step::Reproduce);
        run(&w, &rt, codex().as_ref(), before).await.unwrap();

        b42_store::hold::set(&w.db.pool, "abc").await.unwrap();
        let after = codex_spec(&w, b42_runner::Step::Fix);
        let err = run(&w, &rt, codex().as_ref(), after).await.unwrap_err();
        assert!(
            matches!(
                err.downcast_ref::<RunnerError>(),
                Some(RunnerError::Held { sha }) if sha == "abc"
            ),
            "{err:#}"
        );
        assert_eq!((rt.starts(), runs(&w).await), (1, 1));
        w.db.drop().await;
    }

    #[tokio::test]
    async fn the_same_input_rule_holds_a_codex_run_that_claudes_full_window_does_not() {
        let _config = Config::priced("").await;
        let w = world("limit-same").await;
        set_window(&w, Some(99.0)).await;
        let rt = stream();
        let spec = codex_spec(&w, b42_runner::Step::Reproduce);
        let first = run(&w, &rt, codex().as_ref(), spec.clone()).await.unwrap();
        let err = run(&w, &rt, codex().as_ref(), spec).await.unwrap_err();
        assert!(
            matches!(
                err.downcast_ref::<RunnerError>(),
                Some(RunnerError::SameInput { existing, .. }) if *existing == first.run_id
            ),
            "{err:#}"
        );
        assert_eq!((rt.starts(), runs(&w).await), (1, 1));
        w.db.drop().await;
    }

    #[tokio::test]
    async fn a_run_is_interactive_only_if_its_spec_asks_and_the_cli_can() {
        let _config = Config::priced("").await;
        let w = world("limit-mode").await;
        let session = async |run_id: i64| -> Option<String> {
            sqlx::query_scalar("select session_id from step_runs where id = $1")
                .bind(run_id)
                .fetch_one(&w.db.pool)
                .await
                .unwrap()
        };

        // Codex cannot: headless, with no session id.
        let rt = stream();
        let mut asks = codex_spec(&w, b42_runner::Step::Reproduce);
        asks.mode = RunMode::Interactive;
        let o = run(&w, &rt, codex().as_ref(), asks).await.unwrap();
        assert_eq!(o.status, "succeeded");
        assert_eq!(rt.specs.lock().unwrap()[0].session_id, None);
        assert_eq!(
            session(o.run_id).await.as_deref(),
            Some("0199a213-81c0-7800-8aa1-bbab2a035a53")
        );

        // Claude can, and the spec does not ask.
        let rt = claude_stream();
        let headless = spec(&w, b42_runner::Step::Fix, None);
        let o = run(&w, &rt, &ClaudeAgent, headless).await.unwrap();
        let started = rt.specs.lock().unwrap()[0].clone();
        assert_eq!(started.session_id, None);
        assert!(started.command.iter().any(|a| a == "-p"));
        assert_eq!(session(o.run_id).await, None);

        // Claude can, and the spec asks.
        let rt = FakeRuntime {
            exit_after_script: true,
            ..Default::default()
        };
        let mut asks = spec(&w, b42_runner::Step::Shape, None);
        asks.mode = RunMode::Interactive;
        let o = run(&w, &rt, &ClaudeAgent, asks).await.unwrap();
        let id = rt.specs.lock().unwrap()[0].session_id.clone();
        assert!(id.is_some());
        assert_eq!(session(o.run_id).await, id);
        w.db.drop().await;
    }

    #[tokio::test]
    async fn a_budget_refusal_is_a_wait_in_the_wiring_and_nothing_is_recorded() {
        let _config = Config::priced("codex_daily_budget_usd = 0").await;
        let w = world("limit-wire").await;
        let reason = budget_reason(&w, MODEL).await;
        let rt = stream();
        let mut r = runner(&w, rt.clone());
        r.agent = codex();
        let err = match r.execute_with(&w.req, Some(MODEL), None).await {
            Ok(res) => panic!("expected a wait, got {:?}", res.status),
            Err(e) => e,
        };
        let held = err.downcast_ref::<PlanWindowHeld>();
        assert!(held.is_some(), "{err:#}");
        assert!(held.unwrap().0.contains(&reason), "{err:#}");
        assert_eq!(rt.starts(), 0);
        let (runs, items): (i64, i64) = sqlx::query_as(
            "select (select count(*) from step_runs), (select count(*) from inbox_items)",
        )
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
        assert_eq!((runs, items), (0, 0));
        w.db.drop().await;
    }
}
