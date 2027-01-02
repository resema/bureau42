//! Acceptance tests of feature #190: Claude and Codex runs in parallel, each with its own limit.
//! One test per scenario of the demo. Each starts the built `b42d` on a schema of its own. What
//! the daemon runs besides `git` is a stand-in: `gh`, `docker`, `security` and `herdr` are shell
//! scripts here, and GitHub's repository is a local bare one. A run "goes on" until the test
//! ends it.

use b42_testdb::{TestSchema, seed_usage_reading};
use sqlx::PgPool;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(40);
const MODEL: &str = "codex-priced";
const FULL: &str = "usage_limit_percent = 1\n";
const ROOM: &str = "usage_limit_percent = 85\n";

const GH: &str = r#"#!/bin/sh
if [ "$1" != api ]; then exit 0; fi
method="$3"
path="$4"
number=""
for a in "$@"; do
    case "$a" in number=*) number="${a#number=}" ;; esac
done
echo "$method $path $number" >> "$FAKE/gh.log"
missing() { echo 'gh: Not Found (HTTP 404)' >&2; exit 1; }
[ "$path" = graphql ] && { cat "$FAKE/issue-$number.json"; exit 0; }
[ "$method" = GET ] || { echo '{}'; exit 0; }
case "$path" in
    *"/issues?labels=bug"*) cat "$FAKE/bugs.json" ;;
    *"/issues?"*) echo '[]' ;;
    */comments*) echo '[]' ;;
    */issues/*) echo '{"state":"open"}' ;;
    *"/pulls?"*) echo '[]' ;;
    */contents/docs/features/20/feature.md*)
        echo '{"content":"IyBGZWF0dXJlCg==","sha":"spec"}' ;;
    *) missing ;;
esac
"#;

/// `docker run` records the run and then lasts until the test releases it.
const DOCKER: &str = r#"#!/bin/sh
wait_for() {
    while [ -d "$FAKE" ] && [ ! -f "$FAKE/release-all" ] && [ ! -f "$FAKE/release-$1" ]; do
        sleep 0.1
    done
}
case "$1" in
run)
    mode=headless name="" home="" image="" program="" session="" previous=""
    for a in "$@"; do
        if [ -n "$image" ] && [ -z "$program" ]; then program="$a"; fi
        case "$previous" in
            --name) name="$a" ;;
            --session-id) session="$a" ;;
        esac
        case "$a" in
            -d) mode=interactive ;;
            *:/home/agent) home="${a%:/home/agent}" ;;
            b42-agent:dev) image="$a" ;;
        esac
        previous="$a"
    done
    echo "$name $program $mode" >> "$FAKE/docker.log"
    if [ "$mode" = interactive ]; then
        mkdir -p "$home/.claude/projects/-work"
        file="$home/.claude/projects/-work/$session.jsonl"
        echo '{"type":"user","message":{"content":"the prompt"}}' >> "$file"
        echo "$file" > "$FAKE/session-$name"
        echo "container-$name"
        exit 0
    fi
    wait_for "$name"
    if [ "$program" = codex ]; then
        echo '{"type":"turn.started"}'
        echo '{"type":"turn.completed","usage":{"input_tokens":150000,"cached_input_tokens":0,"output_tokens":0}}'
    fi
    ;;
attach)
    for a in "$@"; do name="$a"; done
    file=$(cat "$FAKE/session-$name")
    while read -r line; do
        printf '{"type":"user","message":{"content":"%s"}}\n' "$line" >> "$file"
    done
    ;;
inspect) [ -f "$FAKE/release-all" ] && echo false || echo true ;;
kill | stop) for a in "$@"; do name="$a"; done; : > "$FAKE/release-$name" ;;
wait) echo 0 ;;
esac
exit 0
"#;

const SECURITY: &str = "#!/bin/sh\necho stand-in-key\n";

/// One workspace `bureau` with a `runs` tab; panes keep the label and the command given them.
const HERDR: &str = r#"#!/bin/sh
mkdir -p "$FAKE/panes"
case "$1 $2" in
"workspace list")
    echo '{"result":{"workspaces":[{"label":"bureau","workspace_id":"w1"}]}}' ;;
"tab list")
    echo '{"result":{"tabs":[{"tab_id":"t1","label":"runs","workspace_id":"w1"}]}}' ;;
"pane list")
    printf '{"result":{"panes":[{"pane_id":"p0","label":"runs","tab_id":"t1"}'
    for f in "$FAKE"/panes/*; do
        [ -f "$f" ] || continue
        printf ',{"pane_id":"%s","label":"%s","tab_id":"t1"}' "${f##*/}" "$(cat "$f")"
    done
    echo ']}}' ;;
"pane split")
    id="p$$"
    : > "$FAKE/panes/$id"
    echo "{\"result\":{\"pane\":{\"pane_id\":\"$id\"}}}" ;;
"pane rename")
    printf '%s' "$4" > "$FAKE/panes/$3" ;;
"pane run")
    label=$(cat "$FAKE/panes/$3" 2>/dev/null)
    [ -n "$label" ] && printf '%s\n' "$4" > "$FAKE/command-$label"
    echo '{"result":{}}' ;;
*) echo '{"result":{}}' ;;
esac
"#;

/// A registered demo repository `o/demo` and everything the daemon is started with.
struct Demo {
    db: TestSchema,
    pool: PgPool,
    dir: tempfile::TempDir,
    daemon: Option<Child>,
}

impl Drop for Demo {
    fn drop(&mut self) {
        let _ = std::fs::write(self.fake().join("release-all"), "");
        self.stop();
    }
}

fn binary(name: &str) -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    exe.ancestors()
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("no {name} above {exe:?}: run `cargo build -p {name}`"))
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@localhost",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

impl Demo {
    /// The settings file of the demo's preamble, with `settings` on top; Claude's current
    /// reading is `reading` percent.
    async fn new(settings: &str, reading: f64) -> Demo {
        let db = TestSchema::create("f190").await;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        for sub in ["bin", "fake", "home/.config/bureau42", "b42/herdr/herdr"] {
            std::fs::create_dir_all(root.join(sub)).unwrap();
        }
        for (name, script) in [
            ("gh", GH),
            ("docker", DOCKER),
            ("security", SECURITY),
            ("herdr", HERDR),
        ] {
            use std::os::unix::fs::PermissionsExt;
            let path = root.join("bin").join(name);
            std::fs::write(&path, script).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        // The socket bureau42 looks for before it opens panes.
        std::fs::write(root.join("b42/herdr/herdr/herdr.sock"), "").unwrap();
        std::fs::write(root.join("fake/bugs.json"), "[]").unwrap();

        // GitHub's repository: `main`, and the branch of the bug that waits for its fix.
        let seed = root.join("seed");
        let remote = root.join("remotes/o/demo.git");
        std::fs::create_dir_all(&seed).unwrap();
        std::fs::create_dir_all(&remote).unwrap();
        git(&remote, &["init", "--bare", "-q"]);
        git(&seed, &["init", "-q"]);
        std::fs::write(seed.join("README.md"), "# demo\n").unwrap();
        git(&seed, &["add", "-A"]);
        git(&seed, &["commit", "-q", "-m", "baseline"]);
        let url = remote.display().to_string();
        git(
            &seed,
            &["push", "-q", &url, "HEAD:main", "HEAD:refs/heads/bug/1"],
        );
        git(&remote, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        std::fs::write(
            root.join("gitconfig"),
            format!(
                "[url \"file://{}/remotes/\"]\n\tinsteadOf = https://github.com/\n",
                root.display()
            ),
        )
        .unwrap();

        let config = format!(
            "{settings}\n\
             [agent.steps.reproduce]\nagent = \"codex\"\nmodel = \"{MODEL}\"\n\n\
             [agent.steps.test]\nagent = \"codex\"\nmodel = \"{MODEL}\"\n\n\
             [codex_price.\"{MODEL}\"]\ninput = 10.0\ncached_input = 1.0\noutput = 30.0\n"
        );
        std::fs::write(root.join("home/.config/bureau42/config.toml"), config).unwrap();

        let pool = b42_store::connect(&db.url).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
        seed_usage_reading(&pool, reading).await;
        let demo = Demo {
            db,
            pool,
            dir,
            daemon: None,
        };
        let out = demo.b42(&["repo", "add", "demo", "--github", "o/demo"]);
        assert!(out.status.success(), "{out:?}");
        demo
    }

    fn fake(&self) -> PathBuf {
        self.dir.path().join("fake")
    }

    fn config(&self) -> PathBuf {
        self.dir.path().join("home/.config/bureau42/config.toml")
    }

    /// `program` of this build, as the owner runs it on this host.
    fn command(&self, program: &Path) -> Command {
        let root = self.dir.path();
        let path = format!(
            "{}:{}",
            root.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        let mut c = Command::new(program);
        for (key, _) in std::env::vars_os() {
            let key = key.to_string_lossy().into_owned();
            if key.starts_with("B42_") || key.starts_with("HERDR_") {
                c.env_remove(key);
            }
        }
        c.env("PATH", path)
            .env("HOME", root.join("home"))
            .env("GIT_CONFIG_GLOBAL", root.join("gitconfig"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("FAKE", self.fake())
            .env("B42_DATABASE_URL", &self.db.url)
            .env("B42_DB_KEYCHAIN_ITEM", "bureau42-test-absent")
            .env("B42_HOME", root.join("b42"))
            .env("B42_CONFIG", self.config())
            .env("B42_RUNS_DIR", root.join("runs"))
            .env("B42_USAGE_CLAUDE", "claude-is-off-in-this-test");
        c
    }

    fn b42(&self, args: &[&str]) -> Output {
        self.command(&binary("b42")).args(args).output().unwrap()
    }

    /// Start the daemon: its first pass runs at once.
    fn start(&mut self, env: &[(&str, &str)]) {
        let log = File::create(self.dir.path().join("b42d.log")).unwrap();
        let mut c = self.command(&binary("b42d"));
        c.envs(env.iter().copied())
            .stdin(Stdio::null())
            .stdout(log.try_clone().unwrap())
            .stderr(log);
        self.daemon = Some(c.spawn().expect("b42d starts"));
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.daemon.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(name)).unwrap_or_default()
    }

    fn log(&self) -> String {
        self.read("b42d.log")
    }

    async fn state(&self) -> String {
        let runs: Vec<(String, String, String, Option<String>)> =
            sqlx::query_as("select step, agent, status, story_id from step_runs order by id")
                .fetch_all(&self.pool)
                .await
                .unwrap();
        format!(
            "runs: {runs:?}\ncontainers:\n{}\ngh:\n{}\ndaemon log:\n{}",
            self.read("fake/docker.log"),
            self.read("fake/gh.log"),
            self.log()
        )
    }

    /// Wait until `ready` holds, else fail with what the daemon did.
    async fn until(&self, what: &str, ready: impl Fn(&Demo) -> bool) {
        let from = Instant::now();
        while !ready(self) {
            if from.elapsed() > WAIT {
                panic!("not seen within {WAIT:?}: {what}\n{}", self.state().await);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// The runs of `step` so far: agent, status and session id.
    async fn runs(&self, step: &str) -> Vec<(i64, String, String, Option<String>)> {
        sqlx::query_as(
            "select id, agent, status, session_id from step_runs where step = $1 order by id",
        )
        .bind(step)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    /// Wait until a run of `step` goes on in a container that runs `program`; its id.
    async fn started(&self, step: &str, program: &str) -> i64 {
        let from = Instant::now();
        loop {
            let runs = self.runs(step).await;
            if let Some((id, agent, status, _)) = runs.first()
                && let Some(line) = self.container(*id)
            {
                assert_eq!(agent, program, "{step}\n{}", self.state().await);
                assert_eq!(status, "running", "{step}\n{}", self.state().await);
                assert_eq!(
                    line.split(' ').nth(1),
                    Some(program),
                    "{}",
                    self.state().await
                );
                return *id;
            }
            if from.elapsed() > WAIT {
                panic!(
                    "no {step} run started on {program} within {WAIT:?}\n{}",
                    self.state().await
                );
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// The line of the container of run `id`: name, program, mode.
    fn container(&self, id: i64) -> Option<String> {
        let name = format!("b42-run-{id} ");
        self.read("fake/docker.log")
            .lines()
            .find(|l| l.starts_with(&name))
            .map(str::to_owned)
    }

    /// Bug #1 as the bug lane left it after its reproduce step: its next step is fix.
    async fn bug_at_fix(&self) {
        sqlx::query(
            "insert into bugs (repo_id, issue_number, title, body, state, branch, red_sha, \
             failing_tests) select id, 1, 'the first bug', 'it fails', 'red', 'bug/1', $1, \
             '{tests/test_a.py::test_a}' from repos",
        )
        .bind(git(&self.dir.path().join("seed"), &["rev-parse", "HEAD"]))
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// The owner files a bug issue on GitHub.
    fn file_bug(&self, number: i32) {
        let listed = serde_json::json!([{
            "number": number, "title": "another bug", "body": "it fails too",
            "node_id": format!("I_{number}"), "user": {"login": "o"},
        }]);
        let none = serde_json::json!({"pageInfo": {"hasNextPage": false}, "nodes": []});
        let read = serde_json::json!({"data": {"repository": {"issueOrPullRequest": {
            "__typename": "Issue", "title": "another bug", "body": "it fails too",
            "state": "OPEN", "createdAt": "2027-01-01T08:00:00Z", "author": {"login": "o"},
            "labels": {"pageInfo": {"hasNextPage": false}, "nodes": [{"name": "bug"}]},
            "userContentEdits": none, "timelineItems": none,
        }}}});
        std::fs::write(
            self.fake().join(format!("issue-{number}.json")),
            read.to_string(),
        )
        .unwrap();
        std::fs::write(self.fake().join("bugs.json"), listed.to_string()).unwrap();
    }

    /// A feature whose next step is Shape.
    async fn feature_at_shape(&self) {
        sqlx::query(
            "insert into features (repo_id, issue_number, title, body, state, started_at) \
             select id, 10, 'a feature', 'an idea', 'idea', now() from repos",
        )
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// A feature in `building` with the stories `(id, state)`.
    async fn stories(&self, stories: &[(&str, &str)]) {
        let feature: i64 = sqlx::query_scalar(
            "insert into features (repo_id, issue_number, title, body, state, started_at) \
             select id, 20, 'a planned feature', 'stories', 'planned', now() from repos \
             returning id",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap();
        sqlx::query("update features set state = 'building' where id = $1")
            .bind(feature)
            .execute(&self.pool)
            .await
            .unwrap();
        for (position, (id, state)) in stories.iter().enumerate() {
            sqlx::query(
                "insert into stories (feature_id, story_id, position, n, title, paths, spec, \
                 state, branch) values ($1, $2, $3, $3 + 1, $2, '{src/**,tests/**}', \
                 'do it', $4, 'story/20/' || $2)",
            )
            .bind(feature)
            .bind(id)
            .bind(position as i32)
            .bind(state)
            .execute(&self.pool)
            .await
            .unwrap();
        }
    }

    /// The cost pane as `b42 cost` draws it, from the same data.
    async fn cost_pane(&self) -> String {
        let view = b42_board::db::load_cost(&self.pool).await.unwrap();
        b42_board::cost_render::frame_text(&b42_board::cost::CostApp::new(view), 220, 60)
    }

    /// The board as `b42 board` draws it, from the same data.
    async fn board(&self) -> String {
        let view = b42_board::db::load_board(&self.pool).await.unwrap();
        b42_board::render::frame_text(&b42_board::model::App::new(view), 220, 60)
    }
}

// Scenario: Codex starts while Claude's window is full
#[tokio::test]
async fn f190_codex_starts_while_claudes_window_is_full() {
    // Given Claude's window is full, and a bug whose next step is fix
    let mut demo = Demo::new(FULL, 50.0).await;
    demo.bug_at_fix().await;
    demo.start(&[]);
    // The daemon has come to the fix step and found the window full.
    demo.until("the fix step of bug 1 waits", |d| {
        d.log().contains("run waits")
    })
    .await;
    // When a second bug is filed
    demo.file_bug(2);
    // Then its reproduce run starts on Codex, and no fix run starts on Claude
    demo.started("reproduce", "codex").await;
    let issue: i32 = sqlx::query_scalar(
        "select b.issue_number from step_runs r join bugs b on b.id = r.bug_id \
         where r.step = 'reproduce'",
    )
    .fetch_one(&demo.pool)
    .await
    .unwrap();
    assert_eq!(issue, 2);
    assert!(demo.runs("fix").await.is_empty(), "{}", demo.state().await);
    assert!(
        !demo.read("fake/docker.log").contains(" claude "),
        "{}",
        demo.state().await
    );
}

// Scenario: both run at once
#[tokio::test]
async fn f190_both_run_at_once() {
    // Given room in both limits, a bug at reproduce and a feature at Shape
    let mut demo = Demo::new(ROOM, 10.0).await;
    demo.file_bug(2);
    demo.feature_at_shape().await;
    // When the daemon makes its next pass
    demo.start(&[]);
    let codex = demo.started("reproduce", "codex").await;
    let claude = demo.started("shape", "claude").await;
    // Then the cost pane shows a Codex run and a Claude run going on together
    b42_store::settings::enable_file(demo.config());
    let pane = demo.cost_pane().await;
    for (id, step, cli) in [(codex, "reproduce", "codex"), (claude, "shape", "claude")] {
        // The run's row: `run <id>`, the step (cut to the column), the CLI, `running`.
        let number = id.to_string();
        let shown = pane.lines().any(|l| {
            let words: Vec<&str> = l.split_whitespace().collect();
            words.windows(2).any(|w| w == ["run", number.as_str()])
                && words.iter().any(|w| {
                    let w = w.trim_end_matches('…');
                    w.len() >= 5 && step.starts_with(w)
                })
                && words.contains(&cli)
                && words.contains(&"running")
        });
        assert!(shown, "run {id}, {step} on {cli}, running:\n{pane}");
    }
}

// Scenario: Claude stays interactive beside Codex
#[tokio::test]
async fn f190_claude_stays_interactive_beside_codex() {
    // Given `B42_RUN_MODE=interactive`, a bug at reproduce and a feature at Shape
    let mut demo = Demo::new(ROOM, 10.0).await;
    demo.file_bug(2);
    demo.feature_at_shape().await;
    // When the daemon makes its next pass
    demo.start(&[("B42_RUN_MODE", "interactive")]);
    let codex = demo.started("reproduce", "codex").await;
    let claude = demo.started("shape", "claude").await;
    // Then the Shape pane takes typing, and the reproduce run goes on headless
    assert!(
        demo.container(claude).unwrap().ends_with(" interactive"),
        "{}",
        demo.state().await
    );
    let shape_command = format!("fake/command-run-{claude}");
    let reproduce_command = format!("fake/command-run-{codex}");
    demo.until("both run panes", |d| {
        !d.read(&shape_command).is_empty() && !d.read(&reproduce_command).is_empty()
    })
    .await;
    // What the owner types into the Shape pane reaches its session.
    let mut pane = demo
        .command(Path::new("sh"))
        .arg("-c")
        .arg(demo.read(&shape_command).trim())
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    pane.stdin
        .take()
        .unwrap()
        .write_all(b"typed by the owner\n")
        .unwrap();
    assert!(pane.wait().unwrap().success());
    let from = Instant::now();
    loop {
        let typed: Option<String> =
            sqlx::query_scalar("select typed_text from step_runs where id = $1")
                .bind(claude)
                .fetch_one(&demo.pool)
                .await
                .unwrap();
        if typed.as_deref() == Some("typed by the owner") {
            break;
        }
        assert!(
            from.elapsed() < WAIT,
            "typed: {typed:?}\n{}",
            demo.state().await
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let reproduce = demo.runs("reproduce").await;
    let (_, _, status, session) = &reproduce[0];
    assert_eq!(status, "running", "{}", demo.state().await);
    assert_eq!(*session, None, "a headless run has no session");
    assert!(demo.container(codex).unwrap().ends_with(" headless"));
    let follow = demo.read(&reproduce_command);
    assert!(
        follow.trim().ends_with(&format!("step follow {codex}")),
        "{follow}"
    );
}

// Scenario: Codex runs take nothing from Claude's window
#[tokio::test]
async fn f190_codex_runs_take_nothing_from_claudes_window() {
    // Given a Codex run going on, and Claude's window just under its limit
    // (84 % of 85 %: any room set aside for a run in flight would take the last point).
    let mut demo = Demo::new(ROOM, 84.0).await;
    demo.file_bug(2);
    demo.start(&[]);
    let codex = demo.started("reproduce", "codex").await;
    let claude_runs: i64 =
        sqlx::query_scalar("select count(*) from step_runs where agent = 'claude'")
            .fetch_one(&demo.pool)
            .await
            .unwrap();
    assert_eq!(claude_runs, 0, "no Claude run is going on");
    // When a Claude step is due and no Claude run is going on
    demo.feature_at_shape().await;
    // Then the Claude run starts
    demo.started("shape", "claude").await;
    let reproduce = demo.runs("reproduce").await;
    assert_eq!(
        (reproduce[0].0, reproduce[0].2.as_str()),
        (codex, "running")
    );
}

// Scenario: the daily Codex budget is used up
#[tokio::test]
async fn f190_the_daily_codex_budget_is_used_up() {
    // Given `codex_daily_budget_usd = 0` and room in Claude's window
    let settings = format!("{ROOM}codex_daily_budget_usd = 0\n");
    let mut demo = Demo::new(&settings, 10.0).await;
    // When a reproduce step and a Shape step are due
    demo.file_bug(2);
    demo.feature_at_shape().await;
    demo.start(&[]);
    // Then Shape starts, reproduce waits, and the log names the daily Codex budget
    demo.started("shape", "claude").await;
    demo.until("the log names the daily Codex budget", |d| {
        d.log().contains("daily Codex budget")
    })
    .await;
    assert!(
        demo.runs("reproduce").await.is_empty(),
        "{}",
        demo.state().await
    );
    let state: String = sqlx::query_scalar("select state from bugs where issue_number = 2")
        .fetch_one(&demo.pool)
        .await
        .unwrap();
    assert_eq!(state, "recorded", "{}", demo.state().await);
    assert!(
        !demo.log().contains("monthly Codex budget"),
        "{}",
        demo.log()
    );
}

// Scenario: the monthly Codex budget is used up
#[tokio::test]
async fn f190_the_monthly_codex_budget_is_used_up() {
    // Given `codex_monthly_budget_usd = 0` and `codex_daily_budget_usd = 5`
    let settings = format!("{ROOM}codex_monthly_budget_usd = 0\ncodex_daily_budget_usd = 5\n");
    let mut demo = Demo::new(&settings, 10.0).await;
    // When a reproduce step is due
    demo.file_bug(2);
    demo.start(&[]);
    // Then reproduce waits, and the log names the monthly Codex budget
    demo.until("the log names the monthly Codex budget", |d| {
        d.log().contains("monthly Codex budget")
    })
    .await;
    assert!(
        demo.runs("reproduce").await.is_empty(),
        "{}",
        demo.state().await
    );
    let state: String = sqlx::query_scalar("select state from bugs where issue_number = 2")
        .fetch_one(&demo.pool)
        .await
        .unwrap();
    assert_eq!(state, "recorded", "{}", demo.state().await);
}

// Scenario: a waiting bug put first holds no Codex run (needs F188)
#[tokio::test]
async fn f190_a_waiting_bug_put_first_holds_no_codex_run() {
    // Given Claude's window is full, and a bug put first whose next step is fix
    let mut demo = Demo::new(FULL, 50.0).await;
    demo.bug_at_fix().await;
    let out = demo.b42(&["bug", "start", "1"]);
    assert!(out.status.success(), "{out:?}");
    demo.start(&[]);
    demo.until("the fix step of bug 1 waits", |d| {
        d.log().contains("run waits")
    })
    .await;
    // When a second bug is filed
    demo.file_bug(2);
    // Then its reproduce run starts on Codex
    demo.started("reproduce", "codex").await;
    // The first bug is still the one put first: it waited all along.
    let first: Vec<i32> =
        sqlx::query_scalar("select b.issue_number from bug_first f join bugs b on b.id = f.bug_id")
            .fetch_all(&demo.pool)
            .await
            .unwrap();
    assert_eq!(first, [1], "{}", demo.state().await);
    assert!(demo.runs("fix").await.is_empty(), "{}", demo.state().await);
}

// Scenario: waiting stories do not block Codex
#[tokio::test]
async fn f190_waiting_stories_do_not_block_codex() {
    // Given three stories waiting to Build on Claude, its window full, and one ready
    let mut demo = Demo::new(FULL, 50.0).await;
    demo.stories(&[
        ("one", "building"),
        ("two", "building"),
        ("three", "building"),
        ("four", "ready"),
    ])
    .await;
    // When the daemon makes its next pass
    demo.start(&[]);
    // Then the fourth story's Test run starts on Codex
    let id = demo.started("test", "codex").await;
    let story: String = sqlx::query_scalar("select story_id from step_runs where id = $1")
        .bind(id)
        .fetch_one(&demo.pool)
        .await
        .unwrap();
    assert_eq!(story, "four");
    assert!(
        demo.runs("build").await.is_empty(),
        "{}",
        demo.state().await
    );
    let waiting: i64 = sqlx::query_scalar(
        "select count(*) from stories where state = 'building' and green_sha is null",
    )
    .fetch_one(&demo.pool)
    .await
    .unwrap();
    assert_eq!(waiting, 3, "{}", demo.state().await);
}

// Scenario: both limits on screen
#[tokio::test]
async fn f190_both_limits_on_screen() {
    // Given a finished Codex run today and a current reading of Claude's usage
    // (150,000 input tokens at $10 a million are $1.50).
    let settings = format!("{ROOM}codex_monthly_budget_usd = 20\ncodex_daily_budget_usd = 2\n");
    let mut demo = Demo::new(&settings, 42.0).await;
    demo.file_bug(2);
    demo.start(&[]);
    let id = demo.started("reproduce", "codex").await;
    std::fs::write(demo.fake().join(format!("release-b42-run-{id}")), "").unwrap();
    let from = Instant::now();
    while demo.runs("reproduce").await[0].2 == "running" {
        assert!(from.elapsed() < WAIT, "{}", demo.state().await);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // The run left no commit, so the bug lane may have begun a rerun: a run going on is no
    // spend yet, on any of the three.
    demo.stop();
    // When the owner opens the board and the cost pane and runs `b42 cost --line`
    b42_store::settings::enable_file(demo.config());
    let board = demo.board().await;
    let pane = demo.cost_pane().await;
    let out = demo.b42(&["cost", "--line"]);
    assert!(out.status.success(), "{out:?}");
    let line = String::from_utf8_lossy(&out.stdout).into_owned();
    // Then all three show Claude's window and Codex's spend against its budgets
    for (name, shown) in [("board", board), ("cost pane", pane), ("cost line", line)] {
        // The board writes `42%`, the other two `42 %`.
        assert!(
            shown.replace("42 %", "42%").contains("42%"),
            "{name}, Claude's window:\n{shown}"
        );
        assert!(shown.contains("codex"), "{name}:\n{shown}");
        assert!(
            shown.contains("$1.50 of $20.00"),
            "{name}, the month:\n{shown}"
        );
        assert!(
            shown.contains("$1.50 of $2.00"),
            "{name}, the day:\n{shown}"
        );
    }
}
