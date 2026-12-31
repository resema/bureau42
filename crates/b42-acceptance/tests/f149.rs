//! Acceptance tests of feature #149, "Plan tab: a roadmap of milestones, features and stories,
//! and planning in it": one test per scenario of its demo, named after it.
//!
//! The tests drive the built `b42` and `b42d` as the owner does. The panes of the Plan tab run
//! in a pseudo terminal (`script`), get real key presses and are read from their screen. GitHub
//! (`gh`), `claude`, `herdr`, `docker` and the Keychain (`security`) are small scripts of the
//! test; git reaches a bare repository on disk instead of github.com. No test touches anything outside its own folder
//! and its own database schema.

use b42_testdb::TestSchema;
use sqlx::PgPool;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a test waits for something that should happen.
const LIMIT: Duration = Duration::from_secs(20);
/// How long a daemon is left running so that its first pass of every loop is over.
const PASS: Duration = Duration::from_secs(4);

const COLS: usize = 200;
const ROWS: usize = 50;

const FAKE_GH: &str = r#"#!/bin/sh
S='@STATE@'
case "$1 $2" in
"label list") echo '[{"name":"feature"}]' ;;
"issue create")
    n=$(($(cat "$S/next") + 1)); echo "$n" >"$S/next"
    shift 2
    while [ $# -gt 1 ]; do
        case "$1" in --title) title=$2 ;; --repo) repo=$2 ;; esac
        shift 2
    done
    printf '{"number":%s,"node_id":"I_%s","title":"%s","body":"","user":{"login":"owner"}}' \
        "$n" "$n" "$title" >"$S/issues/$n"
    echo "https://github.com/$repo/issues/$n" ;;
"api -X")
    case "$4" in
    graphql)
        # The read of one issue: the owner's, never edited or renamed.
        for a; do case "$a" in number=*) n=${a#number=} ;; esac; done
        title=$(sed -n 's/.*"title":"\([^"]*\)".*/\1/p' "$S/issues/$n")
        printf '{"data":{"repository":{"issueOrPullRequest":{"__typename":"Issue","title":"%s","body":"","state":"OPEN","createdAt":"2026-12-20T09:00:00Z","author":{"login":"owner"},"labels":{"pageInfo":{"hasNextPage":false},"nodes":[{"name":"feature"}]},"userContentEdits":{"pageInfo":{"hasNextPage":false},"nodes":[]},"timelineItems":{"pageInfo":{"hasNextPage":false},"nodes":[]}}}}}\n' "$title" ;;
    *'/issues?labels=feature'*)
        printf '['; sep=
        for f in "$S"/issues/*; do
            [ -f "$f" ] || continue
            printf '%s' "$sep"; cat "$f"; sep=,
        done
        echo ']' ;;
    */contents/*)
        file=${4#*/contents/}; file=${file%%\?*}
        if [ -f "$S/files/$file" ]; then
            printf '{"content":"%s"}\n' "$(base64 -w0 "$S/files/$file")"
        else
            echo 'gh: Not Found (HTTP 404)' >&2; exit 1
        fi ;;
    */commits/main) echo '{"sha":"abc123"}' ;;
    */check-runs*) echo '{"check_runs":[]}' ;;
    */pulls/7) echo '{"number":7,"merged":true,"merge_commit_sha":"abc123","state":"closed","head":{"sha":"def456","ref":"feature/30","repo":{"full_name":"owner/demo"}},"base":{"ref":"main","repo":{"full_name":"owner/demo"}}}' ;;
    *) echo '[]' ;;
    esac ;;
*) echo '[]' ;;
esac
"#;

/// `claude` answers the question for the plan usage (nothing used), and else records the
/// arguments it was started with.
const FAKE_CLAUDE: &str = r#"#!/bin/sh
S='@STATE@'
if [ "$2" = /usage ]; then
    day=$(LC_ALL=C date -u -d '+2 days' '+%b %-d')
    printf '{"is_error":false,"result":"Current week (all models): 1%% used · resets %s at 11pm (UTC)"}\n' "$day"
else
    printf '%s\n' "$@" >"$S/claude-args"
fi
"#;

/// `herdr` as far as `b42 up` needs it: it keeps tabs, panes, labels and what was typed into
/// each pane. It runs none of it.
const FAKE_HERDR: &str = r#"#!/bin/sh
S='@STATE@/herdr'
dir="$XDG_CONFIG_HOME/herdr"
next() { n=$(($(cat "$S/n") + 1)); echo "$n" >"$S/n"; echo "$n"; }
new_pane() { p="p$(next)"; echo "$1" >"$S/panes/$p"; echo "$p"; }
case "$1 $2" in
"server ")
    mkdir -p "$dir"; : >"$dir/herdr.sock"
    while [ -e "$dir/herdr.sock" ]; do sleep 0.1; done ;;
"server stop") rm -f "$dir/herdr.sock" ;;
"workspace list")
    if [ -f "$S/ws" ]; then
        echo '{"result":{"workspaces":[{"workspace_id":"w1","label":"bureau"}]}}'
    else
        echo '{"result":{"workspaces":[]}}'
    fi ;;
"workspace create")
    : >"$S/ws"; echo 1 >"$S/tabs/t1"
    p=$(new_pane t1)
    echo "{\"result\":{\"root_pane\":{\"pane_id\":\"$p\"}}}" ;;
"tab create")
    while [ $# -gt 0 ]; do [ "$1" = --label ] && label=$2; shift; done
    t="t$(next)"; echo "$label" >"$S/tabs/$t"
    new_pane "$t" >/dev/null
    echo "{\"result\":{\"tab\":{\"tab_id\":\"$t\"}}}" ;;
"tab list")
    printf '{"result":{"tabs":['; sep=
    for f in "$S"/tabs/*; do
        t=${f##*/}
        printf '%s{"tab_id":"%s","label":"%s","workspace_id":"w1","number":%s}' \
            "$sep" "$t" "$(cat "$f")" "${t#t}"
        sep=,
    done
    echo ']}}' ;;
"tab rename") echo "$4" >"$S/tabs/$3" ;;
"pane list")
    printf '{"result":{"panes":['; sep=
    for f in "$S"/panes/*; do
        p=${f##*/}; label=
        [ -f "$S/labels/$p" ] && label=",\"label\":\"$(cat "$S/labels/$p")\""
        printf '%s{"pane_id":"%s","tab_id":"%s"%s}' "$sep" "$p" "$(cat "$f")" "$label"
        sep=,
    done
    echo ']}}' ;;
"pane split")
    p=$(new_pane "$(cat "$S/panes/$3")")
    echo "{\"result\":{\"pane\":{\"pane_id\":\"$p\"}}}" ;;
"pane rename") echo "$4" >"$S/labels/$3" ;;
"pane run") printf '%s' "$4" >"$S/runs/$3" ;;
"pane close") rm -f "$S/panes/$3" "$S/labels/$3" ;;
"plugin link" | "notification show") ;;
*) exit 1 ;;
esac
"#;

/// The binary `name` of this build, in the profile folder above the test binary.
fn binary(name: &str) -> PathBuf {
    let exe = std::env::current_exe().expect("the path of the test binary");
    exe.ancestors()
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("no {name} above {exe:?}: run `cargo build --workspace`"))
}

fn script_file(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + LIMIT;
    while !done() {
        assert!(Instant::now() < end, "no {what} within {LIMIT:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The owner's machine of one scenario, with one registered repository `owner/demo`.
struct Owner {
    tmp: tempfile::TempDir,
    url: String,
    pool: PgPool,
    // Last, so that it is dropped after the rest.
    _db: TestSchema,
}

impl Owner {
    async fn new() -> Owner {
        let db = TestSchema::create("f149").await;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for dir in [
            "bin",
            "user",
            "runs",
            "state/issues",
            "state/files",
            "state/herdr/tabs",
            "state/herdr/panes",
            "state/herdr/labels",
            "state/herdr/runs",
        ] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        let state = root.join("state").display().to_string();
        std::fs::write(root.join("state/next"), "100").unwrap();
        std::fs::write(root.join("state/herdr/n"), "1").unwrap();
        for (name, script) in [
            ("gh", FAKE_GH),
            ("claude", FAKE_CLAUDE),
            ("herdr", FAKE_HERDR),
            ("docker", "#!/bin/sh\nexit 1\n"),
            ("codex", "#!/bin/sh\nexit 1\n"),
            // The Keychain: a run reads its token there before it is recorded.
            ("security", "#!/bin/sh\necho not-a-token\n"),
        ] {
            script_file(
                &root.join("bin").join(name),
                &script.replace("@STATE@", &state),
            );
        }
        let pool = b42_store::connect(&db.url).await.unwrap();
        let owner = Owner {
            url: db.url.clone(),
            tmp,
            pool,
            _db: db,
        };
        owner.origin();
        owner.ok(&["migrate"]);
        owner.ok(&["repo", "add", "demo", "--github", "owner/demo"]);
        owner
    }

    /// The repository that git finds in place of `https://github.com/owner/demo.git`.
    fn origin(&self) {
        let root = self.tmp.path();
        let git = |args: &[&str]| {
            let out = self
                .env(Command::new("git"))
                .args(args)
                .current_dir(root)
                .output()
                .expect("git runs");
            assert!(out.status.success(), "git {args:?}: {out:?}");
        };
        git(&["init", "-q", "-b", "main", "seed"]);
        git(&[
            "-C",
            "seed",
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "start",
        ]);
        git(&["clone", "-q", "--bare", "seed", "origin.git"]);
        std::fs::write(
            root.join("user/.gitconfig"),
            format!(
                "[url \"file://{}\"]\n\tinsteadOf = https://github.com/owner/demo.git\n",
                root.join("origin.git").display()
            ),
        )
        .unwrap();
    }

    /// The owner's environment on `command`: nothing of the real one that matters.
    fn env(&self, mut command: Command) -> Command {
        let root = self.tmp.path();
        let path = format!(
            "{}:{}",
            root.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        for (key, _) in std::env::vars() {
            if key.starts_with("B42_") && key != "B42_TEST_DATABASE_URL"
                || key.starts_with("HERDR_")
                || key.starts_with("GIT_")
            {
                command.env_remove(key);
            }
        }
        command
            .env("PATH", path)
            .env("HOME", root.join("user"))
            .env("TZ", "UTC")
            .env("TERM", "xterm-256color")
            .env("GIT_ALLOW_PROTOCOL", "file")
            .env("B42_DATABASE_URL", &self.url)
            .env("B42_DB_KEYCHAIN_ITEM", "bureau42-test-absent")
            .env("B42_HOME", root.join("home"))
            .env("B42_RUNS_DIR", root.join("runs"))
            .env("B42_REPO_DIR", root)
            .env("B42_USAGE_CLAUDE", root.join("bin/claude"))
            .env_remove("GH_CONFIG_DIR")
            .env_remove("XDG_CONFIG_HOME");
        command
    }

    fn b42(&self, args: &[&str]) -> Output {
        self.env(Command::new(binary("b42")))
            .args(args)
            .output()
            .expect("b42 runs")
    }

    /// `b42 <args>`, which must succeed; what it printed.
    fn ok(&self, args: &[&str]) -> String {
        let out = self.b42(args);
        assert!(out.status.success(), "b42 {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    async fn run(&self, sql: &str) {
        sqlx::raw_sql(sql).execute(&self.pool).await.unwrap();
    }

    async fn count(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    /// Record feature `issue` as the intake does: it waits in `later`.
    async fn feature(&self, issue: i32, title: &str) {
        let repo = self.count("select id from repos").await;
        b42_feature::store::insert_new(&self.pool, repo, issue, title, "")
            .await
            .unwrap();
    }

    /// Put feature `issue` into `state`, as the lane would have after it started it.
    async fn started(&self, issue: i32, state: &str) {
        self.run(&format!(
            "update features set state = '{state}', started_at = now(), next_rank = null \
             where issue_number = {issue}"
        ))
        .await;
    }

    async fn shape_runs(&self, issue: i32) -> i64 {
        self.count(&format!(
            "select count(*) from step_runs r join features f on f.id = r.feature_id \
             where r.step = 'shape' and f.issue_number = {issue}"
        ))
        .await
    }

    /// The lines of `b42 feature list` as (reference, column).
    fn list(&self) -> Vec<(String, String)> {
        self.ok(&["feature", "list"])
            .lines()
            .map(|line| {
                let fields: Vec<&str> = line.split('\t').collect();
                (fields[1].to_owned(), fields[4].to_owned())
            })
            .collect()
    }

    fn column_of(&self, issue: i32) -> String {
        let reference = format!("demo F{issue}");
        let list = self.list();
        list.iter()
            .find(|(r, _)| *r == reference)
            .unwrap_or_else(|| panic!("no {reference} in {list:?}"))
            .1
            .clone()
    }

    fn daemon(&self) -> Daemon {
        let log = self.tmp.path().join("b42d.log");
        let file = std::fs::File::create(&log).unwrap();
        let child = self
            .env(Command::new(binary("b42d")))
            .stdin(Stdio::null())
            .stdout(file.try_clone().unwrap())
            .stderr(file)
            .spawn()
            .expect("b42d runs");
        let daemon = Daemon(child);
        until("b42d ready", || {
            std::fs::read_to_string(&log).is_ok_and(|l| l.contains("b42d ready"))
        });
        daemon
    }

    /// Run the daemon until Shape has started for feature `issue`.
    async fn daemon_until_shape(&self, issue: i32) -> Daemon {
        let daemon = self.daemon();
        let end = Instant::now() + LIMIT;
        while self.shape_runs(issue).await == 0 {
            assert!(
                Instant::now() < end,
                "no Shape run of F{issue} within {LIMIT:?}; the daemon:\n{}",
                std::fs::read_to_string(self.tmp.path().join("b42d.log")).unwrap_or_default()
            );
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        daemon
    }

    /// Start the daemon `times` times and let each do its first pass of every loop.
    async fn daemon_passes(&self, times: usize) {
        for _ in 0..times {
            let _daemon = self.daemon();
            tokio::time::sleep(PASS).await;
        }
    }

    /// A pane of the Plan tab (`plan` or `plan-selected`) in a terminal of its own.
    fn pane(&self, command: &str) -> Pane {
        let line = format!(
            "stty cols {COLS} rows {ROWS}; exec '{}' {command}",
            binary("b42").display()
        );
        let mut child = self
            .env(Command::new("script"))
            .args(["-q", "-f", "-e", "-c", &line, "/dev/null"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("script runs");
        let bytes: Arc<Mutex<Vec<u8>>> = Arc::default();
        let (mut out, sink) = (child.stdout.take().unwrap(), bytes.clone());
        std::thread::spawn(move || {
            let mut buf = [0; 4096];
            while let Ok(n @ 1..) = out.read(&mut buf) {
                sink.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        });
        let stdin = child.stdin.take().unwrap();
        Pane {
            child,
            stdin,
            bytes,
        }
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        // Ends the fake herdr server, if `b42 up` started one.
        let _ = std::fs::remove_file(self.tmp.path().join("home/herdr/herdr/herdr.sock"));
    }
}

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A running pane: keys go in, the screen comes out.
struct Pane {
    child: Child,
    stdin: ChildStdin,
    bytes: Arc<Mutex<Vec<u8>>>,
}

impl Pane {
    /// The screen now: what the terminal shows after the cursor moves and clears so far.
    fn screen(&self) -> Vec<String> {
        let text = String::from_utf8_lossy(&self.bytes.lock().unwrap()).into_owned();
        let mut grid = vec![vec![' '; COLS]; ROWS];
        let (mut row, mut col) = (0, 0);
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            match c {
                '\x1b' => {
                    if chars.next() != Some('[') {
                        continue;
                    }
                    let mut params = String::new();
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            if c == 'H' {
                                let mut at = params.split(';').map(|p| p.parse().unwrap_or(1));
                                row = at.next().unwrap_or(1usize) - 1;
                                col = at.next().unwrap_or(1usize) - 1;
                            } else if (c == 'J' && params == "2") || (c == 'h' && params == "?1049")
                            {
                                grid = vec![vec![' '; COLS]; ROWS];
                            }
                            break;
                        }
                        params.push(c);
                    }
                }
                '\r' => col = 0,
                '\n' => row += 1,
                c if !c.is_control() => {
                    if row < ROWS && col < COLS {
                        grid[row][col] = c;
                    }
                    col += 1;
                }
                _ => {}
            }
        }
        grid.into_iter().map(|r| r.into_iter().collect()).collect()
    }

    fn wait(&self, what: &str, done: impl Fn(&[String]) -> bool) -> Vec<String> {
        let end = Instant::now() + LIMIT;
        loop {
            let screen = self.screen();
            if done(&screen) {
                return screen;
            }
            assert!(
                Instant::now() < end,
                "no {what} within {LIMIT:?}; the screen:\n{}",
                screen.join("\n")
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn shows(&self, part: &str) -> Vec<String> {
        self.wait(part, |s| s.iter().any(|l| l.contains(part)))
    }

    fn press(&mut self, keys: &str) {
        self.stdin.write_all(keys.as_bytes()).unwrap();
        self.stdin.flush().unwrap();
        // One key at a time, as a person types.
        std::thread::sleep(Duration::from_millis(300));
    }

    /// The first line of `plan-selected`: reference, title, column and milestone.
    fn head_has(&self, part: &str) {
        self.wait(&format!("`{part}` in the first line"), |s| {
            s[0].contains(part)
        });
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        let _ = self.stdin.write_all(b"q");
        let _ = self.stdin.flush();
        std::thread::sleep(Duration::from_millis(200));
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Where the card that shows `card` (`F12 Title`) stands on the roadmap: (row, column).
fn stands(screen: &[String], card: &str) -> (String, &'static str) {
    let at = |line: &str, part: &str| line.find(part).map(|byte| line[..byte].chars().count());
    let columns = ["done", "now", "next", "later"]
        .map(|name| (name, at(&screen[0], name).expect("a column header")));
    let (line, x) = screen
        .iter()
        .enumerate()
        .find_map(|(i, l)| at(l, card).map(|x| (i, x)))
        .unwrap_or_else(|| panic!("no card `{card}`:\n{}", screen.join("\n")));
    let column = columns
        .iter()
        .rev()
        .find(|(_, start)| *start <= x)
        .expect("a card under a column")
        .0;
    // A row begins with the line under its rule; its first column names it.
    let rule = screen[..line]
        .iter()
        .rposition(|l| l.trim_start().starts_with("───"))
        .expect("a rule above the card");
    let row: String = screen[rule + 1].chars().take(columns[0].1).collect();
    (row.trim().to_owned(), column)
}

fn at(row: &str, column: &'static str) -> (String, &'static str) {
    (row.to_owned(), column)
}

#[tokio::test]
async fn the_roadmap() {
    // Given features that are accepted, building, released and parked
    let owner = Owner::new().await;
    owner.ok(&["milestone", "new", "alpha", "alpha is reached"]);
    owner.ok(&["milestone", "new", "beta", "beta is reached"]);
    for (issue, title, milestone) in [
        (11, "Sign in", "M1"),
        (12, "Search", "M2"),
        (13, "Export", "M1"),
        (14, "Themes", "M2"),
    ] {
        owner.feature(issue, title).await;
        owner.ok(&["milestone", "add", milestone, &format!("F{issue}")]);
    }
    owner.started(11, "accepted").await;
    owner.started(12, "building").await;
    owner.ok(&["feature", "release", "F13"]);
    owner.ok(&["feature", "release", "F14"]);
    owner.ok(&["feature", "park", "F14"]);
    // When the owner opens the Plan tab
    let pane = owner.pane("plan");
    let screen = pane.shows("F14 Themes");
    // Then each stands in its milestone's row under done, now, next or later
    assert_eq!(stands(&screen, "F11 Sign in"), at("M1 alpha", "done"));
    assert_eq!(stands(&screen, "F12 Search"), at("M2 beta", "now"));
    assert_eq!(stands(&screen, "F13 Export"), at("M1 alpha", "next"));
    assert_eq!(stands(&screen, "F14 Themes"), at("M2 beta", "later"));
}

#[tokio::test]
async fn a_new_idea_waits() {
    // Given the daemon runs and a repository is registered
    let owner = Owner::new().await;
    let daemon = owner.daemon();
    // When the owner runs `b42 feature "export to CSV"` and waits 3 minutes
    owner.ok(&["feature", "export to CSV"]);
    drop(daemon);
    // Three minutes are six of the daemon's 30 s passes. A test may not take that long, so
    // each pass is the first one of a daemon started anew.
    owner.daemon_passes(6).await;
    // Then the feature is in `later` and no Shape run has started
    assert_eq!(owner.column_of(101), "later");
    assert_eq!(owner.count("select count(*) from step_runs").await, 0);
    // This daemon does start Shape, once the owner releases the feature.
    owner.ok(&["feature", "release", "F101"]);
    let _daemon = owner.daemon_until_shape(101).await;
}

#[tokio::test]
async fn a_new_idea_in_a_milestone() {
    // Given a milestone M1 and one registered repository
    let owner = Owner::new().await;
    owner.ok(&["milestone", "new", "alpha", "alpha is reached"]);
    // When the owner runs `b42 feature "export to PDF" --milestone M1`
    owner.ok(&["feature", "export to PDF", "--milestone", "M1"]);
    // Then the feature stands at once in M1's row under later
    let pane = owner.pane("plan");
    let screen = pane.shows("F101 export to PDF");
    assert_eq!(
        stands(&screen, "F101 export to PDF"),
        at("M1 alpha", "later")
    );
}

#[tokio::test]
async fn release() {
    // Given a parked feature and a free place in `now`
    let owner = Owner::new().await;
    owner.feature(21, "Search").await;
    owner.feature(22, "Export").await;
    owner.started(21, "shaped").await;
    assert_eq!(owner.column_of(22), "later");
    // When the owner selects it and presses `p`
    let mut pane = owner.pane("plan-selected");
    pane.head_has("F21 Search · now");
    pane.press("l");
    pane.head_has("F22 Export · later");
    pane.press("p");
    // Then it goes to `next`, and Shape starts for it by itself
    pane.head_has("F22 Export · next, number 1");
    assert_eq!(owner.column_of(22), "next 1");
    let _daemon = owner.daemon_until_shape(22).await;
    assert_eq!(owner.column_of(22), "now");
}

#[tokio::test]
async fn the_owners_order_not_the_issue_number() {
    // Given two features in `now`, and in `next` F24 before F25
    let owner = Owner::new().await;
    for (issue, title) in [
        (22, "Sign in"),
        (23, "Search"),
        (24, "Export"),
        (25, "Themes"),
    ] {
        owner.feature(issue, title).await;
    }
    owner.started(22, "shaped").await;
    owner.started(23, "shaped").await;
    owner.ok(&["feature", "release", "F24"]);
    owner.ok(&["feature", "release", "F25"]);
    assert_eq!(owner.column_of(24), "next 1");
    assert_eq!(owner.column_of(25), "next 2");
    // When the owner moves F25 earlier with `K` and a place in `now` gets free
    let mut pane = owner.pane("plan-selected");
    pane.head_has("F22 Sign in · now");
    pane.press("l");
    pane.head_has("F24 Export · next, number 1");
    pane.press("j");
    pane.head_has("F25 Themes · next, number 2");
    pane.press("K");
    pane.head_has("F25 Themes · next, number 1");
    owner.started(22, "accepted").await;
    // Then F25 starts and F24 stays in `next`
    drop(owner.daemon_until_shape(25).await);
    owner.daemon_passes(2).await;
    assert_eq!(owner.column_of(25), "now");
    assert_eq!(owner.column_of(24), "next 1");
    assert_eq!(owner.shape_runs(24).await, 0);
}

#[tokio::test]
async fn park() {
    // Given a feature in `next`
    let owner = Owner::new().await;
    owner.feature(31, "Export").await;
    owner.ok(&["feature", "release", "F31"]);
    assert_eq!(owner.column_of(31), "next 1");
    // When the owner runs `b42 feature park` on it
    owner.ok(&["feature", "park", "F31"]);
    // Then the tab shows it in `later`, and it does not start
    let pane = owner.pane("plan");
    let screen = pane.shows("F31 Export");
    assert_eq!(stands(&screen, "F31 Export").1, "later");
    drop(pane);
    owner.daemon_passes(2).await;
    assert_eq!(owner.shape_runs(31).await, 0);
    assert_eq!(owner.column_of(31), "later");
    // There was a free place: released again, it starts.
    owner.ok(&["feature", "release", "F31"]);
    let _daemon = owner.daemon_until_shape(31).await;
}

#[tokio::test]
async fn regroup() {
    // Given a feature in milestone M1
    let owner = Owner::new().await;
    owner.ok(&["milestone", "new", "alpha", "alpha is reached"]);
    owner.ok(&["milestone", "new", "beta", "beta is reached"]);
    owner.feature(41, "Export").await;
    owner.ok(&["milestone", "add", "M1", "F41"]);
    // When the owner presses `m` until the pane says no milestone
    let mut pane = owner.pane("plan-selected");
    pane.head_has("F41 Export · later · M1");
    pane.press("m");
    pane.head_has("F41 Export · later · M2");
    pane.press("m");
    pane.head_has("F41 Export · later · no milestone");
    // Then the feature stands in the row `no milestone`
    let roadmap = owner.pane("plan");
    let screen = roadmap.shows("F41 Export");
    assert_eq!(stands(&screen, "F41 Export"), at("no milestone", "later"));
}

/// The text inside the frame of the window titled `kind`, without the frame.
fn window_text(screen: &[String], kind: &str) -> Option<String> {
    let title = format!("┌ {kind} ");
    let (top, left, right) = screen.iter().enumerate().find_map(|(i, l)| {
        let byte = l.find(&title)?;
        let left = l[..byte].chars().count();
        let right = left + l[byte..].chars().position(|c| c == '┐')?;
        Some((i, left, right))
    })?;
    let inside: Vec<String> = screen[top + 1..]
        .iter()
        .take_while(|l| l.chars().nth(left) != Some('└'))
        .map(|l| {
            let part: String = l.chars().skip(left + 1).take(right - left - 1).collect();
            part.trim().to_owned()
        })
        .collect();
    Some(inside.join("\n"))
}

#[tokio::test]
async fn a_requirements_window() {
    // Given a selected feature with one of four stories shipped
    let owner = Owner::new().await;
    owner.feature(30, "Export").await;
    owner.started(30, "building").await;
    owner.run("update features set pr_number = 7").await;
    for (n, title, state) in [
        (1, "Read the data", "shipped"),
        (2, "Write the file", "building"),
        (3, "Name the columns", "ready"),
        (4, "Say when done", "waiting"),
    ] {
        owner
            .run(&format!(
                "insert into stories (feature_id, story_id, position, n, title, paths, spec, \
                 state, builds) select id, 's{n}', {n} - 1, {n}, '{title}', '{{a}}', 'x', \
                 '{state}', '{{SYS-90}}' from features"
            ))
            .await;
    }
    // The requirements are in the repository; the daemon's requirements pass copies them.
    let files = owner.tmp.path().join("state/files/docs");
    std::fs::create_dir_all(files.join("requirements")).unwrap();
    std::fs::create_dir_all(files.join("features/30")).unwrap();
    std::fs::write(
        files.join("requirements/stakeholder.md"),
        "# Stakeholder\n\n### StR-20 Export of data\n\nThe owner takes the data out as a file.\n",
    )
    .unwrap();
    std::fs::write(
        files.join("requirements/system.md"),
        "# System\n\n### SYS-90 CSV writer\n\nThe system shall write CSV. (StR-20.)\n",
    )
    .unwrap();
    std::fs::write(
        files.join("features/30/feature.md"),
        "# Export\n\nServes: StR-20\nReuses: SYS-90\n",
    )
    .unwrap();
    let gh = b42_gh::Gh::with_bin(owner.tmp.path().join("bin/gh").display().to_string());
    let hub = b42_wire::github::GitHub::new(gh, "https://github.com");
    let repo = b42_bug::ports::RepoRef {
        id: owner.count("select id from repos").await,
        name: "demo".into(),
        github: "owner/demo".into(),
        default_branch: "main".into(),
    };
    b42_feature::requirements::pass(&owner.pool, &hub, &repo)
        .await
        .unwrap();
    let roadmap = owner.pane("plan");
    roadmap.shows("F30 Export");
    let mut selected = owner.pane("plan-selected");
    selected.head_has("F30 Export · now");
    selected.shows("StR-20 Export of data");
    // When the owner opens its stakeholder requirement
    selected.press("\t");
    selected.press("\r");
    // Then the window shows its text, `1 of 4 stories shipped`, links and stories
    let screen = roadmap.shows("┌ stakeholder requirement ");
    let window = window_text(&screen, "stakeholder requirement").expect("the window");
    for part in [
        "StR-20 Export of data",
        "The owner takes the data out as a file.",
        "1 of 4 stories shipped",
        "SYS-90 CSV writer",
        "F30.1 Read the data · shipped",
        "F30.2 Write the file · building",
        "F30.3 Name the columns · ready",
        "F30.4 Say when done · waiting",
    ] {
        assert!(
            window.contains(part),
            "no `{part}` in the window:\n{window}"
        );
    }
}

#[tokio::test]
async fn the_chat_plans() {
    // Given F24 before F25 in `next`, a fake herdr and a fake `claude` on `PATH`
    let owner = Owner::new().await;
    owner.feature(24, "Export").await;
    owner.feature(25, "Themes").await;
    owner.ok(&["feature", "release", "F24"]);
    owner.ok(&["feature", "release", "F25"]);
    assert_eq!(owner.column_of(24), "next 1");
    assert_eq!(owner.column_of(25), "next 2");
    // When `b42 up` builds the Plan tab and `b42 feature earlier F25` is run
    owner.ok(&["up"]);
    owner.ok(&["feature", "earlier", "F25"]);
    // Then `b42 feature list` shows F25 before F24 in `next`
    assert_eq!(
        owner.list(),
        [
            ("demo F25".to_owned(), "next 1".to_owned()),
            ("demo F24".to_owned(), "next 2".to_owned()),
        ]
    );
    // And the command that starts `plan-chat` names the planning commands
    let herdr = owner.tmp.path().join("state/herdr");
    let chat = std::fs::read_dir(herdr.join("labels"))
        .unwrap()
        .flatten()
        .find(|e| std::fs::read_to_string(e.path()).is_ok_and(|label| label.trim() == "plan-chat"))
        .expect("a pane `plan-chat`");
    let command = std::fs::read_to_string(herdr.join("runs").join(chat.file_name()))
        .expect("a command typed into `plan-chat`");
    // Typed into a shell, it starts `claude`, which gets the text.
    let out = owner
        .env(Command::new("sh"))
        .args(["-c", &command])
        .output()
        .unwrap();
    assert!(out.status.success(), "{command}: {out:?}");
    let told = std::fs::read_to_string(owner.tmp.path().join("state/claude-args"))
        .expect("the command starts claude");
    for name in [
        "b42 feature list",
        "b42 feature earlier",
        "b42 feature later",
        "b42 feature park",
        "b42 feature release",
        "b42 feature \"<text>\" --milestone",
        "b42 milestone new",
        "b42 milestone add",
        "b42 milestone move",
        "b42 milestone remove",
    ] {
        assert!(told.contains(name), "no `{name}` in: {told}");
    }
    // And it says to change something only after the owner says yes
    assert!(told.contains("changes something"), "{told}");
    assert!(told.contains("only after the owner says yes"), "{told}");
}
