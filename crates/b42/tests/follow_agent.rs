//! Feature #230, story `follow`: `b42 step follow` reads a run with the adapter
//! of its row, and says when that CLI has no live chat (SYS-161, SYS-164). The
//! built binary follows recorded runs under settings that route only to Claude.

use b42_testdb::TestSchema;
use sqlx::PgPool;
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const CODEX: &str = include_str!("../../b42-agent-codex/tests/fixtures/exec-json.jsonl");
const CLAUDE: &str = include_str!("../../b42-runner/tests/fixtures/stream_sample.jsonl");

const CODEX_READ_ONLY: &str = "Codex has no live chat yet: this view is read only.\n";
/// What Codex's renderer makes of [`CODEX`].
const CODEX_RENDERED: &str = "> bash -lc ls\n\
     Repo contains docs, sdk, and examples directories.\n\
     Second turn.\n";
/// What Claude's renderer makes of [`CLAUDE`].
const CLAUDE_RENDERED: &str = "== session started (claude-sonnet-5-5)\n\
     > I will read the context first.\n  Then the test file.\n\
     -> Read  /context/bug.md\n\
     -> Bash  uv run pytest -x tests/test_model.py\n\
     -> TodoWrite\n\
     == agent finished: success\n";

/// A migrated private schema with one bug, a runs directory and a settings file
/// that routes every step to Claude.
struct World {
    schema: TestSchema,
    pool: PgPool,
    dir: tempfile::TempDir,
    bug_id: i64,
}

impl World {
    async fn new() -> World {
        let schema = TestSchema::create("followagent").await;
        let pool = b42_store::connect(&schema.url).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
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
        std::fs::write(
            dir.path().join("config.toml"),
            "[agent]\ndefault = \"claude\"\n",
        )
        .unwrap();
        World {
            schema,
            pool,
            dir,
            bug_id,
        }
    }

    /// A recorded run of `agent` with this transcript.
    async fn run(&self, agent: &str, status: &str, interactive: bool, transcript: &str) -> i64 {
        let id: i64 = sqlx::query_scalar(
            "insert into step_runs (bug_id, step, input_hash, status, model, agent, interactive) \
             values ($1, 'reproduce', $2 || $3 || $4::text, $3, 'm', $2, $4) returning id",
        )
        .bind(self.bug_id)
        .bind(agent)
        .bind(status)
        .bind(interactive)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        let run = self.dir.path().join("runs").join(id.to_string());
        std::fs::create_dir_all(&run).unwrap();
        std::fs::write(run.join("transcript.jsonl"), transcript).unwrap();
        id
    }

    /// `b42 step follow <run>`, with the run mode wished for, if any.
    fn follow(&self, run_id: i64, wish: Option<&str>) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_b42"));
        command
            .args(["step", "follow", &run_id.to_string()])
            .env("B42_DATABASE_URL", &self.schema.url)
            .env("B42_RUNS_DIR", self.dir.path().join("runs"))
            .env("B42_CONFIG", self.dir.path().join("config.toml"))
            .env_remove("B42_RUN_MODE");
        if let Some(mode) = wish {
            command.env("B42_RUN_MODE", mode);
        }
        command
    }

    /// The output of following an ended run.
    fn followed(&self, run_id: i64, wish: Option<&str>) -> String {
        let out = self.follow(run_id, wish).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    }
}

/// The follower, killed when dropped.
struct Follower(Child);

impl Drop for Follower {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test]
async fn a_codex_run_under_claude_settings_is_read_only_and_rendered_by_codex() {
    let world = World::new().await;
    let run = world.run("codex", "succeeded", false, CODEX).await;
    assert_eq!(
        world.followed(run, None),
        format!("{CODEX_READ_ONLY}{CODEX_RENDERED}== run {run} succeeded\n")
    );
}

#[tokio::test]
async fn the_live_chat_line_goes_by_the_capability_not_by_the_wish() {
    let world = World::new().await;
    // Asked for interactive: Codex still cannot.
    let codex = world.run("codex", "succeeded", false, CODEX).await;
    assert_eq!(
        world.followed(codex, Some("interactive")),
        format!("{CODEX_READ_ONLY}{CODEX_RENDERED}== run {codex} succeeded\n")
    );
    // Claude can, also when the run was headless and headless is wished for.
    for interactive in [false, true] {
        let claude = world.run("claude", "succeeded", interactive, CLAUDE).await;
        assert_eq!(
            world.followed(claude, Some("headless")),
            format!("{CLAUDE_RENDERED}== run {claude} succeeded\n")
        );
    }
}

#[tokio::test]
async fn a_followed_codex_run_says_read_only_first_while_it_still_runs() {
    let world = World::new().await;
    let run = world.run("codex", "running", false, CODEX).await;
    let mut child = Follower(
        world
            .follow(run, Some("interactive"))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut stdout = BufReader::new(child.0.stdout.take().unwrap());
    let (send, first) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        send.send(line).unwrap();
        let mut rest = String::new();
        stdout.read_to_string(&mut rest).unwrap();
        rest
    });
    let line = first
        .recv_timeout(Duration::from_secs(20))
        .expect("no line while the run runs");
    assert_eq!(line, CODEX_READ_ONLY);

    sqlx::query("update step_runs set status = 'succeeded', ended_at = now() where id = $1")
        .bind(run)
        .execute(&world.pool)
        .await
        .unwrap();
    assert_eq!(
        reader.join().unwrap(),
        format!("{CODEX_RENDERED}== run {run} succeeded\n")
    );
    assert!(child.0.wait().unwrap().success());
}

#[tokio::test]
async fn a_kimi_run_without_a_live_chat_is_named_in_the_first_line() {
    let world = World::new().await;
    let run = world.run("kimi", "succeeded", false, "").await;
    assert_eq!(
        world.followed(run, None),
        format!("Kimi has no live chat yet: this view is read only.\n== run {run} succeeded\n")
    );
}

#[tokio::test]
async fn a_run_of_an_unknown_agent_shows_its_raw_lines_and_no_live_chat_line() {
    let world = World::new().await;
    // JSON that a known adapter would render, plain text, an indented line, and
    // a last line without a newline.
    let transcript = "{\"type\":\"item.completed\",\
         \"item\":{\"type\":\"agent_message\",\"text\":\"hi\"}}\n\
         not json at all\n  indented {\n{\"last\":true}";
    let run = world.run("nosuchcli", "succeeded", false, transcript).await;
    assert_eq!(
        world.followed(run, None),
        format!("{transcript}\n== run {run} succeeded\n")
    );
}
