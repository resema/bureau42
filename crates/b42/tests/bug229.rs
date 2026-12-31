//! Bug #229: no run records which agent ran it, and `b42 step follow` always
//! decodes with Claude's adapter. A step is routed to Codex, run (fake
//! container), then read back from the row and followed with the built binary.

use b42_agents::{AgentTable, Registry};
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::runtime::RunMode;
use b42_runner::{RunRequest, Step, StepSpec, run_step};
use b42_testdb::TestSchema;
use sqlx::PgPool;
use std::path::{Path, PathBuf};
use std::process::Command;

const CODEX: &str = include_str!("../../b42-agent-codex/tests/fixtures/exec-json.jsonl");

struct Ran {
    pool: PgPool,
    schema: TestSchema,
    dir: tempfile::TempDir,
    run_id: i64,
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@localhost"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

/// One `reproduce` run that the `[agent]` table routes to Codex.
/// A price for the test model: a Codex run without one is refused once the runner judges
/// cost (F190.3 `runner-limit`). The file stays for the whole test binary, since the first
/// `enable_file` counts.
fn price_the_test_model() {
    static FILE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let file = FILE.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap().keep();
        let file = dir.join("config.toml");
        std::fs::write(
            &file,
            "[codex_price.\"gpt-test\"]\ninput = 0\ncached_input = 0\noutput = 0\n",
        )
        .unwrap();
        file
    });
    b42_store::settings::enable_file(file.clone());
}

async fn run_on_codex() -> Ran {
    price_the_test_model();
    let schema = TestSchema::create("bug229").await;
    let pool = b42_store::connect(&schema.url).await.unwrap();
    b42_store::migrate(&pool).await.unwrap();
    b42_testdb::seed_usage_reading(&pool, 10.0).await;
    let repo: i64 =
        sqlx::query_scalar("insert into repos (name, github) values ('r', 'o/r') returning id")
            .fetch_one(&pool)
            .await
            .unwrap();
    let bug_id: i64 = sqlx::query_scalar(
        "insert into bugs (repo_id, issue_number, title, state) \
         values ($1, 1, 't', 'recorded') returning id",
    )
    .bind(repo)
    .fetch_one(&pool)
    .await
    .unwrap();

    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir(&src).unwrap();
    git(&src, &["init", "-q", "-b", "main"]);
    git(&src, &["commit", "-q", "--allow-empty", "-m", "c"]);

    let table = "[agent.steps.reproduce]\nagent = \"codex\"\nmodel = \"gpt-test\"\n";
    let route = Registry::from_table(AgentTable::parse(table).unwrap())
        .unwrap()
        .route("reproduce");
    let mut spec = StepSpec::new(Step::Reproduce, bug_id, "p");
    spec.mode = RunMode::Headless;
    spec.model = route.model.unwrap();
    spec.effort = route.effort.unwrap();
    let req = RunRequest {
        spec,
        repo_url: format!("file://{}", src.display()),
        base_branch: "main".into(),
        merge_branch: None,
        image: "img".into(),
        runs_dir: dir.path().join("runs"),
    };
    let runtime = FakeRuntime::with_lines(CODEX.lines().map(String::from).collect());
    let out = run_step(
        &pool,
        &runtime,
        &FakeToken("sk-test".into()),
        route.agent.as_ref(),
        &req,
    )
    .await
    .unwrap();
    assert_eq!(out.status, "succeeded", "{}", out.agent_stderr);
    Ran {
        pool,
        schema,
        dir,
        run_id: out.run_id,
    }
}

#[tokio::test]
async fn bug229_the_run_row_names_the_agent_and_model_it_was_routed_to() {
    let ran = run_on_codex().await;
    // Read through JSON so that a missing column is a failed assertion.
    let (agent, model): (Option<String>, String) =
        sqlx::query_as("select to_jsonb(s)->>'agent', s.model from step_runs s where s.id = $1")
            .bind(ran.run_id)
            .fetch_one(&ran.pool)
            .await
            .unwrap();
    assert_eq!(agent.as_deref(), Some("codex"));
    assert_eq!(model, "gpt-test");
    ran.pool.close().await;
    drop(ran.schema);
}

#[tokio::test]
async fn bug229_step_follow_renders_with_the_adapter_of_the_runs_agent() {
    let ran = run_on_codex().await;
    let out = Command::new(env!("CARGO_BIN_EXE_b42"))
        .args(["step", "follow", &ran.run_id.to_string()])
        .env("B42_DATABASE_URL", &ran.schema.url)
        .env("B42_RUNS_DIR", ran.dir.path().join("runs"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("> bash -lc ls\n"), "{text}");
    assert!(
        text.contains("Repo contains docs, sdk, and examples directories.\n"),
        "{text}"
    );
    ran.pool.close().await;
    drop(ran.schema);
}

fn rust_files(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, into);
        } else if path.extension().is_some_and(|e| e == "rs") {
            into.push(path);
        }
    }
}

#[test]
fn bug229_only_the_registry_and_the_claude_adapter_name_the_claude_adapter() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(crates).unwrap() {
        let krate = entry.unwrap().path();
        let allowed = ["b42-agents", "b42-agent-claude"]
            .iter()
            .any(|n| krate.ends_with(n));
        if !allowed && krate.join("src").is_dir() {
            rust_files(&krate.join("src"), &mut files);
        }
    }
    let offending: Vec<_> = files
        .iter()
        .filter(|f| {
            std::fs::read_to_string(f)
                .unwrap()
                .contains("b42_agent_claude::")
        })
        .collect();
    assert!(offending.is_empty(), "{offending:#?}");
}
