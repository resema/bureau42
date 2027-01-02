//! Acceptance of feature #188, "Start a chosen bug first": the scenarios of
//! its demo that need the key `s` in the Plan tab.

mod common;

use anyhow::{Result, bail};
use b42_agent_claude::ClaudeAgent;
use b42_board::db::{load_board, load_plan};
use b42_board::model::{App, Key};
use b42_board::plan::{PlanApp, Writer};
use b42_board::render::frame_text;
use b42_board::tui::{Pane, SelectedPane};
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_runner::{RunMode, RunRequest, Step, StepSpec, run_step};
use b42_store::first;
use b42_testdb::{TestSchema, seed_usage_reading};
use common::b42;
use sqlx::PgPool;
use std::path::Path;
use std::process::Command;
use tokio::runtime::{Handle, Runtime};

/// The writer of the pane, calling what `b42 bug start` calls.
struct PaneWriter {
    pool: PgPool,
    runtime: Handle,
}

impl Writer for PaneWriter {
    fn earlier(&mut self, _: i64) -> Result<()> {
        bail!("not part of this demo")
    }
    fn later(&mut self, _: i64) -> Result<()> {
        bail!("not part of this demo")
    }
    fn park(&mut self, _: i64) -> Result<()> {
        bail!("not part of this demo")
    }
    fn release(&mut self, _: i64) -> Result<()> {
        bail!("not part of this demo")
    }
    fn add(&mut self, _: i64, _: i64) -> Result<()> {
        bail!("not part of this demo")
    }
    fn move_to(&mut self, _: i64, _: i64) -> Result<()> {
        bail!("not part of this demo")
    }
    fn remove(&mut self, _: i64) -> Result<()> {
        bail!("not part of this demo")
    }
    fn new_milestone(&mut self, _: &str, _: &str) -> Result<()> {
        bail!("not part of this demo")
    }
    fn new_idea(&mut self, _: Option<i64>, _: Option<i64>, _: &str) -> Result<()> {
        bail!("not part of this demo")
    }
    fn start_bug(&mut self, issue: i32, repo: &str) -> Result<()> {
        self.runtime
            .block_on(first::choose(&self.pool, issue, Some(repo)))
            .map(|_| ())
    }
}

/// A migrated database with the repository `demo`, its recorded bugs #1 and #2
/// and a reading of `pct` percent of the plan window.
async fn given(pct: f64) -> (TestSchema, PgPool) {
    let db = TestSchema::create("f188").await;
    let pool = b42_store::connect(&db.url).await.unwrap();
    b42_store::migrate(&pool).await.unwrap();
    sqlx::query("insert into repos (name, github) values ('demo', 'o/demo')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "insert into bugs (repo_id, issue_number, title, state) \
         select id, n, 'bug ' || n, 'recorded' from repos, generate_series(1, 2) n",
    )
    .execute(&pool)
    .await
    .unwrap();
    seed_usage_reading(&pool, pct).await;
    (db, pool)
}

/// The Plan tab: its pane `plan-selected` on the stored data.
fn plan_tab(runtime: &Runtime, pool: &PgPool) -> SelectedPane {
    let view = runtime.block_on(load_plan(pool)).unwrap();
    SelectedPane(PlanApp::new(view).with_writer(Box::new(PaneWriter {
        pool: pool.clone(),
        runtime: runtime.handle().clone(),
    })))
}

/// Select #2 in the list `bugs` and press `s`.
fn select_2_and_press_s(pane: &mut SelectedPane) {
    for _ in 0..10 {
        if pane.0.selected_bug().is_some_and(|b| b.issue == 2) {
            break;
        }
        Pane::key(pane, Key::Down);
    }
    assert_eq!(pane.0.selected_bug().map(|b| b.issue), Some(2));
    assert!(!Pane::key(pane, Key::Char('s')));
    assert_eq!(pane.0.notice(), None);
}

/// The issue numbers of the bugs put first.
async fn choice(pool: &PgPool) -> Vec<i32> {
    sqlx::query_scalar("select b.issue_number from bug_first f join bugs b on b.id = f.bug_id")
        .fetch_all(pool)
        .await
        .unwrap()
}

/// `b42 board`, loaded and drawn.
async fn board(pool: &PgPool) -> String {
    frame_text(&App::new(load_board(pool).await.unwrap()), 80, 20)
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

/// Run the reproduce step of `bug` with a fake container runtime.
async fn start_reproduce(pool: &PgPool, bug: i64) {
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    std::fs::write(repo.path().join("f.txt"), "v1").unwrap();
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-qm", "c1"]);

    let lines = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../b42-runner/tests/fixtures/spike_usage.stream.jsonl"
    ))
    .unwrap();
    let rt = FakeRuntime::with_lines(lines.lines().map(str::to_owned).collect());

    let runs = tempfile::tempdir().unwrap();
    let mut spec = StepSpec::new(Step::Reproduce, bug, "reproduce it");
    spec.mode = RunMode::Headless;
    let req = RunRequest {
        spec,
        repo_url: format!("file://{}", repo.path().display()),
        base_branch: "main".into(),
        merge_branch: None,
        image: "b42-agent:test".into(),
        runs_dir: runs.path().into(),
    };
    let out = run_step(pool, &rt, &FakeToken("t".into()), &ClaudeAgent, &req)
        .await
        .unwrap();
    assert_eq!(out.status, "succeeded");
    assert_eq!(rt.starts(), 1);
}

#[test]
fn f188_a_key_in_the_plan_tab_puts_2_first_as_bug_start_2_does() {
    // Given the Plan tab and recorded bugs #1 and #2
    let runtime = Runtime::new().unwrap();
    let (_db, pool) = runtime.block_on(given(10.0));
    let (other_db, other) = runtime.block_on(given(10.0));
    let mut pane = plan_tab(&runtime, &pool);
    // When the owner selects #2 in the list `bugs` and presses `s`
    select_2_and_press_s(&mut pane);
    // Then #2 is first, as after `b42 bug start 2`
    let home = tempfile::tempdir().unwrap();
    let out = b42(&["bug", "start", "2"], &other_db.url, home.path());
    assert!(out.status.success(), "{out:?}");
    assert_eq!(runtime.block_on(choice(&pool)), [2]);
    assert_eq!(runtime.block_on(choice(&other)), [2]);
    // And the mark is the same.
    let marked = |pool: &PgPool| -> Vec<(i32, bool)> {
        let view = runtime.block_on(load_plan(pool)).unwrap();
        view.bugs.iter().map(|b| (b.issue, b.chosen)).collect()
    };
    assert_eq!(marked(&pool), [(1, false), (2, true)]);
    assert_eq!(marked(&pool), marked(&other));
}

#[test]
fn f188_the_board_names_it_until_it_starts() {
    // Given bug #2 was put first and no run may start yet
    let runtime = Runtime::new().unwrap();
    let (_db, pool) = runtime.block_on(given(90.0));
    select_2_and_press_s(&mut plan_tab(&runtime, &pool));
    runtime.block_on(async {
        // When the owner looks at `b42 board`
        let text = board(&pool).await;
        // Then the board names #2 as first
        assert!(text.contains("first: demo#2, waits for"), "{text}");

        // When the owner lets the step of #2 start
        sqlx::query("delete from plan_usage_readings")
            .execute(&pool)
            .await
            .unwrap();
        seed_usage_reading(&pool, 10.0).await;
        let bug: i64 = sqlx::query_scalar("select id from bugs where issue_number = 2")
            .fetch_one(&pool)
            .await
            .unwrap();
        start_reproduce(&pool, bug).await;

        // Then after the start it no longer does
        let runs: Vec<(i64, String)> = sqlx::query_as("select bug_id, step from step_runs")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(runs, [(bug, "reproduce".to_owned())]);
        let text = board(&pool).await;
        assert!(!text.contains("first:"), "{text}");
    });
}

/// The Accept step's tests: one per scenario of the demo, named with its line. `b42` and its
/// Plan tab run as built; the daemon's passes are its bug and feature loops with the real step
/// runner, with a fake container runtime and fake GitHub.
mod accept {
    use super::common::b42;
    use anyhow::Result;
    use async_trait::async_trait;
    use b42_agent_claude::ClaudeAgent;
    use b42_board::db::{load_board, load_plan};
    use b42_board::model::{App, Key};
    use b42_board::plan::PlanApp;
    use b42_board::plan_render;
    use b42_board::render::frame_text;
    use b42_bug::ports::{StepRequest, StepResult, StepRunner};
    use b42_runner::fake::{FakeRuntime, FakeToken};
    use b42_testdb::{TestSchema, seed_usage_reading};
    use b42_wire::agent::AgentRunner;
    use b42_wire::daemon::BugLoop;
    use b42_wire::features::FeatureLoop;
    use sqlx::PgPool;
    use std::io::{Read, Write};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    /// The repository `demo` with its recorded bugs #1 and #2, and plan usage at `pct` %.
    struct World {
        db: TestSchema,
        pool: PgPool,
        home: tempfile::TempDir,
    }

    async fn world(pct: f64) -> World {
        let db = TestSchema::create("f188a").await;
        let pool = b42_store::connect(&db.url).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
        sqlx::query("insert into repos (name, github) values ('demo', 'o/demo')")
            .execute(&pool)
            .await
            .unwrap();
        for n in [1, 2] {
            sqlx::query(
                "insert into bugs (repo_id, issue_number, title, state) \
                 select id, $1, 'bug ' || $1, 'recorded' from repos",
            )
            .bind(n)
            .execute(&pool)
            .await
            .unwrap();
        }
        seed_usage_reading(&pool, pct).await;
        let home = tempfile::tempdir().unwrap();
        World { db, pool, home }
    }

    impl World {
        /// `b42 <args>`: whether it succeeded, and all it printed.
        fn b42(&self, args: &[&str]) -> (bool, String) {
            let out = b42(args, &self.db.url, self.home.path());
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            (out.status.success(), text)
        }

        /// Every run so far, oldest first: the bug's issue number, the story and the step.
        async fn runs(&self) -> Vec<(Option<i32>, Option<String>, String)> {
            sqlx::query_as(
                "select b.issue_number, s.story_id, s.step from step_runs s \
                 left join bugs b on b.id = s.bug_id order by s.id",
            )
            .fetch_all(&self.pool)
            .await
            .unwrap()
        }

        async fn usage_is_now(&self, pct: f64) {
            sqlx::query("delete from plan_usage_readings")
                .execute(&self.pool)
                .await
                .unwrap();
            seed_usage_reading(&self.pool, pct).await;
        }

        /// A planned feature with one story that is ready to build.
        async fn story_ready(&self) {
            let feature: i64 = sqlx::query_scalar(
                "insert into features (repo_id, issue_number, title, state) \
                 select id, 10, 'a feature', 'planned' from repos returning id",
            )
            .fetch_one(&self.pool)
            .await
            .unwrap();
            sqlx::query(
                "insert into stories (feature_id, story_id, position, title, paths, spec, state) \
                 values ($1, 's1', 0, 'a story', '{src/**}', 'build it', 'ready')",
            )
            .bind(feature)
            .execute(&self.pool)
            .await
            .unwrap();
        }
    }

    fn git(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=a", "-c", "user.email=a@localhost"])
            .args(args)
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    }

    /// The runner of the daemon, on a fake container runtime.
    struct Runs(AgentRunner<FakeRuntime, FakeToken>);

    #[async_trait]
    impl StepRunner for Runs {
        async fn run(&self, req: &StepRequest) -> Result<StepResult> {
            self.0.execute(req).await
        }
    }

    /// The daemon's two lanes.
    struct Daemon {
        bugs: BugLoop,
        features: FeatureLoop,
        containers: FakeRuntime,
        _dir: tempfile::TempDir,
    }

    fn daemon(pool: &PgPool) -> Daemon {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("o/demo.git");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        std::fs::write(repo.join("README.md"), "# demo\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "start"]);

        let mut containers =
            FakeRuntime::with_lines(vec![r#"{"type":"result","subtype":"success"}"#.to_owned()]);
        containers.exit_after_script = true;
        let runner = Arc::new(Runs(AgentRunner {
            pool: pool.clone(),
            runtime: containers.clone(),
            tokens: FakeToken("t".into()),
            agent: Arc::new(ClaudeAgent),
            image: "b42-agent:test".into(),
            runs_dir: dir.path().join("runs"),
            budget_tokens: 1_000_000,
            timeout: Duration::from_secs(30),
            git_base: format!("file://{}", dir.path().display()),
        }));
        let github = Arc::new(b42_bug::fakes::Fake::default());
        github.with(|s| {
            s.files
                .insert("docs/features/10/feature.md".into(), "# F\n".into());
        });
        let design = Arc::new(b42_feature::fakes::FakeDesign::default());
        let bugs = BugLoop::new(
            pool.clone(),
            b42_bug::Lane::new(
                pool.clone(),
                b42_bug::Ports {
                    forge: github.clone(),
                    code: github.clone(),
                    runner: runner.clone(),
                    queue: github.clone(),
                    inbox: github.clone(),
                },
            ),
        );
        let features = FeatureLoop::new(
            pool.clone(),
            b42_feature::FeatureLane::new(
                pool.clone(),
                b42_feature::Ports {
                    forge: github.clone(),
                    code: github.clone(),
                    runner,
                    inbox: design.clone(),
                    host: design,
                    queue: github,
                },
            ),
        );
        Daemon {
            bugs,
            features,
            containers,
            _dir: dir,
        }
    }

    impl Daemon {
        /// One pass of each lane, the features first, so that a story has every chance to
        /// start before the bug. A story's run goes on in a task of its own: give it time.
        async fn pass(&self) {
            for task in self.features.pass().await.unwrap() {
                task.await.unwrap();
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
            for task in self.bugs.pass().await.unwrap() {
                task.await.unwrap();
            }
        }

        /// Passes until `done` holds for the runs.
        async fn passes_until(
            &self,
            world: &World,
            done: impl Fn(&[(Option<i32>, Option<String>, String)]) -> bool,
        ) -> Vec<(Option<i32>, Option<String>, String)> {
            for _ in 0..10 {
                self.pass().await;
                let runs = world.runs().await;
                if done(&runs) {
                    return runs;
                }
            }
            panic!("not reached after 10 passes: {:?}", world.runs().await);
        }
    }

    fn reproduce_of_2() -> (Option<i32>, Option<String>, String) {
        (Some(2), None, "reproduce".to_owned())
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn f188_first_from_the_command_line() {
        // Given recorded bugs #1 and #2, a story ready to build and no run yet
        let world = world(10.0).await;
        world.story_ready().await;
        assert_eq!(world.runs().await, []);
        let daemon = daemon(&world.pool);
        // When the owner runs `b42 bug start 2` and the daemon makes its passes
        let (ok, said) = world.b42(&["bug", "start", "2"]);
        assert!(ok, "{said}");
        // Passes go on until the story has run too: it was ready all along.
        let runs = daemon
            .passes_until(&world, |runs| {
                runs.iter().any(|r| r.1.as_deref() == Some("s1"))
            })
            .await;
        // Then the first run that starts is the reproduce step of bug #2
        assert_eq!(runs[0], reproduce_of_2(), "{runs:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn f188_the_plan_window_still_holds() {
        // Given recorded bugs #1 and #2 and plan usage at 90 %
        let world = world(90.0).await;
        let daemon = daemon(&world.pool);
        // When the owner runs `b42 bug start 2`
        let (ok, said) = world.b42(&["bug", "start", "2"]);
        // Then it says that #2 is first and waits for the plan window, and no run starts
        assert!(ok, "{said}");
        assert!(said.contains("#2 is first"), "{said}");
        assert!(said.contains("waits: the plan window"), "{said}");
        for _ in 0..3 {
            daemon.pass().await;
        }
        assert_eq!(world.runs().await, []);
        assert_eq!(daemon.containers.starts(), 0);
        // And once usage is 10 %, the first run is the reproduce step of bug #2
        world.usage_is_now(10.0).await;
        let runs = daemon.passes_until(&world, |runs| !runs.is_empty()).await;
        assert_eq!(runs[0], reproduce_of_2(), "{runs:?}");
    }

    /// The lines of `b42 board` that speak of a bug put first.
    async fn board_says_first(pool: &PgPool) -> Vec<String> {
        let app = App::new(load_board(pool).await.unwrap());
        frame_text(&app, 80, 30)
            .lines()
            .filter(|line| line.contains("first"))
            .map(str::to_owned)
            .collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn f188_the_board_names_it_until_it_starts() {
        // Given bug #2 was put first and no run may start yet
        let world = world(90.0).await;
        let daemon = daemon(&world.pool);
        let (ok, said) = world.b42(&["bug", "start", "2"]);
        assert!(ok, "{said}");
        daemon.pass().await;
        assert_eq!(world.runs().await, []);
        // When the owner looks at `b42 board`
        let before = board_says_first(&world.pool).await;
        // Then the board names #2 as first
        assert!(before.iter().any(|l| l.contains("#2")), "{before:?}");
        // When the owner lets the step of #2 start
        world.usage_is_now(10.0).await;
        let runs = daemon.passes_until(&world, |runs| !runs.is_empty()).await;
        assert_eq!(runs[0], reproduce_of_2(), "{runs:?}");
        // Then after the start it no longer does
        assert_eq!(board_says_first(&world.pool).await, Vec::<String>::new());
    }

    /// The built `b42`, in a folder above this test binary.
    fn built_b42() -> PathBuf {
        let exe = std::env::current_exe().unwrap();
        exe.ancestors()
            .map(|dir| dir.join("b42"))
            .find(|path| path.is_file())
            .expect("no b42 built: run `cargo build -p b42`")
    }

    /// Wait up to 30 s for `done`.
    async fn wait_for(what: &str, mut done: impl AsyncFnMut() -> bool) {
        let until = Instant::now() + Duration::from_secs(30);
        while !done().await {
            assert!(Instant::now() < until, "no {what} after 30 s");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Run `b42 plan` in a terminal of its own (`script`), type `downs` times `j`, then `s`,
    /// wait until a bug is first, and quit with `q`.
    async fn press_s_in_the_plan_tab(world: &World, downs: usize) {
        let mut pane = Command::new("script")
            .args(["-qec", "stty rows 40 cols 160 && exec \"$B42_BIN\" plan"])
            .arg("/dev/null")
            .env("SHELL", "/bin/sh")
            .env("TERM", "xterm")
            .env("B42_BIN", built_b42())
            .env("B42_DATABASE_URL", &world.db.url)
            .env("B42_DB_KEYCHAIN_ITEM", "bureau42-test-absent")
            .env("B42_HOME", world.home.path())
            .env_remove("B42_CONFIG")
            .env_remove("HERDR_ENV")
            .env_remove("HERDR_PANE_ID")
            .env_remove("HERDR_SOCKET_PATH")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("`script` runs");
        let screen = Arc::new(Mutex::new(Vec::new()));
        let mut out = pane.stdout.take().unwrap();
        let seen = screen.clone();
        std::thread::spawn(move || {
            let mut buf = [0; 4096];
            while let Ok(n @ 1..) = out.read(&mut buf) {
                seen.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        });
        let shows = |word: &str| String::from_utf8_lossy(&screen.lock().unwrap()).contains(word);
        wait_for("list `bugs` in the pane", async || shows("bugs")).await;

        let mut keys = pane.stdin.take().unwrap();
        for key in std::iter::repeat_n(b'j', downs).chain(*b"s") {
            tokio::time::sleep(Duration::from_millis(300)).await;
            keys.write_all(&[key]).unwrap();
            keys.flush().unwrap();
        }
        wait_for("bug put first", async || {
            !chosen(&world.pool).await.is_empty()
        })
        .await;
        keys.write_all(b"q").unwrap();
        keys.flush().unwrap();
        wait_for("end of the pane", async || {
            pane.try_wait().unwrap().is_some()
        })
        .await;
    }

    /// The issue numbers of the bugs put first.
    async fn chosen(pool: &PgPool) -> Vec<i32> {
        sqlx::query_scalar("select b.issue_number from bug_first f join bugs b on b.id = f.bug_id")
            .fetch_all(pool)
            .await
            .unwrap()
    }

    /// What the Plan tab's list `bugs` holds: each bug and whether it is marked as first.
    async fn listed(pool: &PgPool) -> Vec<(i32, bool)> {
        let view = load_plan(pool).await.unwrap();
        view.bugs.iter().map(|b| (b.issue, b.chosen)).collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn f188_a_key_in_the_plan_tab() {
        // Given the Plan tab and recorded bugs #1 and #2
        let tab = world(10.0).await;
        let command = world(10.0).await;
        let mut pane = PlanApp::new(load_plan(&tab.pool).await.unwrap());
        let drawn = plan_render::frame_text(&pane, 160, 40);
        assert!(drawn.contains("bugs"), "{drawn}");
        // How far down #2 stands.
        let mut downs = 0;
        while pane.selected_bug().is_none_or(|b| b.issue != 2) {
            assert!(downs < 5, "`j` does not reach #2:\n{drawn}");
            pane.key(Key::Down);
            downs += 1;
        }
        // When the owner selects #2 in the list `bugs` and presses `s`
        press_s_in_the_plan_tab(&tab, downs).await;
        // Then #2 is first, as after `b42 bug start 2`
        let (ok, said) = command.b42(&["bug", "start", "2"]);
        assert!(ok, "{said}");
        assert_eq!(chosen(&tab.pool).await, [2]);
        assert_eq!(chosen(&tab.pool).await, chosen(&command.pool).await);
        assert_eq!(listed(&tab.pool).await, [(1, false), (2, true)]);
        assert_eq!(listed(&tab.pool).await, listed(&command.pool).await);
    }

    /// Every stored bug, choice, run and Inbox item.
    async fn stored(pool: &PgPool) -> Vec<String> {
        sqlx::query_scalar(
            "select 'bug ' || to_jsonb(b)::text from bugs b \
             union all select 'first ' || to_jsonb(f)::text from bug_first f \
             union all select 'run ' || to_jsonb(s)::text from step_runs s \
             union all select 'item ' || to_jsonb(i)::text from inbox_items i \
             order by 1",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn f188_a_finished_bug_is_refused() {
        // Given bug #1 is done
        let world = world(10.0).await;
        sqlx::query("update bugs set state = 'done' where issue_number = 1")
            .execute(&world.pool)
            .await
            .unwrap();
        let before = stored(&world.pool).await;
        // When the owner runs `b42 bug start 1`
        let (ok, said) = world.b42(&["bug", "start", "1"]);
        // Then it says that #1 is done, and nothing changes
        assert!(!ok, "{said}");
        assert!(said.contains("#1 is done"), "{said}");
        assert_eq!(stored(&world.pool).await, before);
    }
}
