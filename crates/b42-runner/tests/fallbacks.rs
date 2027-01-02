//! Story `run-mode` of feature #230: the run's mode is stored in `step_runs.interactive` and
//! read from there, never from the presence of a session id. A CLI that lacks something still
//! runs. The adapter here is a fake one.

mod common;

use anyhow::{Result, bail};
use b42_agent::{
    AgentCli, AgentEvent, AgentId, Capabilities, CredentialSpec, EventDecoder, Launch,
    PERMISSION_DIR_REL, PermissionPrompt, RunMode, SessionArg, SessionRef, StepRequest, Usage,
};
use b42_runner::fake::{FakeRun, FakeRuntime, FakeToken};
use b42_runner::runtime::ContainerRuntime;
use b42_runner::{ContainerSpec, DockerCli, RunRequest, Step, StepOutcome, StepSpec, run_step};
use common::{TestDb, remote, test_db};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The session file of the fake CLI, below the run's home.
const SESSION_FILE: &str = ".fake/session.log";

/// A fake adapter with the capabilities a test gives it. Its lines are `session <id>`,
/// `typed <text>`, `turn-end` and `usage <input> <output>`.
struct Cli {
    live_chat: bool,
    prompts: bool,
    chooses_id: bool,
    /// The session of every launch.
    sessions: Mutex<Vec<Option<SessionRef>>>,
}

impl Cli {
    fn new(live_chat: bool, prompts: bool, chooses_id: bool) -> Cli {
        Cli {
            live_chat,
            prompts,
            chooses_id,
            sessions: Mutex::new(Vec::new()),
        }
    }

    /// No live chat at all.
    fn headless_only() -> Cli {
        Cli::new(false, false, false)
    }

    /// A live chat, but no session id from the caller and no permission prompts.
    fn live_chat_without_id() -> Cli {
        Cli::new(true, false, false)
    }

    fn sessions(&self) -> Vec<Option<SessionRef>> {
        self.sessions.lock().unwrap().clone()
    }
}

struct Lines;

impl EventDecoder for Lines {
    fn feed(&mut self, line: &str) -> Vec<AgentEvent> {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "session" => vec![AgentEvent::Session(rest.to_owned())],
            "typed" => vec![AgentEvent::UserText(rest.to_owned())],
            "turn-end" => vec![AgentEvent::TurnEnded],
            "usage" => {
                let mut n = rest.split(' ').map(|v| v.parse().unwrap());
                vec![AgentEvent::Usage(Usage {
                    turns: 1,
                    input: n.next().unwrap(),
                    output: n.next().unwrap(),
                    ..Usage::default()
                })]
            }
            _ => vec![],
        }
    }
}

impl AgentCli for Cli {
    fn id(&self) -> AgentId {
        AgentId("fake-cli")
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            interactive: self.live_chat,
            permission_prompts: self.prompts,
            usage_readings: false,
            chooses_session_id: self.chooses_id,
            billed_per_token: false,
        }
    }

    fn defaults(&self) -> (&'static str, &'static str) {
        ("fake-model", "medium")
    }

    fn api_hosts(&self) -> &'static [&'static str] {
        &[]
    }

    fn login_forms(&self, _login: &str) -> Vec<String> {
        Vec::new()
    }

    fn launch(&self, req: &StepRequest, mode: RunMode) -> Result<Launch> {
        if mode == RunMode::Interactive && !self.live_chat {
            bail!("the fake CLI has no live chat");
        }
        if mode == RunMode::Interactive && self.chooses_id && req.session.is_none() {
            bail!("an interactive run of this fake CLI needs a session id");
        }
        self.sessions.lock().unwrap().push(req.session.clone());
        Ok(Launch {
            command: vec!["fake-cli".into(), req.prompt.clone()],
            dirs: vec![".fake".into()],
            files: vec![],
        })
    }

    fn credential(&self) -> CredentialSpec {
        CredentialSpec {
            env: "FAKE_CLI_TOKEN",
            keychain_item: "bureau42-fake-cli-test-token",
            label: "Fake",
        }
    }

    fn decoder(&self) -> Box<dyn EventDecoder> {
        Box::new(Lines)
    }

    fn transcript(&self, home: &Path, _session: SessionArg<'_>) -> Option<PathBuf> {
        Some(home.join(SESSION_FILE)).filter(|p| p.is_file())
    }

    fn plan_reading_file(&self) -> Option<&'static str> {
        None
    }

    fn permission_prompt(&self, request: &str) -> PermissionPrompt {
        PermissionPrompt {
            tool: "fake".into(),
            summary: request.into(),
            detail: request.into(),
        }
    }

    fn render_line(&self, line: &str) -> Vec<String> {
        vec![line.to_owned()]
    }
}

/// The fake runtime, which also notes the mode each container was started in. The plain
/// `start` is a headless one.
struct Runtime {
    inner: FakeRuntime,
    modes: Arc<Mutex<Vec<RunMode>>>,
}

impl Runtime {
    fn new(inner: FakeRuntime) -> Runtime {
        Runtime {
            inner,
            modes: Arc::default(),
        }
    }

    /// A container whose live chat has written `lines` to its session file.
    fn chat(lines: &'static [&'static str]) -> Runtime {
        Runtime::new(FakeRuntime {
            on_start: Some(Arc::new(move |c: &ContainerSpec| {
                write_session(&c.home_dir, lines)
            })),
            ..Default::default()
        })
    }

    /// A headless container that prints `lines`.
    fn printing(lines: &[&str]) -> Runtime {
        Runtime::new(FakeRuntime::with_lines(
            lines.iter().map(|l| (*l).to_owned()).collect(),
        ))
    }

    fn modes(&self) -> Vec<RunMode> {
        self.modes.lock().unwrap().clone()
    }

    fn spec(&self) -> ContainerSpec {
        self.inner.specs.lock().unwrap()[0].clone()
    }
}

impl ContainerRuntime for Runtime {
    type Running = FakeRun;

    async fn start(&self, spec: &ContainerSpec) -> Result<FakeRun> {
        self.modes.lock().unwrap().push(RunMode::Headless);
        self.inner.start(spec).await
    }

    async fn start_in(&self, spec: &ContainerSpec, mode: RunMode) -> Result<FakeRun> {
        self.modes.lock().unwrap().push(mode);
        self.inner.start(spec).await
    }
}

fn write_session(home: &Path, lines: &[&str]) {
    std::fs::create_dir_all(home.join(".fake")).unwrap();
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    std::fs::write(home.join(SESSION_FILE), text).unwrap();
}

struct Ran {
    out: StepOutcome,
    db: TestDb,
    _runs: tempfile::TempDir,
}

impl Ran {
    /// `step_runs.interactive` and `step_runs.session_id` of the run.
    async fn row(&self) -> (bool, Option<String>) {
        sqlx::query_as("select interactive, session_id from step_runs where id = $1")
            .bind(self.out.run_id)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    fn transcript(&self) -> String {
        std::fs::read_to_string(&self.out.transcript_path).unwrap()
    }
}

/// One Fix run of `cli` on `runtime`, with the mode `wish` asked for.
async fn run(cli: &Cli, runtime: &Runtime, wish: RunMode) -> Ran {
    let db = test_db().await;
    let (_r, url, _) = remote();
    let runs = tempfile::tempdir().unwrap();
    let mut spec = StepSpec::new(Step::Fix, db.bug_id, "p");
    spec.mode = wish;
    spec.idle_grace = Duration::from_millis(300);
    spec.wall_timeout = Duration::from_secs(20);
    spec.pack.insert("bug.md".into(), "# the bug".into());
    let out = run_step(
        &db.pool,
        runtime,
        &FakeToken("sk-test".into()),
        cli,
        &RunRequest {
            spec,
            repo_url: url,
            base_branch: "main".into(),
            merge_branch: None,
            image: "b42-agent:test".into(),
            runs_dir: runs.path().into(),
        },
    )
    .await
    .unwrap();
    Ran {
        out,
        db,
        _runs: runs,
    }
}

#[tokio::test]
async fn an_interactive_wish_runs_headless_when_the_cli_has_no_live_chat() {
    let cli = Cli::headless_only();
    let rt = Runtime::printing(&["usage 10 5", "turn-end"]);
    let ran = run(&cli, &rt, RunMode::Interactive).await;
    assert_eq!(ran.out.status, "succeeded", "{:?}", ran.out.exit_reason);
    assert_eq!(ran.out.exit_reason, None);
    assert_eq!(ran.row().await, (false, None));
    assert_eq!(rt.modes(), [RunMode::Headless]);
    assert_eq!(cli.sessions(), [None]);
    assert_eq!(ran.out.usage.output, 5, "its output was read");
    let agent: String = sqlx::query_scalar("select agent from step_runs where id = $1")
        .bind(ran.out.run_id)
        .fetch_one(&ran.db.pool)
        .await
        .unwrap();
    assert_eq!(agent, "fake-cli");
}

#[tokio::test]
async fn a_run_nobody_asked_to_be_interactive_is_stored_as_headless() {
    let cli = Cli::new(true, true, true);
    let rt = Runtime::printing(&["turn-end"]);
    let ran = run(&cli, &rt, RunMode::Headless).await;
    assert_eq!(ran.out.status, "succeeded", "{:?}", ran.out.exit_reason);
    assert_eq!(ran.row().await, (false, None));
    assert_eq!(rt.modes(), [RunMode::Headless]);
}

#[tokio::test]
async fn the_session_id_a_headless_cli_reports_is_recorded() {
    let cli = Cli::headless_only();
    let rt = Runtime::printing(&["session reported-7", "turn-end"]);
    let ran = run(&cli, &rt, RunMode::Headless).await;
    assert_eq!(ran.out.status, "succeeded", "{:?}", ran.out.exit_reason);
    // An id does not make the run interactive.
    assert_eq!(ran.row().await, (false, Some("reported-7".to_owned())));
    assert_eq!(cli.sessions(), [None], "no id is chosen for this CLI");
}

#[tokio::test]
async fn an_interactive_run_without_a_chosen_id_is_stored_read_and_marked_by_typed_text() {
    let cli = Cli::live_chat_without_id();
    let rt = Runtime::chat(&["usage 10 5", "typed also add a test", "turn-end"]);
    let ran = run(&cli, &rt, RunMode::Interactive).await;
    assert_eq!(ran.out.status, "succeeded", "{:?}", ran.out.exit_reason);
    assert_eq!(ran.row().await, (true, None));
    assert_eq!(rt.modes(), [RunMode::Interactive]);
    assert_eq!(cli.sessions(), [None], "no id is chosen for this CLI");
    assert_eq!(rt.spec().session_id, None);

    // Read: the session file is the run's transcript and counts.
    assert_eq!(
        ran.transcript(),
        "usage 10 5\ntyped also add a test\nturn-end\n"
    );
    assert_eq!((ran.out.usage.input, ran.out.usage.output), (10, 5));

    let (typed, text): (bool, Option<String>) =
        sqlx::query_as("select typed_into, typed_text from step_runs where id = $1")
            .bind(ran.out.run_id)
            .fetch_one(&ran.db.pool)
            .await
            .unwrap();
    assert!(typed);
    assert_eq!(text.as_deref(), Some("also add a test"));
}

#[tokio::test]
async fn the_session_id_an_interactive_cli_reports_fills_the_row() {
    let cli = Cli::live_chat_without_id();
    let rt = Runtime::chat(&["session reported-8", "turn-end"]);
    let ran = run(&cli, &rt, RunMode::Interactive).await;
    assert_eq!(ran.out.status, "succeeded", "{:?}", ran.out.exit_reason);
    assert_eq!(ran.row().await, (true, Some("reported-8".to_owned())));
}

#[tokio::test]
async fn an_interactive_run_with_a_chosen_id_is_stored_as_interactive() {
    let cli = Cli::new(true, true, true);
    let rt = Runtime::chat(&["turn-end"]);
    let ran = run(&cli, &rt, RunMode::Interactive).await;
    assert_eq!(ran.out.status, "succeeded", "{:?}", ran.out.exit_reason);
    let (interactive, id) = ran.row().await;
    assert!(interactive);
    let id = id.expect("an id was chosen");
    assert_eq!(cli.sessions(), [Some(SessionRef(id.clone()))]);
    assert_eq!(rt.spec().session_id, Some(id));
    assert_eq!(rt.modes(), [RunMode::Interactive]);
}

#[tokio::test]
async fn no_permission_item_is_raised_for_a_cli_without_prompts() {
    let cli = Cli::live_chat_without_id();
    let rt = Runtime::new(FakeRuntime {
        on_start: Some(Arc::new(|c: &ContainerSpec| {
            let dir = c.home_dir.join(PERMISSION_DIR_REL);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("1.request.json"), "{}").unwrap();
            write_session(&c.home_dir, &["turn-end"]);
        })),
        ..Default::default()
    });
    let ran = run(&cli, &rt, RunMode::Interactive).await;
    assert_eq!(ran.out.status, "succeeded", "{:?}", ran.out.exit_reason);
    assert_eq!(ran.row().await, (true, None));
    assert_eq!(ran.transcript(), "turn-end\n", "the session was watched");
    let items: i64 =
        sqlx::query_scalar("select count(*) from inbox_items where kind = 'permission'")
            .fetch_one(&ran.db.pool)
            .await
            .unwrap();
    assert_eq!(items, 0);
}

#[tokio::test]
async fn the_run_args_of_a_run_that_allows_every_tool_hold_the_containers_limits() {
    let cli = Cli::live_chat_without_id();
    let rt = Runtime::chat(&["turn-end"]);
    let ran = run(&cli, &rt, RunMode::Interactive).await;
    assert_eq!(ran.row().await, (true, None));
    let spec = rt.spec();
    let args = DockerCli::run_args(&spec);

    for limit in [
        ["--cpus", "4"],
        ["--memory", "6g"],
        ["--pids-limit", "2048"],
    ] {
        assert!(args.windows(2).any(|w| w == limit), "{limit:?}: {args:?}");
    }
    let context = spec.context_dir.display().to_string();
    let mounts: Vec<&String> = args.iter().filter(|a| a.contains(&context)).collect();
    assert_eq!(mounts, [&format!("{context}:/context:ro")]);
    assert!(
        !args.iter().any(|a| a.starts_with("--privileged")),
        "{args:?}"
    );
    assert!(!args.iter().any(|a| a.contains("docker.sock")), "{args:?}");
}

#[tokio::test]
async fn an_old_run_is_interactive_after_the_migration_if_it_had_a_session_id() {
    let schema = b42_testdb::TestSchema::create("runner").await;
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&schema.url)
        .await
        .unwrap();
    // The schema as it was before this story: up to migration 61.
    let before: Vec<_> = b42_store::MIGRATOR
        .iter()
        .filter(|m| m.version <= 61)
        .cloned()
        .collect();
    let old = sqlx::migrate::Migrator {
        migrations: before.into(),
        ..sqlx::migrate!("../b42-store/migrations")
    };
    old.run(&pool).await.unwrap();
    for (hash, session) in [("with-id", Some("sid-1")), ("without-id", None)] {
        sqlx::query(
            "insert into step_runs (step, input_hash, status, model, session_id) \
             values ('decide', $1, 'succeeded', 'm', $2)",
        )
        .bind(hash)
        .bind(session)
        .execute(&pool)
        .await
        .unwrap();
    }

    b42_store::migrate(&pool).await.unwrap();

    let rows: Vec<(String, bool)> =
        sqlx::query_as("select input_hash, interactive from step_runs order by id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        rows,
        [
            ("with-id".to_owned(), true),
            ("without-id".to_owned(), false)
        ]
    );
}
