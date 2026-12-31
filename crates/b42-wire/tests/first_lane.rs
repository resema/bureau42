//! Story `bug-lane` of F188 (arc42 06 "A bug is put first" and "The chosen bug
//! cannot start"): the lane run of the chosen bug's repository ticks that bug
//! first, and deletes a choice that can never start.

mod common;

use async_trait::async_trait;
use b42_bug::fakes::{Fake, StepScript, ci_green, commit, passing};
use b42_bug::ports::*;
use b42_bug::{Lane, Ports};
use b42_wire::daemon::run_lane;
use common::TestDb;
use std::collections::{HashMap, VecDeque};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const CONFIG: &str = "test = \"uv run pytest\"\n";
/// A `bureau42.toml` that cannot be read.
const UNREADABLE: &str = "test = ";
const ACCEPT_TEST: &str = "tests/acceptance/3/test_export.py::test_two_lines";

/// What the runner does when the step of a bug is asked for.
#[derive(Clone, Copy)]
enum Act {
    /// The plan window holds the run (SYS-38): a wait.
    Held,
    /// An error that is no wait, as when GitHub is down.
    Error,
    /// The run takes place and the agent fails: the lane reruns it once.
    AgentFails,
    /// The run times out: the bug goes to `exception`.
    TimesOut,
    /// The run takes place as the fake scripts it.
    Runs,
}

/// Notes the bug of every step asked for, in order. A bug's acts are used one
/// by one and the last one repeats; a bug without acts waits.
struct Runner {
    fake: Arc<Fake>,
    asked: Mutex<Vec<i64>>,
    acts: Mutex<HashMap<i64, VecDeque<Act>>>,
}

#[async_trait]
impl StepRunner for Runner {
    async fn run(&self, req: &StepRequest) -> anyhow::Result<StepResult> {
        self.asked.lock().unwrap().push(req.bug_id);
        let act = match self.acts.lock().unwrap().get_mut(&req.bug_id) {
            Some(q) if q.len() > 1 => q.pop_front().unwrap(),
            Some(q) => q.front().copied().unwrap_or(Act::Held),
            None => Act::Held,
        };
        let failed = |reason| StepResult {
            status: StepStatus::Failed {
                reason,
                detail: "the run failed".into(),
            },
            repo_dir: "/fake/failed".into(),
            base_sha: String::new(),
            commits: vec![],
            merge_head: None,
        };
        match act {
            Act::Held => Err(PlanWindowHeld("the plan window is full".into()).into()),
            Act::Error => Err(anyhow::anyhow!("GitHub is down")),
            Act::AgentFails => Ok(failed(FailReason::AgentError)),
            Act::TimesOut => Ok(failed(FailReason::Timeout)),
            Act::Runs => self.fake.run(req).await,
        }
    }
}

/// The fake forge, except that intake fails while `down` is set.
struct Forge {
    fake: Arc<Fake>,
    down: AtomicBool,
}

#[async_trait]
impl IssueForge for Forge {
    async fn open_bugs(&self, repo: &RepoRef) -> anyhow::Result<Vec<Issue>> {
        if self.down.load(Ordering::SeqCst) {
            anyhow::bail!("cannot list the issues");
        }
        self.fake.open_bugs(repo).await
    }

    async fn intake_bugs(&self, repo: &RepoRef) -> anyhow::Result<Vec<Issue>> {
        if self.down.load(Ordering::SeqCst) {
            anyhow::bail!("cannot list the issues");
        }
        self.fake.intake_bugs(repo).await
    }

    async fn create_bug(&self, repo: &RepoRef, title: &str, body: &str) -> anyhow::Result<i32> {
        self.fake.create_bug(repo, title, body).await
    }

    async fn comment(&self, repo: &RepoRef, issue: i32, body: &str) -> anyhow::Result<()> {
        self.fake.comment(repo, issue, body).await
    }

    async fn close(&self, repo: &RepoRef, issue: i32, comment: &str) -> anyhow::Result<()> {
        self.fake.close(repo, issue, comment).await
    }
}

struct World {
    db: TestDb,
    repo: i64,
    fake: Arc<Fake>,
    runner: Arc<Runner>,
    forge: Arc<Forge>,
    lane: Lane,
}

async fn world() -> World {
    let db = TestDb::migrated().await;
    let repo = db.repo("r", "o/r").await;
    let fake = Arc::new(Fake::default());
    fake.with(|s| s.config = Some(CONFIG.into()));
    let runner = Arc::new(Runner {
        fake: fake.clone(),
        asked: Mutex::default(),
        acts: Mutex::default(),
    });
    let forge = Arc::new(Forge {
        fake: fake.clone(),
        down: AtomicBool::new(false),
    });
    let lane = Lane::new(
        db.pool.clone(),
        Ports {
            forge: forge.clone(),
            code: fake.clone(),
            runner: runner.clone(),
            queue: fake.clone(),
            inbox: fake.clone(),
        },
    );
    World {
        db,
        repo,
        fake,
        runner,
        forge,
        lane,
    }
}

impl World {
    /// A bug of the repository in `state`, with what that state needs.
    async fn bug(&self, issue: i32, state: &str) -> i64 {
        sqlx::query_scalar(
            "insert into bugs (repo_id, issue_number, title, body, state, branch, base_sha, \
             red_sha) values ($1, $2, 't', 'b', $3, 'bug/' || $2::text, 'base0', 'red0') \
             returning id",
        )
        .bind(self.repo)
        .bind(issue)
        .bind(state)
        .fetch_one(&self.db.pool)
        .await
        .unwrap()
    }

    async fn sql(&self, query: &str, id: i64) {
        sqlx::query(query)
            .bind(id)
            .execute(&self.db.pool)
            .await
            .unwrap();
    }

    async fn choose(&self, id: i64) {
        self.sql("insert into bug_first (bug_id) values ($1)", id)
            .await;
    }

    async fn drop_bug(&self, id: i64) {
        self.sql(
            "update bugs set state = 'exception', detail = 'dropped' where id = $1",
            id,
        )
        .await;
    }

    /// An exception the owner has not answered.
    async fn raise_exception(&self, id: i64) {
        self.sql(
            "update bugs set state = 'exception', detail = 'broken', resume_state = 'recorded', \
             inbox_item_id = 1 where id = $1",
            id,
        )
        .await;
    }

    fn act(&self, id: i64, acts: &[Act]) {
        self.runner
            .acts
            .lock()
            .unwrap()
            .insert(id, acts.iter().copied().collect());
    }

    /// One lane run. Its result is not judged: a failing intake may be reported.
    async fn run(&self) {
        let _ = run_lane(&self.db.pool, &self.lane, self.repo).await;
    }

    fn asked(&self) -> Vec<i64> {
        self.runner.asked.lock().unwrap().clone()
    }

    async fn chosen(&self) -> Option<i64> {
        b42_store::first::read(&self.db.pool)
            .await
            .unwrap()
            .map(|f| f.bug_id)
    }

    async fn state(&self, id: i64) -> String {
        sqlx::query_scalar("select state from bugs where id = $1")
            .bind(id)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }
}

/// The chosen bug's step was asked for first, and the other bug's after it.
fn assert_first(w: &World, chosen: i64, other: i64) {
    let asked = w.asked();
    assert_eq!(asked.first(), Some(&chosen), "not first: {asked:?}");
    assert!(
        asked.contains(&other),
        "the other bug is left out: {asked:?}"
    );
}

#[tokio::test]
async fn the_lane_run_of_its_repository_ticks_the_chosen_bug_first() {
    let w = world().await;
    let one = w.bug(1, "recorded").await;
    let two = w.bug(2, "recorded").await;
    w.choose(two).await;

    // The lane run of another repository leaves the chosen bug alone.
    let other = w.db.repo("other", "o/other").await;
    run_lane(&w.db.pool, &w.lane, other).await.unwrap();
    assert_eq!(w.asked(), Vec::<i64>::new());
    assert_eq!(w.chosen().await, Some(two));

    w.run().await;
    assert_first(&w, two, one);
    w.db.drop().await;
}

#[tokio::test]
async fn the_chosen_bug_is_ticked_first_also_when_intake_fails() {
    let w = world().await;
    w.bug(1, "recorded").await;
    let two = w.bug(2, "recorded").await;
    w.choose(two).await;
    w.forge.down.store(true, Ordering::SeqCst);

    w.run().await;
    let asked = w.asked();
    assert_eq!(asked.first(), Some(&two), "not ticked: {asked:?}");
    assert_eq!(w.chosen().await, Some(two));
    w.db.drop().await;
}

#[tokio::test]
async fn a_wait_keeps_the_choice() {
    for state in ["recorded", "red"] {
        let w = world().await;
        let one = w.bug(1, "recorded").await;
        let two = w.bug(2, state).await;
        w.choose(two).await;

        w.run().await;
        assert_first(&w, two, one);
        assert_eq!(w.chosen().await, Some(two), "{state}");
        w.run().await;
        assert_eq!(w.chosen().await, Some(two), "{state}");
        assert_eq!(w.state(two).await, state);
        w.db.drop().await;
    }
}

#[tokio::test]
async fn a_reproducing_bug_waiting_for_ci_keeps_the_choice() {
    let w = world().await;
    let one = w.bug(1, "recorded").await;
    let two = w.bug(2, "recorded").await;
    w.choose(two).await;
    w.act(two, &[Act::Runs]);
    w.fake.with(|s| {
        s.reproduce.push_back(StepScript::ok(vec![commit(
            "Reproduce #2: t",
            &[(
                "tests/test_model.py",
                &["def test_x():", "    assert False"],
            )],
        )]));
    });

    w.run().await;
    assert_first(&w, two, one);
    assert_eq!(w.state(two).await, "reproducing");
    assert_eq!(w.chosen().await, Some(two));
    w.run().await;
    assert_eq!(w.chosen().await, Some(two));

    // The failing tick is a poll of CI, not one that should start a step.
    w.fake.with(|s| s.config = Some(UNREADABLE.into()));
    w.run().await;
    assert_eq!(w.state(two).await, "reproducing");
    assert_eq!(w.chosen().await, Some(two));
    w.db.drop().await;
}

#[tokio::test]
async fn a_chosen_bug_that_went_back_to_recorded_keeps_the_choice() {
    let w = world().await;
    let one = w.bug(1, "recorded").await;
    let two = w.bug(2, "reproducing").await;
    w.choose(two).await;
    // CI is green on the reproduce commit: the step is run once more.
    w.fake.with(|s| s.ci.insert("red0".into(), ci_green()));

    w.run().await;
    assert_first(&w, two, one);
    assert_eq!(w.state(two).await, "recorded");
    assert_eq!(w.chosen().await, Some(two));
    w.db.drop().await;

    // The same after a run of the agent failed.
    let w = world().await;
    let two = w.bug(2, "recorded").await;
    w.choose(two).await;
    w.act(two, &[Act::AgentFails, Act::Held]);
    w.run().await;
    assert_eq!(w.state(two).await, "recorded");
    assert_eq!(w.chosen().await, Some(two));
    w.db.drop().await;
}

#[tokio::test]
async fn the_choice_of_a_done_bug_is_deleted() {
    // Done before the lane run.
    let w = world().await;
    let two = w.bug(2, "done").await;
    w.choose(two).await;
    w.run().await;
    assert_eq!(w.chosen().await, None);
    w.db.drop().await;

    // Done by the tick that should start its step: its test is green already.
    let w = world().await;
    let two = w.bug(2, "recorded").await;
    w.sql(
        &format!(
            "update bugs set body = '<!-- b42:acceptance feature=3 test={ACCEPT_TEST} -->' \
             where id = $1"
        ),
        two,
    )
    .await;
    w.choose(two).await;
    w.fake.with(|s| {
        s.ci_cases = Some(vec![passing(
            "tests.acceptance.3.test_export",
            "test_two_lines",
        )]);
    });
    w.run().await;
    assert_eq!(w.state(two).await, "done");
    assert_eq!(w.chosen().await, None);
    w.db.drop().await;
}

#[tokio::test]
async fn the_choice_of_a_dropped_bug_is_deleted() {
    let w = world().await;
    let two = w.bug(2, "recorded").await;
    w.choose(two).await;
    w.drop_bug(two).await;
    w.run().await;
    assert_eq!(w.chosen().await, None);
    w.db.drop().await;
}

#[tokio::test]
async fn the_choice_of_a_bug_in_exception_is_deleted() {
    // In exception before the lane run.
    let w = world().await;
    let two = w.bug(2, "recorded").await;
    w.choose(two).await;
    w.raise_exception(two).await;
    w.run().await;
    assert_eq!(w.chosen().await, None);
    w.db.drop().await;

    // In exception through the tick that should start its step.
    let w = world().await;
    let two = w.bug(2, "recorded").await;
    w.choose(two).await;
    w.act(two, &[Act::TimesOut]);
    w.run().await;
    assert_eq!(w.state(two).await, "exception");
    assert_eq!(w.chosen().await, None);
    w.db.drop().await;
}

#[tokio::test]
async fn an_error_that_is_no_wait_deletes_the_choice() {
    for state in ["recorded", "red"] {
        // The run cannot be started.
        let w = world().await;
        let two = w.bug(2, state).await;
        w.choose(two).await;
        w.act(two, &[Act::Error]);
        w.run().await;
        assert_eq!(w.chosen().await, None, "{state}");
        assert_eq!(w.state(two).await, state);
        w.db.drop().await;

        // `bureau42.toml` cannot be read.
        let w = world().await;
        let two = w.bug(2, state).await;
        w.choose(two).await;
        w.fake.with(|s| s.config = Some(UNREADABLE.into()));
        w.run().await;
        assert_eq!(w.chosen().await, None, "{state}");
        w.db.drop().await;
    }
}

/// Set in the child process of the log test: which case it runs.
const LOG_CASE: &str = "B42_FIRST_LOG_CASE";

/// One lane run over a chosen bug that cannot start, for the parent to read
/// the log of.
async fn log_case(case: &str, issue: i32) {
    let w = world().await;
    let id = w.bug(issue, "recorded").await;
    assert_eq!(id, 1, "the parent looks for row id 1");
    w.choose(id).await;
    match case {
        "done" => {
            w.sql("update bugs set state = 'done' where id = $1", id)
                .await
        }
        "dropped" => w.drop_bug(id).await,
        "exception" => w.raise_exception(id).await,
        _ => w.act(id, &[Act::Error]),
    }
    w.run().await;
    assert_eq!(w.chosen().await, None);
    w.db.drop().await;
}

/// The daemon logs to stderr, so each case runs in a process of its own.
#[tokio::test]
async fn a_deleted_choice_is_logged_with_the_bug_and_why() {
    let cases = [
        ("done", 4001, "done"),
        ("dropped", 4002, "dropped"),
        ("exception", 4003, "exception"),
        ("error", 4004, "GitHub is down"),
    ];
    if let Ok(case) = std::env::var(LOG_CASE) {
        let (_, issue, _) = cases.iter().find(|c| c.0 == case).unwrap();
        log_case(&case, *issue).await;
        return;
    }
    for (case, issue, why) in cases {
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                "a_deleted_choice_is_logged_with_the_bug_and_why",
                "--exact",
                "--nocapture",
            ])
            .env(LOG_CASE, case)
            .output()
            .unwrap();
        let log = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{case}: {log}");
        let names = [issue.to_string(), "bug 1".into(), "bug #1".into()];
        assert!(
            log.lines()
                .any(|l| names.iter().any(|n| l.contains(n)) && l.contains(why)),
            "{case}: no line names the bug and why: {log}"
        );
    }
}
