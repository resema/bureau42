//! Acceptance tests of feature #234: `b42 pause` and `b42 resume`, one test per scenario of its
//! demo. The owner's side is the built `b42`, the board and the Inbox pane in a pseudo terminal.
//! The daemon's side is its own scheduler, runner and merge queue, with GitHub and the agent's
//! container faked. Build `b42` first when this package is run alone (`cargo build -p b42`).

mod common;

use async_trait::async_trait;
use b42_agent_claude::ClaudeAgent;
use b42_bug::fakes::Fake;
use b42_feature::Outcome;
use b42_feature::fakes::FakeDesign;
use b42_feature::sched::{Scheduler, StoryStepper};
use b42_queue::RunOpts;
use b42_queue::fake::{FakeForge, FakePr};
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::runner::{RunRequest, run_step};
use b42_runner::runtime::RunMode;
use b42_runner::spec::{Step, StepSpec};
use b42_testdb::TestSchema;
use sqlx::{Connection, PgConnection, PgPool};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Output, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

const NOTE: &str = "weekly window at 98 %";
const MARKER: &str = "an item that waits";
const PR: i32 = 7;
const ROWS: usize = 30;
const COLS: usize = 120;

#[tokio::test(flavor = "multi_thread")]
async fn nothing_new_starts_what_runs_finishes() {
    // Given a running step, a ready story and a queued pull request with green CI
    let db = TestSchema::create("f234").await;
    let world = World::new(&db.url).await;
    let running = world.running_step().await;
    world.queue_pull_request();

    // When the owner runs `b42 pause --note "weekly window at 98 %"`
    let before = world.clock().await;
    world.ok(&["pause", "--note", NOTE]);
    let after = world.clock().await;
    world.daemon_pass().await;
    assert_eq!(world.run_status(running.feature).await, "running");
    assert_eq!(running.runtime.kills(), 0);

    // Then the running step finishes, and neither story nor pull request starts
    running.release.send(()).unwrap();
    let outcome = running.task.await.unwrap().unwrap();
    assert_eq!(outcome.status, "succeeded", "{outcome:?}");
    assert_eq!(world.run_status(running.feature).await, "succeeded");
    assert_eq!(running.runtime.kills(), 0);
    world.daemon_pass().await;
    world.assert_story_not_started().await;
    world.assert_pull_request_not_started().await;

    // And `b42 status --line`, the board and the Inbox show paused, since when, why
    let since = world.paused_since_between(&before, &after).await;
    world.assert_shown_paused(&since);
}

#[tokio::test(flavor = "multi_thread")]
async fn resume() {
    // Given bureau42 is paused with a ready story and a queued pull request
    let db = TestSchema::create("f234").await;
    let world = World::new(&db.url).await;
    world.queue_pull_request();
    world.ok(&["pause", "--note", NOTE]);
    world.daemon_pass().await;
    world.assert_story_not_started().await;
    world.assert_pull_request_not_started().await;
    let since = world.paused_since().await;
    world.assert_shown_paused(&since);

    // When the owner runs `b42 resume`
    world.ok(&["resume"]);
    world.daemon_pass().await;

    // Then the story's step starts and the pull request is merged
    world.assert_story_started().await;
    assert_eq!(world.entry_state().await, "merged");
    assert_eq!(world.forge.calls_starting("merge ").len(), 1);
    assert!(world.forge.pr_state(PR).merged.is_some());

    // And the board, the status line and the Inbox no longer say paused
    world.assert_not_shown_paused();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_deploy_keeps_the_pause() {
    // Given bureau42 is paused with a ready story
    let live = LiveDatabase::create().await;
    let world = World::new(&live.url).await;
    let deployment = Deployment::new(&world, &live);
    world.ok(&["pause", "--note", NOTE]);
    let paused = world.pause_row().await;
    let since = world.paused_since().await;
    world.assert_story_not_started().await;

    // When the owner runs `b42 deploy --main` and it goes live
    let out = deployment.run(&world, &["deploy", "--main"]);
    assert!(out.status.success(), "{}", deployment.report(&out));
    let current = std::fs::read_link(world.home.path().join("current")).unwrap();
    assert_eq!(
        current.file_name().unwrap().to_str(),
        Some(deployment.new_sha.as_str()),
        "{}",
        deployment.report(&out)
    );
    let state: String = sqlx::query_scalar("select state from deploys where sha = $1")
        .bind(&deployment.new_sha)
        .fetch_one(&world.pool)
        .await
        .unwrap();
    assert_eq!(state, "done", "{}", deployment.report(&out));

    // Then bureau42 is still paused with the same time and note
    assert_eq!(world.pause_row().await, paused);
    assert_eq!(paused.1.as_deref(), Some(NOTE));
    world.assert_shown_paused(&since);

    // And the story has not started, also not in a pass after the deploy
    world.daemon_pass().await;
    world.assert_story_not_started().await;
    // The same pass does start it without the pause: only the pause held it.
    world.ok(&["resume"]);
    world.daemon_pass().await;
    world.assert_story_started().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn from_the_board() {
    // Given the board and a ready story
    let db = TestSchema::create("f234").await;
    let world = World::new(&db.url).await;
    let mut board = world.pane(&["board"]);
    board.wait_for(MARKER);
    assert!(!board.screen().contains("paused"), "{}", board.screen());

    // When the owner presses `p`, types a note and confirms
    let before = world.clock().await;
    board.keys("p");
    board.wait_for("pause, note");
    board.keys(NOTE);
    board.wait_for(NOTE);
    board.keys("\r");

    // Then the board says paused with that note, and the story does not start
    board.wait_for("bureau42 is paused since ");
    let after = world.clock().await;
    let since = world.paused_since_between(&before, &after).await;
    board.wait_for(&format!("bureau42 is paused since {since}: {NOTE}"));
    world.daemon_pass().await;
    world.assert_story_not_started().await;
}

// --- The world of a scenario ---------------------------------------------------------------

/// A database with one repository, one ready story and one Inbox item, and the daemon's ports.
struct World {
    url: String,
    pool: PgPool,
    home: tempfile::TempDir,
    files: tempfile::TempDir,
    repo: i64,
    story_feature: i64,
    forge: FakeForge,
    stepper: Arc<Stepper>,
    scheduler: Scheduler,
}

impl World {
    async fn new(url: &str) -> World {
        let home = tempfile::tempdir().unwrap();
        let files = tempfile::tempdir().unwrap();
        let out = common::b42(&["migrate"], url, home.path());
        assert!(out.status.success(), "{out:?}");
        let out = common::b42(
            &["repo", "add", "demo", "--github", "acme/demo"],
            url,
            home.path(),
        );
        assert!(out.status.success(), "{out:?}");
        let pool = b42_store::connect(url).await.unwrap();
        let repo: i64 = sqlx::query_scalar("select id from repos where name = 'demo'")
            .fetch_one(&pool)
            .await
            .unwrap();
        b42_testdb::seed_usage_reading(&pool, 10.0).await;

        let story_feature = feature(&pool, repo, 1, "planned").await;
        let story = b42_feature::cut::Story {
            id: "a".into(),
            n: Some(1),
            builds: vec!["SYS-1".into()],
            title: "A ready story".into(),
            after: vec![],
            paths: vec!["src/**".into()],
            spec: "Do it.".into(),
            changes_tests: vec![],
        };
        b42_feature::cut::load_stories(&pool, story_feature, &[story])
            .await
            .unwrap();
        sqlx::query("update stories set state = 'ready' where feature_id = $1")
            .bind(story_feature)
            .execute(&pool)
            .await
            .unwrap();

        b42_inbox::store::add(
            &pool,
            &b42_inbox::store::NewItem {
                kind: "exception".into(),
                subject: "demo".into(),
                title: MARKER.into(),
                body: "Waits.".into(),
                options: vec!["ok".into()],
            },
        )
        .await
        .unwrap();

        let origin = repository(&files.path().join("origin"));
        let stepper = Arc::new(Stepper {
            pool: pool.clone(),
            origin,
            runs: files.path().join("runs"),
            runtime: FakeRuntime::with_lines(vec!["usage m1 1 1".into()]),
        });
        // A planned feature has its spec on main.
        let fake = Arc::new(Fake::default());
        fake.with(|s| {
            s.files
                .insert("docs/features/1/feature.md".into(), "# A feature\n".into());
        });
        let scheduler = Scheduler::new(
            pool.clone(),
            fake,
            Arc::new(FakeDesign::default()),
            stepper.clone(),
            b42_store::usage::DEFAULT_WINDOW_PU,
        );
        World {
            url: url.to_owned(),
            pool,
            home,
            files,
            repo,
            story_feature,
            forge: FakeForge::with([(PR, FakePr::new("aaa"))]),
            stepper,
            scheduler,
        }
    }

    /// The built `b42` as the owner runs it, in UTC.
    fn command(&self, program: &Path) -> Command {
        let mut c = Command::new(program);
        c.env("B42_DATABASE_URL", &self.url)
            .env("B42_DB_KEYCHAIN_ITEM", "bureau42-test-absent")
            .env("B42_HOME", self.home.path())
            .env("HOME", self.files.path())
            .env("TZ", "UTC")
            .env("USER", "owner")
            .env_remove("B42_CONFIG");
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("HERDR") {
                c.env_remove(name);
            }
        }
        c
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self
            .command(&binary())
            .args(args)
            .output()
            .expect("b42 runs");
        assert!(out.status.success(), "b42 {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn pane(&self, args: &[&str]) -> Terminal {
        let mut c = self.command(Path::new("script"));
        let line = format!(
            "stty rows {ROWS} cols {COLS}; exec '{}' {}",
            binary().display(),
            args.join(" ")
        );
        c.args(["-qfec", &line, "/dev/null"])
            .env("SHELL", "/bin/sh")
            .env("TERM", "xterm");
        Terminal::spawn(c)
    }

    fn queue_pull_request(&self) {
        self.ok(&["queue", "add", "demo", &PR.to_string()]);
    }

    /// What the daemon does on a pass that matters here: the story scheduler and the queue.
    async fn daemon_pass(&self) {
        self.scheduler.run_repo(self.repo).await.unwrap();
        tokio::time::timeout(Duration::from_secs(60), self.scheduler.idle())
            .await
            .expect("the scheduler's runs end");
        let opts = RunOpts {
            poll: Duration::from_millis(10),
            timeout: Duration::from_secs(10),
        };
        b42_queue::run_all(&self.pool, &self.forge, &opts).await;
    }

    /// A Shape run of another feature, in flight until `release` is sent to.
    async fn running_step(&self) -> RunningStep {
        let id = feature(&self.pool, self.repo, 2, "idea").await;
        let (started_tx, started) = tokio::sync::oneshot::channel::<()>();
        let (release, released) = mpsc::channel::<()>();
        let (started_tx, released) = (Mutex::new(Some(started_tx)), Mutex::new(released));
        let mut runtime = FakeRuntime::with_lines(vec!["usage m1 1 1".into()]);
        runtime.on_start = Some(Arc::new(move |_| {
            if let Some(tx) = started_tx.lock().unwrap().take() {
                let _ = tx.send(());
            }
            tokio::task::block_in_place(|| {
                let _ = released
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(90));
            });
        }));
        let mut spec = StepSpec::for_feature(Step::Shape, id, "Shape it.");
        spec.mode = RunMode::Headless;
        let request = request(spec, &self.stepper.origin, &self.stepper.runs);
        let (pool, runs) = (self.pool.clone(), runtime.clone());
        let task = tokio::spawn(async move {
            let token = FakeToken("token".into());
            run_step(&pool, &runs, &token, &ClaudeAgent, &request).await
        });
        tokio::time::timeout(Duration::from_secs(60), started)
            .await
            .expect("the step starts")
            .expect("the step starts");
        assert_eq!(self.run_status(id).await, "running");
        RunningStep {
            feature: id,
            runtime,
            release,
            task,
        }
    }

    async fn run_status(&self, feature: i64) -> String {
        sqlx::query_scalar("select status from step_runs where feature_id = $1")
            .bind(feature)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn story(&self) -> (String, bool, i64) {
        sqlx::query_as(
            "select state, started_at is not null, \
             (select count(*) from step_runs r where r.feature_id = s.feature_id) \
             from stories s where feature_id = $1",
        )
        .bind(self.story_feature)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn assert_story_not_started(&self) {
        assert_eq!(self.story().await, ("ready".to_owned(), false, 0));
        assert_eq!(self.stepper.runtime.starts(), 0);
    }

    async fn assert_story_started(&self) {
        let (_, started, runs) = self.story().await;
        assert!(started);
        assert_eq!(runs, 1);
        assert_eq!(self.stepper.runtime.starts(), 1);
    }

    async fn entry_state(&self) -> String {
        sqlx::query_scalar("select state from queue_entries where pr_number = $1")
            .bind(PR)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn assert_pull_request_not_started(&self) {
        assert_eq!(self.entry_state().await, "queued");
        assert!(self.forge.calls_starting("update ").is_empty());
        assert!(self.forge.calls_starting("merge ").is_empty());
        assert!(self.forge.pr_state(PR).merged.is_none());
    }

    /// The database's minute, as a pause's "since" is shown with `TZ=UTC`.
    async fn clock(&self) -> String {
        sqlx::query_scalar(
            "select to_char(clock_timestamp() at time zone 'UTC', 'YYYY-MM-DD HH24:MI')",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn paused_since(&self) -> String {
        sqlx::query_scalar(
            "select to_char(paused_at at time zone 'UTC', 'YYYY-MM-DD HH24:MI') \
             from pauses where resumed_at is null",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn paused_since_between(&self, before: &str, after: &str) -> String {
        let since = self.paused_since().await;
        assert!(
            before <= since.as_str() && since.as_str() <= after,
            "paused since {since}, not between {before} and {after}"
        );
        since
    }

    /// The open pause's exact time and note.
    async fn pause_row(&self) -> (String, Option<String>) {
        sqlx::query_as("select paused_at::text, note from pauses where resumed_at is null")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// Every way the Inbox is read without a terminal.
    fn inbox_texts(&self) -> [String; 3] {
        let (width, height) = (COLS.to_string(), ROWS.to_string());
        [
            self.ok(&["inbox", "list"]),
            self.ok(&["inbox", "batch"]),
            self.ok(&[
                "inbox",
                "tui",
                "--render-once",
                "--width",
                &width,
                "--height",
                &height,
            ]),
        ]
    }

    fn assert_shown_paused(&self, since: &str) {
        let status = self.ok(&["status", "--line"]);
        let short = format!("paused since {since}: {NOTE}");
        assert!(status.contains(&short), "{status}");
        let full = format!("bureau42 is paused since {since}: {NOTE}");
        for text in self.inbox_texts() {
            assert!(text.contains(&full), "missing {full:?} in:\n{text}");
        }
        for pane in ["board", "inbox"] {
            self.pane(&[pane]).wait_for(&full);
        }
    }

    fn assert_not_shown_paused(&self) {
        let status = self.ok(&["status", "--line"]);
        assert!(status.contains("need you"), "{status}");
        assert!(!status.contains("paused"), "{status}");
        for text in self.inbox_texts() {
            assert!(text.contains(MARKER), "{text}");
            assert!(!text.contains("paused"), "{text}");
        }
        for args in ["board", "inbox"] {
            let mut pane = self.pane(&[args]);
            pane.wait_for(MARKER);
            // A refresh later, so that a late banner would be there.
            std::thread::sleep(Duration::from_secs(3));
            assert!(!pane.screen().contains("paused"), "{}", pane.screen());
        }
    }
}

struct RunningStep {
    feature: i64,
    runtime: FakeRuntime,
    release: mpsc::Sender<()>,
    task: tokio::task::JoinHandle<anyhow::Result<b42_runner::runner::StepOutcome>>,
}

/// The step of a ready story: one real run of the runner, in a fake container.
struct Stepper {
    pool: PgPool,
    origin: String,
    runs: PathBuf,
    runtime: FakeRuntime,
}

#[async_trait]
impl StoryStepper for Stepper {
    async fn tick(&self, feature_id: i64, story_id: &str) -> anyhow::Result<Outcome> {
        let state: String =
            sqlx::query_scalar("select state from stories where feature_id = $1 and story_id = $2")
                .bind(feature_id)
                .bind(story_id)
                .fetch_one(&self.pool)
                .await?;
        if state != "ready" {
            return Ok(Outcome::Waiting);
        }
        let mut spec = StepSpec::for_feature(Step::Test, feature_id, "Test it.");
        spec.story_id = Some(story_id.to_owned());
        spec.mode = RunMode::Headless;
        let request = request(spec, &self.origin, &self.runs);
        let token = FakeToken("token".into());
        run_step(&self.pool, &self.runtime, &token, &ClaudeAgent, &request).await?;
        sqlx::query("update stories set state = 'testing' where feature_id = $1")
            .bind(feature_id)
            .execute(&self.pool)
            .await?;
        Ok(Outcome::Waiting)
    }
}

fn request(spec: StepSpec, origin: &str, runs: &Path) -> RunRequest {
    RunRequest {
        spec,
        repo_url: origin.to_owned(),
        base_branch: "main".into(),
        merge_branch: None,
        image: "agent".into(),
        runs_dir: runs.to_owned(),
    }
}

async fn feature(pool: &PgPool, repo: i64, issue: i32, state: &str) -> i64 {
    b42_feature::store::insert_new(pool, repo, issue, "A feature", "Text.")
        .await
        .unwrap();
    sqlx::query_scalar(
        "update features set state = $3 where repo_id = $1 and issue_number = $2 returning id",
    )
    .bind(repo)
    .bind(issue)
    .bind(state)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A git repository with one commit on `main`; returns its path.
fn repository(dir: &Path) -> String {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("README.md"), "# demo\n").unwrap();
    git(dir, &["init", "--quiet", "--initial-branch=main"]);
    git(dir, &["add", "README.md"]);
    git(dir, &["commit", "--quiet", "-m", "first"]);
    dir.display().to_string()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// The `b42` of this build, found as `common` finds it.
fn binary() -> PathBuf {
    let exe = std::env::current_exe().expect("the path of the test binary");
    exe.ancestors()
        .map(|dir| dir.join("b42"))
        .find(|path| path.is_file())
        .expect("no b42: run `cargo build -p b42`")
}

// --- A pane in a pseudo terminal -----------------------------------------------------------

struct Terminal {
    child: Child,
    input: ChildStdin,
    output: Arc<Mutex<Vec<u8>>>,
}

impl Terminal {
    fn spawn(mut command: Command) -> Terminal {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("script runs");
        let input = child.stdin.take().unwrap();
        let mut from = child.stdout.take().unwrap();
        let output = Arc::new(Mutex::new(Vec::new()));
        let into = output.clone();
        std::thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            while let Ok(n) = from.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                into.lock().unwrap().extend_from_slice(&chunk[..n]);
            }
        });
        Terminal {
            child,
            input,
            output,
        }
    }

    fn keys(&mut self, keys: &str) {
        self.input.write_all(keys.as_bytes()).unwrap();
        self.input.flush().unwrap();
    }

    /// What is on the screen: the cursor moves and clears of the output, applied to a grid.
    fn screen(&self) -> String {
        let bytes = self.output.lock().unwrap().clone();
        let text = String::from_utf8_lossy(&bytes);
        let mut grid = vec![vec![' '; COLS]; ROWS];
        let (mut row, mut col) = (0usize, 0usize);
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            match c {
                '\u{1b}' => {
                    if chars.next() != Some('[') {
                        continue;
                    }
                    let mut params = String::new();
                    for p in chars.by_ref() {
                        if ('@'..='~').contains(&p) {
                            if p == 'H' {
                                let mut at = params.split(';').map(|n| n.parse().unwrap_or(1));
                                row = at.next().unwrap_or(1usize).saturating_sub(1);
                                col = at.next().unwrap_or(1usize).saturating_sub(1);
                            } else if p == 'J' && params == "2" {
                                grid = vec![vec![' '; COLS]; ROWS];
                            }
                            break;
                        }
                        params.push(p);
                    }
                }
                '\r' => col = 0,
                '\n' => row += 1,
                c => {
                    if row < ROWS && col < COLS {
                        grid[row][col] = c;
                    }
                    col += 1;
                }
            }
        }
        grid.iter()
            .map(|line| line.iter().collect::<String>().trim_end().to_owned())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn wait_for(&mut self, want: &str) {
        let start = Instant::now();
        while !self.screen().contains(want) {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "{want:?} is not on the screen:\n{}",
                self.screen()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// --- A deploy ------------------------------------------------------------------------------

/// A database of its own, as a deploy dumps, restores and creates databases.
struct LiveDatabase {
    base: String,
    name: String,
    url: String,
}

impl LiveDatabase {
    async fn create() -> LiveDatabase {
        let base = std::env::var(b42_testdb::URL_ENV).expect("the test database");
        let name = format!("t_f234_deploy_{}", std::process::id());
        let mut admin = PgConnection::connect(&base).await.unwrap();
        sqlx::query(&format!("create database {name}"))
            .execute(&mut admin)
            .await
            .unwrap();
        let (server, _) = base.rsplit_once('/').expect("a database in the URL");
        let url = format!("{server}/{name}");
        LiveDatabase { base, name, url }
    }
}

impl Drop for LiveDatabase {
    fn drop(&mut self) {
        let (base, name) = (self.base.clone(), self.name.clone());
        let _ = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                let Ok(mut admin) = PgConnection::connect(&base).await else {
                    return;
                };
                for suffix in ["", "_try", "_restore", "_failed"] {
                    let drop = format!("drop database if exists {name}{suffix} with (force)");
                    let _ = sqlx::query(&drop).execute(&mut admin).await;
                }
            });
        })
        .join();
    }
}

/// `docker` for a host without one: the containers are local Postgres clusters.
const FAKE_DOCKER: &str = r#"#!/bin/sh
set -e
bin=/usr/lib/postgresql/17/bin
state=$FAKE_DOCKER_STATE
if ! getent passwd "$(id -u)" >/dev/null; then
    echo "postgres:x:$(id -u):$(id -g):postgres:$state:/bin/false" >"$state.passwd"
    echo "postgres:x:$(id -g):" >"$state.group"
    export NSS_WRAPPER_PASSWD="$state.passwd" NSS_WRAPPER_GROUP="$state.group"
    export LD_PRELOAD=libnss_wrapper.so
fi
command=$1
shift
case $command in
inspect) echo image ;;
run)
    name=
    user=
    while [ $# -gt 0 ]; do
        case $1 in
        --name) name=$2; shift ;;
        POSTGRES_USER=*) user=${1#*=} ;;
        esac
        shift
    done
    dir=$state/$name
    mkdir -p "$dir"
    printf %s "$POSTGRES_PASSWORD" >"$dir/password"
    $bin/initdb -D "$dir/data" -U "$user" --auth=scram-sha-256 --pwfile="$dir/password" \
        --no-sync --locale=C.UTF-8 >&2
    $bin/pg_ctl -D "$dir/data" -l "$dir/log" -w start >&2 -o "-p $FAKE_DOCKER_PORT \
        -c unix_socket_directories='' -c listen_addresses=127.0.0.1 -c fsync=off"
    ;;
port) echo "127.0.0.1:$FAKE_DOCKER_PORT" ;;
exec)
    container=$2
    program=$3
    shift 3
    if [ "$container" = livedb ]; then
        PGPASSWORD=$FAKE_LIVE_PASSWORD exec $bin/$program -h "$FAKE_LIVE_HOST" \
            -p "$FAKE_LIVE_PORT" "$@"
    fi
    PGPASSWORD=$(cat "$state/$container/password") exec $bin/$program -h 127.0.0.1 \
        -p "$FAKE_DOCKER_PORT" "$@"
    ;;
ps) ls "$state" ;;
rm)
    for name; do
        case $name in
        -*) ;;
        *)
            $bin/pg_ctl -D "$state/$name/data" -m immediate stop >&2 || true
            rm -rf "$state/$name"
            ;;
        esac
    done
    ;;
*) exit 1 ;;
esac
"#;

/// What `b42 deploy` needs around it: an installed release, bureau42's own repository, and
/// stand-ins for cargo, herdr and, without `B42_TEST_DB_CONTAINER` (CI sets it), docker. The
/// releases' `b42 up` only writes the heartbeat of its commit.
struct Deployment {
    env: Vec<(String, String)>,
    new_sha: String,
}

impl Deployment {
    fn new(world: &World, live: &LiveDatabase) -> Deployment {
        let files = world.files.path();
        let bin = files.join("stand-ins");
        std::fs::create_dir_all(&bin).unwrap();

        let release = files.join("release-b42");
        script(
            &release,
            &format!(
                "#!/bin/sh\n\
                 sha=$(basename \"$(dirname \"$(readlink -f \"$0\")\")\")\n\
                 case \"$1\" in\n\
                 up) exec psql \"$B42_DATABASE_URL\" -v ON_ERROR_STOP=1 -c \"insert into \
                 daemon_heartbeat (id, at, sha) values (1, now(), '$sha') on conflict (id) \
                 do update set at = excluded.at, sha = excluded.sha\" ;;\n\
                 down) exit 0 ;;\n\
                 *) exec '{}' \"$@\" ;;\n\
                 esac\n",
                binary().display()
            ),
        );
        let old = "0000000000000000000000000000000000000001";
        let installed = world.home.path().join("releases").join(old);
        std::fs::create_dir_all(&installed).unwrap();
        for name in ["b42", "b42d"] {
            std::fs::copy(&release, installed.join(name)).unwrap();
        }
        std::os::unix::fs::symlink(
            Path::new("releases").join(old),
            world.home.path().join("current"),
        )
        .unwrap();

        script(
            &bin.join("cargo"),
            &format!(
                "#!/bin/sh\nset -e\nmkdir -p \"$CARGO_TARGET_DIR/release\"\n\
                 for name in b42 b42d; do cp '{}' \"$CARGO_TARGET_DIR/release/$name\"; done\n",
                release.display()
            ),
        );
        script(&bin.join("herdr"), "#!/bin/sh\nexit 0\n");

        let source = repository(&files.join("bureau42"));
        let new_sha = git(Path::new(&source), &["rev-parse", "HEAD"]);
        world.ok(&["repo", "add", "bureau42", "--github", "acme/bureau42"]);

        let mut env: Vec<(String, String)> = vec![
            ("B42_SELF_REPO".into(), "bureau42".into()),
            ("B42_CARGO".into(), bin.join("cargo").display().to_string()),
            ("GIT_CONFIG_COUNT".into(), "1".into()),
            (
                "GIT_CONFIG_KEY_0".into(),
                format!("url.file://{source}.insteadOf"),
            ),
            (
                "GIT_CONFIG_VALUE_0".into(),
                "https://github.com/acme/bureau42.git".into(),
            ),
        ];
        match std::env::var("B42_TEST_DB_CONTAINER") {
            Ok(container) => env.push(("B42_DB_CONTAINER".into(), container)),
            Err(_) => {
                script(&bin.join("docker"), FAKE_DOCKER);
                let state = files.join("docker");
                std::fs::create_dir_all(&state).unwrap();
                let port = std::net::TcpListener::bind("127.0.0.1:0")
                    .unwrap()
                    .local_addr()
                    .unwrap()
                    .port();
                // postgres://<user>:<password>@<host>:<port>/<database>
                let (login, rest) = live.url.rsplit_once('@').expect("a login in the URL");
                let password = login.rsplit_once(':').expect("a password in the URL").1;
                let address = rest.split('/').next().unwrap();
                let (host, live_port) = address.rsplit_once(':').expect("a port in the URL");
                env.extend(
                    [
                        ("B42_DB_CONTAINER", "livedb".to_owned()),
                        ("FAKE_DOCKER_STATE", state.display().to_string()),
                        ("FAKE_DOCKER_PORT", port.to_string()),
                        ("FAKE_LIVE_PASSWORD", password.to_owned()),
                        ("FAKE_LIVE_HOST", host.to_owned()),
                        ("FAKE_LIVE_PORT", live_port.to_owned()),
                    ]
                    .map(|(k, v)| (k.to_owned(), v)),
                );
            }
        }
        let path = std::env::var("PATH").unwrap_or_default();
        env.push(("PATH".into(), format!("{}:{path}", bin.display())));
        Deployment { env, new_sha }
    }

    fn run(&self, world: &World, args: &[&str]) -> Output {
        world
            .command(&binary())
            .args(args)
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .output()
            .expect("b42 runs")
    }

    fn report(&self, out: &Output) -> String {
        format!(
            "{}\n{}\n{}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    }
}

fn script(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}
