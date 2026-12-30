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
