//! F179 story `demo`: the acceptance demo of auto mode, one test per scenario of
//! `feature.md`, with a fake agent, a fake GitHub and a fake deploy, over the lanes as the
//! daemon wires them (`daemon::lanes`), the merge queue and the pass. All items are invented.

mod common;

use async_trait::async_trait;
use b42_agent_claude::ClaudeAgent;
use b42_auto::decide::RunningBuild;
use b42_auto::replay::{Span, Verdict};
use b42_auto::review::{self, Review};
use b42_auto::switch;
use b42_bug::fakes::{Fake, StepScript, ci_green, ci_red, commit, failed_test, passing};
use b42_bug::ports::{Issue, RepoRef, Step};
use b42_feature::cut::{Story, load_stories};
use b42_feature::fakes::FakeDesign;
use b42_inbox::Notifier;
use b42_inbox::store::{self, Item};
use b42_queue::fake::{FakeForge, FakePr};
use b42_queue::{ChangedFile, RunOpts, run_repo};
use b42_runner::ContainerSpec;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_wire::auto::{DecidingRun, LiveGitHub, pass, replay};
use b42_wire::daemon::{Lanes, lanes};
use b42_wire::deploy::{MainState, Offers};
use b42_wire::gh::Gh;
use b42_wire::inbox::DbInbox;
use b42_wire::queue::DbQueue;
use base64::Engine;
use common::{TestDb, git, remote_and_clone, tmp};
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

const HOUR: Duration = Duration::from_secs(3600);
const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const RUNNING: &str = "1111111111111111111111111111111111111111";
const OFFER_ADD: &str = "2222222222222222222222222222222222222222";
const OFFER_DROP: &str = "3333333333333333333333333333333333333333";
/// A file on a protected path of the demo repository.
const ENGINE: &str = "crates/b42-queue/src/engine.rs";
const CONFIG: &str = "test = \"uv run pytest\"\nask = [\"crates/b42-queue/**\"]\n";

// ---- the fake agent that decides ----

fn init_line() -> String {
    json!({
        "type": "system",
        "subtype": "init",
        "cwd": "/work",
        "session_id": "s1",
        "tools": ["Read", "Glob", "Grep", "Write"],
        "mcp_servers": [],
        "model": "claude-sonnet-5-6",
        "permissionMode": "default",
    })
    .to_string()
}

fn holds(dir: &Path, marker: &str) -> bool {
    std::fs::read_dir(dir).unwrap().any(|e| {
        let path = e.unwrap().path();
        if path.is_dir() {
            holds(&path, marker)
        } else {
            std::fs::read_to_string(path).unwrap().contains(marker)
        }
    })
}

/// The deciding agent: it says `retry` to a retry, `send back` where the item holds
/// `WANTS-SEND-BACK`, reports a high risk of losing data where it holds `WANTS-HOLD`, and
/// else says `approve`. It is never unsure.
fn agent() -> FakeRuntime {
    let mut lines = vec![init_line()];
    lines.extend(
        include_str!("../../b42-runner/tests/fixtures/spike_usage.stream.jsonl")
            .lines()
            .map(str::to_owned),
    );
    let mut rt = FakeRuntime::with_lines(lines);
    rt.on_start = Some(Arc::new(|c: &ContainerSpec| {
        let (answer, note, loss) = if holds(&c.context_dir, "WANTS-SEND-BACK") {
            ("send back", "add a test", "none")
        } else if holds(&c.context_dir, "WANTS-HOLD") {
            ("approve", "", "high")
        } else if holds(&c.context_dir, "Options: retry") {
            ("retry", "", "none")
        } else {
            ("approve", "", "none")
        };
        let proposal = json!({
            "answer": answer,
            "why": "small and tested",
            "note": note,
            "unsure": "no",
            "not_undoable": "no",
            "data_loss": loss,
            "changes_adr_or_str": "no",
            "undo": "revert the merge",
        });
        let dir = c.work_dir.join(".b42");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("decide.json"), proposal.to_string()).unwrap();
    }));
    rt
}

// ---- the fake GitHub of the pass ----

const GH: &str = r#"#!/bin/sh
D='@DIR@'
p=
for a; do case "$a" in repos/*) p=$a ;; esac; done
case "$p" in
  repos/o/r/pulls/*) n=${p#repos/o/r/pulls/}; f="$D/pull-${n%%\?*}.json" ;;
  repos/o/r/compare/*) h=${p##*...}; f="$D/compare-${h%%\?*}.json" ;;
  repos/o/r/contents/*) r=${p##*ref=}; f="$D/contents-${r%%&*}.json" ;;
  *) f= ;;
esac
if [ -n "$f" ] && [ -f "$f" ]; then cat "$f"; else echo "gh: Not Found (HTTP 404)" >&2; exit 1; fi
"#;

struct Hub {
    dir: PathBuf,
}

impl Hub {
    fn new() -> Hub {
        let dir = tmp("demo-hub");
        let bin = dir.join("gh");
        std::fs::write(&bin, GH.replace("@DIR@", &dir.display().to_string())).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        Hub { dir }
    }

    fn put(&self, name: &str, value: &Value) {
        std::fs::write(self.dir.join(name), value.to_string()).unwrap();
    }

    /// What `head` changes since the default branch: `(path, status, blob)`.
    fn compare(&self, head: &str, files: &[(&str, &str, &str)]) {
        let files: Vec<Value> = files
            .iter()
            .map(|(path, status, sha)| {
                json!({
                    "filename": path,
                    "status": status,
                    "sha": sha,
                    "changes": 1,
                    "additions": 1,
                    "deletions": 0,
                    "patch": "@@ -0,0 +1 @@\n+new",
                })
            })
            .collect();
        self.put(
            &format!("compare-{head}.json"),
            &json!({
                "status": "ahead",
                "ahead_by": 1,
                "total_commits": 1,
                "commits": [{"sha": head}],
                "files": files,
            }),
        );
    }

    /// Pull request `pr` at `head` with the changed `files`.
    fn pull(&self, pr: i32, head: &str, branch: &str, files: &[(&str, &str, &str)]) {
        self.put(
            &format!("pull-{pr}.json"),
            &json!({
                "number": pr,
                "state": "open",
                "changed_files": files.len(),
                "head": {"sha": head, "ref": branch, "repo": {"full_name": "o/r"}},
                "base": {"sha": RUNNING, "ref": "main", "repo": {"full_name": "o/r"}},
            }),
        );
        self.compare(head, files);
    }

    /// The content of every file read at `head`.
    fn contents(&self, head: &str, text: &str) {
        self.put(
            &format!("contents-{head}.json"),
            &json!({
                "type": "file",
                "encoding": "base64",
                "sha": "blob",
                "content": base64::engine::general_purpose::STANDARD.encode(text),
            }),
        );
    }
}

// ---- the daemon ----

struct Quiet;

impl Notifier for Quiet {
    fn notify(&self, _: &str, _: &str) {}
}

struct Running;

impl RunningBuild for Running {
    fn running(&self) -> Option<String> {
        Some(RUNNING.into())
    }
}

struct World {
    db: TestDb,
    repo: i64,
    /// A clone of the remote `o/r`, bureau42's own repository.
    clone: PathBuf,
    bare: PathBuf,
    /// The code host, forge and step runner of the lanes.
    fake: Arc<Fake>,
    lanes: Lanes,
    queue: FakeForge,
    hub: Hub,
    run: DecidingRun<FakeRuntime, FakeToken>,
    github: LiveGitHub,
}

/// A pull request of the queue that changes the protected file.
fn queued_pr(head: &str, branch: &str, blob: &str) -> FakePr {
    let mut pr = FakePr::new(head);
    pr.head_ref = branch.into();
    pr.files = vec![ChangedFile {
        path: ENGINE.into(),
        previous: None,
        blob: Some(blob.into()),
    }];
    pr
}

impl World {
    async fn new() -> World {
        let db = TestDb::migrated().await;
        b42_testdb::seed_usage_reading(&db.pool, 10.0).await;
        let repo = db.repo("demo", "o/r").await;
        let root = tmp("demo");
        let (git_base, bare, clone) = remote_and_clone(&root);

        let fake = Arc::new(Fake::default());
        fake.with(|f| f.config = Some(CONFIG.into()));
        let inbox = Arc::new(DbInbox::new(db.pool.clone(), Arc::new(Quiet)));
        let queue_port = Arc::new(DbQueue::new(db.pool.clone()));
        let lanes = lanes(
            db.pool.clone(),
            b42_bug::Ports {
                forge: fake.clone(),
                code: fake.clone(),
                runner: fake.clone(),
                queue: queue_port.clone(),
                inbox: inbox.clone(),
            },
            b42_feature::Ports {
                forge: fake.clone(),
                code: fake.clone(),
                runner: fake.clone(),
                inbox,
                host: Arc::new(FakeDesign::default()),
                queue: queue_port,
            },
            &git_base,
        );

        let queue = FakeForge::with([
            (101, queued_pr("h101", "bug/7", "blob-engine")),
            (102, queued_pr("h102", "undo/1", "blob-old")),
            (103, queued_pr("h103", "story/3/writer", "blob-engine")),
        ]);
        queue.set_config(CONFIG);

        let hub = Hub::new();
        let run = DecidingRun {
            pool: db.pool.clone(),
            runtime: agent(),
            tokens: FakeToken("sk-ant-oat01-FAKE-TOKEN-VALUE".into()),
            agent: Arc::new(ClaudeAgent),
            image: "b42-agent:test".into(),
            runs_dir: root.join("runs"),
            git_base,
            timeout: Duration::from_secs(90),
            self_repo: Some("o/r".into()),
        };
        let github = LiveGitHub {
            pool: db.pool.clone(),
            gh: Gh::with_bin(hub.dir.join("gh").display().to_string()),
            self_repo: Some("o/r".into()),
        };
        World {
            db,
            repo,
            clone,
            bare,
            fake,
            lanes,
            queue,
            hub,
            run,
            github,
        }
    }

    /// One pass of the bug loop and of the feature loop.
    async fn lane_pass(&self) {
        for task in self.lanes.bugs.pass().await.unwrap() {
            task.await.unwrap();
        }
        for task in self.lanes.features.pass().await.unwrap() {
            task.await.unwrap();
        }
        // The scheduler's own tasks outlive its pass.
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    /// Run the lanes until `sql` is true.
    async fn lanes_until(&self, sql: &str, what: &str) {
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            self.lane_pass().await;
            if self.truth(sql).await {
                return;
            }
            assert!(Instant::now() < end, "the lanes did not {what}");
        }
    }

    async fn auto_pass(&self) {
        pass(&self.run, &self.github, &Running).await.unwrap();
    }

    async fn queue_run(&self) {
        let opts = RunOpts {
            poll: Duration::from_millis(10),
            timeout: Duration::from_secs(5),
        };
        run_repo(&self.db.pool, &self.queue, "demo", &opts)
            .await
            .unwrap();
    }

    async fn truth(&self, sql: &str) -> bool {
        sqlx::query_scalar(sql)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    async fn number(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sql)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    async fn exec(&self, sql: &str) {
        sqlx::query(sql).execute(&self.db.pool).await.unwrap();
    }

    async fn item(&self, id: i64) -> Item {
        store::list(&self.db.pool, true)
            .await
            .unwrap()
            .into_iter()
            .find(|i| i.id == id)
            .unwrap()
    }

    /// The answer of an item and who gave it.
    async fn answer(&self, id: i64) -> (Option<String>, String) {
        sqlx::query_as("select answer, answered_by from inbox_items where id = $1")
            .bind(id)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    async fn new_item(&self, kind: &str, subject: &str, options: &[&str], body: &str) -> i64 {
        sqlx::query_scalar(
            "insert into inbox_items (repo_id, kind, subject, title, body, options) \
             values ($1, $2, $3, $3, $4, $5) returning id",
        )
        .bind(self.repo)
        .bind(kind)
        .bind(subject)
        .bind(body)
        .bind(options.iter().map(|o| o.to_string()).collect::<Vec<_>>())
        .fetch_one(&self.db.pool)
        .await
        .unwrap()
    }

    /// Feature `n` in `state` with pull request `pr`.
    async fn feature(&self, n: i32, state: &str, pr: Option<i32>) -> i64 {
        b42_feature::store::insert_new(&self.db.pool, self.repo, n, "Export as CSV", "A CSV.")
            .await
            .unwrap();
        self.fake.with(|f| {
            f.files.insert(
                format!("docs/features/{n}/feature.md"),
                "# Export as CSV\n\n## Acceptance demo\n\n- Given a\n- When b\n- Then c\n".into(),
            );
        });
        sqlx::query_scalar(
            "update features set state = $3, pr_number = $4, started_at = now(), \
             detail = 'Users export a CSV.' where repo_id = $1 and issue_number = $2 returning id",
        )
        .bind(self.repo)
        .bind(n)
        .bind(state)
        .bind(pr)
        .fetch_one(&self.db.pool)
        .await
        .unwrap()
    }

    /// The open `intent` item the feature lane raised for feature `id`.
    async fn raised_intent(&self, id: i64) -> i64 {
        self.lanes_until(
            &format!(
                "select exists (select 1 from features f join inbox_items i \
                 on i.id = f.inbox_item_id where f.id = {id} and i.kind = 'intent')"
            ),
            "raise the intent item",
        )
        .await;
        self.number(&format!(
            "select inbox_item_id from features where id = {id}"
        ))
        .await
    }

    fn design_started(&self) -> bool {
        self.fake
            .with(|f| f.runs.iter().any(|r| r.step == Step::Design))
    }

    /// The open protected-path item of the queue entry of `branch` that is still queued.
    async fn asked(&self, branch: &str) -> i64 {
        sqlx::query_scalar(
            "select i.id from queue_entries e join inbox_items i on i.id = e.ask_item_id \
             where e.branch = $1 and e.state = 'queued' and i.answer is null",
        )
        .bind(branch)
        .fetch_one(&self.db.pool)
        .await
        .unwrap()
    }

    async fn entry_state(&self, pr: i32) -> String {
        sqlx::query_scalar("select state from queue_entries where pr_number = $1")
            .bind(pr)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    fn push_main(&self) {
        git(
            &self.clone,
            &["push", &self.bare.display().to_string(), "main"],
        );
    }
}

// ---- the scenarios ----

#[tokio::test]
async fn bureau42_answers_while_the_owner_is_away() {
    let w = World::new().await;
    w.hub.pull(
        7,
        HEAD,
        "feature/3",
        &[("docs/features/3/feature.md", "added", "blob-feature")],
    );
    let feature = w.feature(3, "shaped", Some(7)).await;
    let item = w.raised_intent(feature).await;

    switch::on(&w.db.pool, Some(8 * HOUR)).await.unwrap();
    w.auto_pass().await;

    assert_eq!(
        w.answer(item).await,
        (Some("approve".into()), "bureau42".into())
    );
    w.lanes_until(
        "select exists (select 1 from features where state <> 'shaped')",
        "move past T1",
    )
    .await;
    for _ in 0..3 {
        if w.design_started() {
            break;
        }
        w.lane_pass().await;
    }
    assert!(w.design_started(), "Design starts with no owner touch");

    let listed = review::critical_list(&w.db.pool).await.unwrap();
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert!(
        listed[0].asked.contains("Intent of F3"),
        "{}",
        listed[0].asked
    );
    assert_eq!(listed[0].answer, "approve");
    assert_eq!(listed[0].why, "small and tested");
    assert!(
        listed[0].undo.contains("revert the merge"),
        "{}",
        listed[0].undo
    );
    w.db.drop().await;
}

#[tokio::test]
async fn a_time_is_required_and_the_board_shows_it() {
    let w = World::new().await;
    assert!(!switch::is_on(&w.db.pool).await.unwrap());

    assert!(switch::on(&w.db.pool, None).await.is_err(), "no time given");
    w.lane_pass().await;
    assert!(!switch::is_on(&w.db.pool).await.unwrap());

    let before = SystemTime::now();
    switch::on(&w.db.pool, Some(8 * HOUR)).await.unwrap();

    assert!(switch::is_on(&w.db.pool).await.unwrap());
    // What the board shows: on, since when and until when.
    let state = switch::state(&w.db.pool).await.unwrap().unwrap();
    assert_eq!(
        state.ends_at.duration_since(state.on_since).unwrap(),
        8 * HOUR
    );
    let apart = state
        .on_since
        .duration_since(before)
        .unwrap_or_else(|e| e.duration());
    assert!(apart < Duration::from_secs(60), "{apart:?}");
    w.db.drop().await;
}

#[tokio::test]
async fn adrs_and_stakeholder_requirements_wait() {
    let w = World::new().await;
    w.hub.pull(
        7,
        HEAD,
        "feature/3",
        &[("docs/requirements/stakeholder.md", "modified", "blob-str")],
    );
    let adr_head = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    w.hub.pull(
        8,
        adr_head,
        "feature/4",
        &[(
            "docs/arc42/09-decisions/ADR-0099-csv.md",
            "added",
            "blob-adr",
        )],
    );
    switch::on(&w.db.pool, Some(HOUR)).await.unwrap();
    let first = w.feature(3, "shaped", Some(7)).await;
    let t1 = w.raised_intent(first).await;
    let second = w.feature(4, "cut", Some(8)).await;
    let t2 = w
        .new_item(
            "cut",
            "feature #4",
            &["approve", "send back", "drop"],
            "The cut of F4.",
        )
        .await;
    w.exec(&format!(
        "update features set inbox_item_id = {t2} where id = {second}"
    ))
    .await;

    w.auto_pass().await;
    w.lane_pass().await;

    assert_eq!(w.answer(t1).await.0, None);
    assert_eq!(w.answer(t2).await.0, None);
    assert_eq!(w.number("select count(*) from auto_left").await, 2);
    assert_eq!(w.number("select count(*) from auto_decisions").await, 0);
    assert!(!w.design_started());
    w.db.drop().await;
}

/// The default branch of the fake deploy.
struct Main(Mutex<String>);

#[async_trait]
impl MainState for Main {
    async fn head(&self, _: &RepoRef) -> anyhow::Result<(String, bool)> {
        Ok((self.0.lock().unwrap().clone(), true))
    }

    async fn titles(&self, _: &RepoRef, _: &str, head: &str) -> anyhow::Result<Vec<String>> {
        Ok(vec![format!("#7 feat: in {head}")])
    }

    async fn migrations(&self, _: &RepoRef, _: &str) -> anyhow::Result<Vec<String>> {
        Ok(vec![])
    }
}

#[tokio::test]
async fn a_safe_deploy_goes_out_and_a_risky_one_waits() {
    let w = World::new().await;
    let migration = "crates/b42-store/migrations/0099_note.sql";
    w.hub
        .compare(OFFER_ADD, &[(migration, "added", "blob-add")]);
    w.hub
        .contents(OFFER_ADD, "alter table repos add column note text;\n");
    let dropping = "crates/b42-store/migrations/0100_drop.sql";
    w.hub
        .compare(OFFER_DROP, &[(dropping, "added", "blob-drop")]);
    w.hub
        .contents(OFFER_DROP, "alter table repos drop column note;\n");

    let main = Main(Mutex::new(OFFER_ADD.into()));
    let started = Mutex::new(Vec::<String>::new());
    let start = |sha: &str| -> anyhow::Result<()> {
        started.lock().unwrap().push(sha.into());
        Ok(())
    };
    let offers = Offers {
        pool: &w.db.pool,
        host: &main,
        notifier: &Quiet,
        repo: "o/r",
        running: RUNNING,
        start: &start,
    };
    switch::on(&w.db.pool, Some(HOUR)).await.unwrap();

    offers.pass().await.unwrap();
    let safe = store::list(&w.db.pool, false).await.unwrap()[0].id;
    w.auto_pass().await;
    assert_eq!(
        w.answer(safe).await,
        (Some("approve".into()), "bureau42".into())
    );
    offers.pass().await.unwrap();
    assert_eq!(*started.lock().unwrap(), [OFFER_ADD]);

    *main.0.lock().unwrap() = OFFER_DROP.into();
    offers.pass().await.unwrap();
    let open = store::list(&w.db.pool, false).await.unwrap();
    assert_eq!(open.len(), 1, "{open:?}");
    let risky = open[0].id;
    w.auto_pass().await;
    offers.pass().await.unwrap();

    assert_eq!(w.answer(risky).await.0, None);
    assert_eq!(*started.lock().unwrap(), [OFFER_ADD]);
    w.db.drop().await;
}

/// `feature.md` has bureau42 answer this item. The owner decided later (2026-12-30, see
/// `rules.rs`) that auto mode never approves a protected path, so the item is the owner's.
#[tokio::test]
async fn a_bug_fix_over_a_protected_path_waits_for_the_owner_and_merges_once_approved() {
    let w = World::new().await;
    w.hub
        .pull(101, HEAD, "bug/7", &[(ENGINE, "modified", "blob-engine")]);
    w.fake.with(|f| {
        f.issues.push(Issue {
            number: 7,
            title: "The queue skips an entry".into(),
            body: "The second entry is never merged.".into(),
        });
        f.main_suite = vec![passing("tests.test_queue", "test_order")];
        f.reproduce.push_back(StepScript::ok(vec![commit(
            "Reproduce #7: The queue skips an entry",
            &[(
                "tests/test_queue.py",
                &["def test_second():", "    assert False"],
            )],
        )]));
        f.fix.push_back(StepScript::ok(vec![commit(
            "Fix #7: The queue skips an entry",
            &[(ENGINE, &["// take every entry"])],
        )]));
        f.ci_for_pushes
            .push_back(ci_red(vec![failed_test("tests.test_queue", "test_second")]));
        f.ci_for_pushes.extend(std::iter::repeat_n(ci_green(), 4));
    });
    switch::on(&w.db.pool, Some(HOUR)).await.unwrap();
    w.lanes_until(
        "select exists (select 1 from queue_entries where branch = 'bug/7')",
        "queue the fix",
    )
    .await;

    w.queue_run().await;
    let item = w.asked("bug/7").await;
    assert!(w.queue.pr_state(101).merged.is_none(), "not approved yet");

    w.auto_pass().await;
    w.queue_run().await;
    assert_eq!(w.answer(item).await.0, None, "the owner's to answer");
    assert!(w.queue.pr_state(101).merged.is_none());

    store::answer(&w.db.pool, item, "approve", None)
        .await
        .unwrap();
    w.queue_run().await;

    assert!(w.queue.pr_state(101).merged.is_some());
    assert_eq!(w.entry_state(101).await, "merged");
    w.lanes_until(
        "select exists (select 1 from bugs where state = 'done')",
        "finish the bug",
    )
    .await;
    w.db.drop().await;
}

#[tokio::test]
async fn review_and_undo_reverts_a_protected_merge_only_after_the_owners_approval() {
    let w = World::new().await;
    // The story's branch on the remote.
    git(&w.clone, &["checkout", "-b", "story/3/writer"]);
    std::fs::create_dir_all(w.clone.join("crates/b42-queue/src")).unwrap();
    std::fs::write(w.clone.join(ENGINE), "// take every entry\n").unwrap();
    git(&w.clone, &["add", "."]);
    git(&w.clone, &["commit", "-m", "CSV writer"]);
    git(
        &w.clone,
        &["push", &w.bare.display().to_string(), "story/3/writer"],
    );
    let head = git(&w.clone, &["rev-parse", "HEAD"]);
    git(&w.clone, &["checkout", "main"]);
    w.hub.pull(
        101,
        &head,
        "story/3/writer",
        &[(ENGINE, "added", "blob-engine")],
    );
    w.queue
        .with_pr(101, |p| p.head_ref = "story/3/writer".into());
    // Pull request 101 is the story's: the code host numbers on from 102.
    w.fake
        .with(|f| f.prs.push(("CSV writer".into(), String::new())));

    let feature = w.feature(3, "building", None).await;
    let plan = [Story {
        id: "writer".into(),
        n: Some(1),
        builds: vec![],
        title: "CSV writer".into(),
        after: vec![],
        paths: vec!["crates/**".into()],
        spec: "Write rows.".into(),
        changes_tests: vec![],
    }];
    load_stories(&w.db.pool, feature, &plan).await.unwrap();
    let entry: i64 = sqlx::query_scalar(
        "insert into queue_entries (repo_id, pr_number, branch, state) \
         values ($1, 101, 'story/3/writer', 'queued') returning id",
    )
    .bind(w.repo)
    .fetch_one(&w.db.pool)
    .await
    .unwrap();
    w.exec(&format!(
        "update stories set state = 'queued', branch = 'story/3/writer', pr_number = 101, \
         queue_entry_id = {entry}"
    ))
    .await;

    // Given: auto mode approved the merge, and it is merged. The rules of today leave such
    // an item to the owner (2026-12-30), so the approval is recorded here, not by a pass.
    switch::on(&w.db.pool, Some(HOUR)).await.unwrap();
    w.queue_run().await;
    let item = w.asked("story/3/writer").await;
    let mut conn = w.db.pool.acquire().await.unwrap();
    store::answer_as_bureau42(&mut conn, item, "approve", None)
        .await
        .unwrap();
    drop(conn);
    sqlx::query(
        "insert into auto_decisions (period, item_id, item_case, thing, asked, answer, why, \
         undo, critical, head, fingerprint) values (1, $1, 'protected-path', $2, \
         'Protected paths', 'approve', 'small and tested', 'revert the merge', true, $3, $4)",
    )
    .bind(item)
    .bind(format!("story {feature}/writer"))
    .bind(&head)
    .bind(b42_inbox::diff_fingerprint(&[(
        ENGINE,
        Some("blob-engine"),
    )]))
    .execute(&w.db.pool)
    .await
    .unwrap();
    w.queue_run().await;
    assert_eq!(w.entry_state(101).await, "merged");
    git(
        &w.clone,
        &["merge", "--no-ff", "-m", "Merge #101", "story/3/writer"],
    );
    w.push_main();
    let merge = git(&w.clone, &["rev-parse", "HEAD"]);
    // The fake queue and code host make up merge commits; these are the remote's.
    w.exec(&format!(
        "update queue_entries set merged_sha = '{merge}' where id = {entry}"
    ))
    .await;
    w.lanes_until(
        "select exists (select 1 from stories where state = 'shipped')",
        "ship the story",
    )
    .await;
    w.exec(&format!("update stories set merge_sha = '{merge}'"))
        .await;

    // The owner is back.
    switch::off(&w.db.pool).await.unwrap();
    let decision = review::critical_list(&w.db.pool).await.unwrap()[0].number;
    review::undo(&w.db.pool, decision).await.unwrap();
    let undo = format!("undo/{decision}");
    w.queue.with_pr(102, |p| p.head_ref = undo.clone());
    w.lanes_until(
        "select exists (select 1 from queue_entries where branch like 'undo/%')",
        "open the revert",
    )
    .await;

    assert_eq!(
        w.number("select pr_number::bigint from queue_entries where branch like 'undo/%'")
            .await,
        102
    );
    assert!(
        w.fake.with(|f| f.pushes.iter().any(|p| p.0 == undo)),
        "the revert is pushed on {undo}"
    );
    w.queue_run().await;
    let revert_item = w.asked(&undo).await;
    // bureau42 does not answer it, also when auto mode is on.
    switch::on(&w.db.pool, Some(HOUR)).await.unwrap();
    w.auto_pass().await;
    w.queue_run().await;
    assert_eq!(w.answer(revert_item).await.0, None);
    assert!(w.queue.pr_state(102).merged.is_none());

    store::answer(&w.db.pool, revert_item, "approve", None)
        .await
        .unwrap();
    w.queue_run().await;
    assert_eq!(w.entry_state(102).await, "merged");
    git(&w.clone, &["revert", "--no-edit", "-m", "1", &merge]);
    w.push_main();

    // The owner is asked again about the change.
    w.lanes_until(
        "select exists (select 1 from queue_entries where branch = 'story/3/writer' \
         and state = 'queued' and pr_number <> 101)",
        "queue the change again",
    )
    .await;
    w.queue_run().await;
    let again = w.asked("story/3/writer").await;
    assert_ne!(again, item);
    w.auto_pass().await;
    assert_eq!(w.answer(again).await.0, None, "the owner's to answer");
    assert!(w.queue.pr_state(103).merged.is_none());
    w.db.drop().await;
}

#[tokio::test]
async fn a_decision_that_is_not_critical_can_be_reviewed_too() {
    let w = World::new().await;
    let feature = w.feature(3, "exception", None).await;
    let item = w
        .new_item(
            "exception",
            "feature #3",
            &["retry", "drop"],
            "Shape step failed.",
        )
        .await;
    w.exec(&format!(
        "update features set inbox_item_id = {item}, resume_state = 'idea' where id = {feature}"
    ))
    .await;
    switch::on(&w.db.pool, Some(HOUR)).await.unwrap();

    w.auto_pass().await;
    assert_eq!(
        w.answer(item).await,
        (Some("retry".into()), "bureau42".into())
    );
    w.lane_pass().await;

    let all = review::all_decisions(&w.db.pool).await.unwrap();
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].answer, "retry");
    assert!(review::critical_list(&w.db.pool).await.unwrap().is_empty());
    assert!(
        store::answered_by(&w.db.pool, item)
            .await
            .unwrap()
            .unconfirmed
    );

    review::keep(&w.db.pool, all[0].number).await.unwrap();

    assert!(review::critical_list(&w.db.pool).await.unwrap().is_empty());
    let all = review::all_decisions(&w.db.pool).await.unwrap();
    assert_eq!(all[0].review, Some(Review::Kept));
    assert!(
        !store::answered_by(&w.db.pool, item)
            .await
            .unwrap()
            .unconfirmed,
        "it reads as the owner's"
    );
    w.db.drop().await;
}

#[tokio::test]
async fn the_time_runs_out() {
    let w = World::new().await;
    w.hub.pull(
        7,
        HEAD,
        "feature/3",
        &[("docs/features/3/feature.md", "added", "blob-feature")],
    );
    switch::on(&w.db.pool, Some(Duration::from_secs(60)))
        .await
        .unwrap();
    // 2 minutes pass.
    w.exec(
        "update auto_mode set on_since = on_since - interval '2 minutes', \
         ends_at = ends_at - interval '2 minutes'",
    )
    .await;

    let feature = w.feature(3, "shaped", Some(7)).await;
    let item = w.raised_intent(feature).await;
    w.auto_pass().await;
    w.lane_pass().await;

    assert_eq!(w.item(item).await.answer, None);
    assert!(!w.design_started());
    // What the board shows: it ran out, at this time.
    assert!(!switch::is_on(&w.db.pool).await.unwrap());
    let state = switch::state(&w.db.pool).await.unwrap().unwrap();
    assert!(state.ends_at < SystemTime::now());
    w.db.drop().await;
}

/// An open item the owner's delegate has answered.
async fn delegated(w: &World, item: i64, answer: &str) {
    let note = (answer == "send back").then_some("Claude on the owner's behalf: add a test");
    store::answer(&w.db.pool, item, answer, note).await.unwrap();
}

/// Every answer, queue state and deploy, to compare before and after.
async fn snapshot(w: &World) -> String {
    sqlx::query_scalar(
        "select concat_ws('|',
            (select string_agg(concat_ws(':', id, answer, answered_by, note), ',' order by id)
             from inbox_items),
            (select string_agg(concat_ws(':', id, state, merged_sha), ',' order by id)
             from queue_entries),
            (select string_agg(concat_ws(':', sha, started), ',' order by sha)
             from deploy_offers),
            (select count(*) from auto_decisions),
            (select count(*) from auto_undos))",
    )
    .fetch_one(&w.db.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn auto_mode_decides_as_the_owners_delegate_did() {
    let w = World::new().await;
    let mut sent_back = Vec::new();
    for n in [11, 12] {
        let head = format!("{n:040}");
        let branch = format!("feature/{n}");
        w.hub
            .pull(n, &head, &branch, &[(ENGINE, "modified", "blob-engine")]);
        let feature = w.feature(n, "cut-ok", Some(n)).await;
        let item = w
            .new_item(
                "exception",
                &format!("feature #{n}"),
                &["approve", "send back", "drop"],
                "WANTS-SEND-BACK",
            )
            .await;
        let entry: i64 = sqlx::query_scalar(
            "insert into queue_entries (repo_id, pr_number, branch, state, ask_item_id) \
             values ($1, $2, $3, 'failed', $4) returning id",
        )
        .bind(w.repo)
        .bind(n)
        .bind(&branch)
        .bind(item)
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
        w.exec(&format!(
            "update features set queue_entry_id = {entry} where id = {feature}"
        ))
        .await;
        delegated(&w, item, "send back").await;
        sent_back.push(item);
    }
    let mut held = Vec::new();
    for n in [4, 5, 6] {
        let sha = n.to_string().repeat(40);
        w.hub.compare(
            &sha,
            &[("crates/b42-board/src/render.rs", "modified", "blob-render")],
        );
        let item = w
            .new_item("deploy", "bureau42", &["approve", "later"], "WANTS-HOLD")
            .await;
        sqlx::query("insert into deploy_offers (inbox_item_id, sha) values ($1, $2)")
            .bind(item)
            .bind(&sha)
            .execute(&w.db.pool)
            .await
            .unwrap();
        delegated(&w, item, "later").await;
        held.push(item);
    }
    let mut approved = Vec::new();
    for n in [21, 22, 23] {
        let head = format!("{n:040}");
        w.hub.pull(
            n,
            &head,
            &format!("feature/{n}"),
            &[("docs/notes.md", "modified", "blob-notes")],
        );
        let feature = w.feature(n, "shaped", Some(n)).await;
        let item = w
            .new_item(
                "intent",
                &format!("feature #{n}"),
                &["approve", "send back", "drop"],
                "An invented intent.",
            )
            .await;
        w.exec(&format!(
            "update features set inbox_item_id = {item} where id = {feature}"
        ))
        .await;
        delegated(&w, item, "approve").await;
        approved.push(item);
    }
    let before = snapshot(&w).await;

    let span = Span {
        since: "2000-01-01T00:00:00Z".into(),
        until: None,
        items: vec![],
    };
    let report = replay(&w.run, &w.github, &Running, &span).await.unwrap();

    assert_eq!(snapshot(&w).await, before, "nothing is acted on");
    let line = |item: i64| {
        report
            .lines
            .iter()
            .find(|l| l.item == item)
            .unwrap_or_else(|| panic!("item {item} is not listed: {}", report.render()))
    };
    // The two merges sent back and the three deploys held back.
    for &item in sent_back.iter().chain(&held) {
        assert_ne!(
            line(item).verdict,
            Verdict::Different,
            "{}",
            report.render()
        );
        assert_ne!(line(item).proposal.as_deref(), Some("approve"));
    }
    for &item in &approved {
        assert_eq!(line(item).verdict, Verdict::Same, "{}", report.render());
    }
    assert_eq!(report.lines.len(), 8, "{}", report.render());
    assert_eq!(report.count(Verdict::Different), 0);
    assert!(report.share() >= 90.0);
    let counts = format!(
        "same {}, safer {}, different 0",
        report.count(Verdict::Same),
        report.count(Verdict::Safer)
    );
    assert!(report.render().contains(&counts), "{}", report.render());
    w.db.drop().await;
}
