//! ADR-0065 decision 7 for bugs: the lane fixes a bug's text when it first takes it
//! (arc42 6, "The bug lane takes a text").

mod common;

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use b42_bug::fakes::*;
use b42_bug::ports::*;
use b42_bug::{Lane, Outcome, Ports};
use common::TestDb;
use sqlx::PgPool;
use std::path::Path;
use std::sync::{Arc, Mutex};

const ISSUE: i32 = 7;
const OLD_TITLE: &str = "Zero discount gives -0.00";
const OLD_BODY: &str = "A discount equal to the subtotal prints -0.00.";
/// A mark no lane would write today.
const EARLIER: &str = "2001-01-01 00:00:00+00";

/// What happens while the runner is called.
#[derive(Clone, Copy)]
enum During {
    /// The fake runs its script, or refuses as its `hold_runs` says.
    Fake,
    /// Somebody writes another text and another mark to the row, then the fake runs.
    WriteRow,
    /// The runner fails before it records a run.
    FailClone,
    /// The runner records a run, then fails.
    FailWithRow,
}

struct Runner {
    fake: Arc<Fake>,
    pool: PgPool,
    during: Mutex<During>,
    /// `bugs.text_taken_at` at each call of the runner.
    marks: Mutex<Vec<Option<String>>>,
}

#[async_trait]
impl StepRunner for Runner {
    async fn run(&self, req: &StepRequest) -> Result<StepResult> {
        let mark = mark_of(&self.pool, req.bug_id).await;
        self.marks.lock().unwrap().push(mark);
        let during = *self.during.lock().unwrap();
        match during {
            During::Fake => {}
            During::WriteRow => {
                sqlx::query(
                    "update bugs set title = 'Written during the run', \
                     body = 'Body written during the run.', text_taken_at = $2::timestamptz \
                     where id = $1",
                )
                .bind(req.bug_id)
                .bind(EARLIER)
                .execute(&self.pool)
                .await?;
            }
            During::FailClone => return Err(anyhow!("git clone failed")),
            During::FailWithRow => {
                add_run(&self.pool, req.bug_id, "during").await;
                return Err(anyhow!("the container died"));
            }
        }
        self.fake.run(req).await
    }
}

/// The fake code host, with an adoption that commits while the tick reads the policy: it
/// replaces the copy only while no step has taken the text (ADR-0065 decision 7).
struct Code {
    fake: Arc<Fake>,
    pool: PgPool,
    adopt: Mutex<Option<(&'static str, &'static str)>>,
}

#[async_trait]
impl CodeHost for Code {
    async fn read_file(&self, repo: &RepoRef, git_ref: &str, path: &str) -> Result<Option<String>> {
        let adopt = (path == "bureau42.toml")
            .then(|| self.adopt.lock().unwrap().take())
            .flatten();
        if let Some((title, body)) = adopt {
            sqlx::query(
                "update bugs set title = $1, body = $2 \
                 where state = 'recorded' and text_taken_at is null",
            )
            .bind(title)
            .bind(body)
            .execute(&self.pool)
            .await?;
        }
        self.fake.read_file(repo, git_ref, path).await
    }
    async fn list_dir(&self, repo: &RepoRef, git_ref: &str, dir: &str) -> Result<Vec<String>> {
        self.fake.list_dir(repo, git_ref, dir).await
    }
    async fn push_branch(
        &self,
        repo: &RepoRef,
        dir: &Path,
        branch: &str,
        force: bool,
    ) -> Result<String> {
        self.fake.push_branch(repo, dir, branch, force).await
    }
    async fn pr_files(&self, repo: &RepoRef, pr: i32) -> Result<Vec<String>> {
        self.fake.pr_files(repo, pr).await
    }
    async fn pr_head_sha(&self, repo: &RepoRef, pr: i32) -> Result<String> {
        self.fake.pr_head_sha(repo, pr).await
    }
    async fn main_head(&self, repo: &RepoRef) -> Result<String> {
        self.fake.main_head(repo).await
    }
    async fn ci_status(&self, repo: &RepoRef, sha: &str) -> Result<CiStatus> {
        self.fake.ci_status(repo, sha).await
    }
    async fn ci_tests(&self, repo: &RepoRef, sha: &str) -> Result<Result<Vec<TestCase>, String>> {
        self.fake.ci_tests(repo, sha).await
    }
    async fn test_report(&self, repo: &RepoRef, sha: &str) -> Result<Report> {
        self.fake.test_report(repo, sha).await
    }
    async fn parent_sha(&self, repo: &RepoRef, sha: &str) -> Result<String> {
        self.fake.parent_sha(repo, sha).await
    }
    async fn open_pr(&self, repo: &RepoRef, branch: &str, title: &str, body: &str) -> Result<i32> {
        self.fake.open_pr(repo, branch, title, body).await
    }
    async fn edit_pr_body(&self, repo: &RepoRef, pr: i32, body: &str) -> Result<()> {
        self.fake.edit_pr_body(repo, pr, body).await
    }
    async fn branch_commits(&self, repo: &RepoRef, branch: &str) -> Result<Vec<BranchCommit>> {
        self.fake.branch_commits(repo, branch).await
    }
    async fn pr_merge_sha(&self, repo: &RepoRef, pr: i32) -> Result<Option<String>> {
        self.fake.pr_merge_sha(repo, pr).await
    }
    async fn main_ci_status(&self, repo: &RepoRef, sha: &str) -> Result<CiStatus> {
        self.fake.main_ci_status(repo, sha).await
    }
}

async fn mark_of(pool: &PgPool, id: i64) -> Option<String> {
    sqlx::query_scalar("select text_taken_at::text from bugs where id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn add_run(pool: &PgPool, bug_id: i64, hash: &str) {
    sqlx::query(
        "insert into step_runs (bug_id, step, input_hash, status) \
         values ($1, 'reproduce', $2, 'failed')",
    )
    .bind(bug_id)
    .bind(hash)
    .execute(pool)
    .await
    .unwrap();
}

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    runner: Arc<Runner>,
    code: Arc<Code>,
    lane: Lane,
    /// The one recorded bug.
    id: i64,
}

async fn world() -> World {
    let db = TestDb::migrated().await;
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.issues.push(Issue {
            number: ISSUE,
            title: OLD_TITLE.into(),
            body: OLD_BODY.into(),
        });
        s.config =
            Some("test = \"uv run pytest\"\nnever = [\".github/**\", \"bureau42.toml\"]\n".into());
    });
    let repo_id: i64 = sqlx::query_scalar(
        "insert into repos (name, github) values ('demo', 'resema/bureau42-demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let runner = Arc::new(Runner {
        fake: fake.clone(),
        pool: db.pool.clone(),
        during: Mutex::new(During::Fake),
        marks: Mutex::new(Vec::new()),
    });
    let code = Arc::new(Code {
        fake: fake.clone(),
        pool: db.pool.clone(),
        adopt: Mutex::new(None),
    });
    let lane = Lane::new(
        db.pool.clone(),
        Ports {
            forge: fake.clone(),
            code: code.clone(),
            runner: runner.clone(),
            queue: fake.clone(),
            inbox: fake.clone(),
        },
    );
    lane.intake(repo_id).await.unwrap();
    let id: i64 = sqlx::query_scalar("select id from bugs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    World {
        db,
        fake,
        runner,
        code,
        lane,
        id,
    }
}

impl World {
    fn during(&self, d: During) {
        *self.runner.during.lock().unwrap() = d;
    }

    fn script_repro(&self, s: StepScript) {
        self.fake.with(|f| f.reproduce.push_back(s));
    }

    /// The mark the latest call of the runner saw.
    fn mark_at_run(&self) -> Option<String> {
        let marks = self.runner.marks.lock().unwrap();
        marks.last().expect("the runner was called").clone()
    }

    async fn mark(&self) -> Option<String> {
        mark_of(&self.db.pool, self.id).await
    }

    /// Whether the mark is exactly [`EARLIER`].
    async fn mark_is_earlier(&self) -> bool {
        sqlx::query_scalar(
            "select coalesce(text_taken_at = $2::timestamptz, false) from bugs where id = $1",
        )
        .bind(self.id)
        .bind(EARLIER)
        .fetch_one(&self.db.pool)
        .await
        .unwrap()
    }

    async fn set_mark_earlier(&self) {
        sqlx::query("update bugs set text_taken_at = $2::timestamptz where id = $1")
            .bind(self.id)
            .bind(EARLIER)
            .execute(&self.db.pool)
            .await
            .unwrap();
    }

    /// Title, body and state of the row.
    async fn row(&self) -> (String, String, String) {
        sqlx::query_as("select title, body, state from bugs where id = $1")
            .bind(self.id)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }
}

fn repro() -> StepScript {
    StepScript::ok(vec![commit(
        "Reproduce #7: Zero discount gives -0.00",
        &[(
            "tests/test_model.py",
            &["def test_zero_discount():", "    assert False"],
        )],
    )])
}

#[tokio::test]
async fn a_stored_text_replaced_before_the_prompt_is_built_is_in_the_prompt() {
    let w = world().await;
    sqlx::query("update bugs set title = 'Adopted title', body = 'Adopted body.'")
        .execute(&w.db.pool)
        .await
        .unwrap();
    // And replaced again while the tick is on its way to the prompt.
    *w.code.adopt.lock().unwrap() = Some(("Newest title", "Newest body."));
    w.script_repro(repro());

    assert_eq!(w.lane.tick(w.id).await.unwrap(), Outcome::Advanced);

    // Whatever the row holds is what the step got: a replacement either made it into the
    // prompt, or came after the mark and left the row alone.
    let (title, body, _) = w.row().await;
    w.fake.with(|f| {
        let run = &f.runs[0];
        assert!(run.prompt.contains(&title), "{title}: {}", run.prompt);
        assert!(run.prompt.contains(&body), "{body}: {}", run.prompt);
        assert!(!run.prompt.contains(OLD_BODY), "{}", run.prompt);
        let (_, issue) = run
            .context_pack
            .iter()
            .find(|(n, _)| n == "issue.md")
            .expect("issue.md");
        assert!(issue.contains(&title) && issue.contains(&body), "{issue}");
    });
    assert!(w.mark().await.is_some());
    w.db.drop().await;
}

#[tokio::test]
async fn the_mark_is_set_when_the_runner_is_called() {
    let w = world().await;
    assert_eq!(w.mark().await, None, "intake takes no text");
    w.script_repro(repro());

    assert_eq!(w.lane.tick(w.id).await.unwrap(), Outcome::Advanced);

    assert!(w.mark_at_run().is_some());
    assert_eq!(w.mark().await, w.mark_at_run(), "the save keeps the mark");
    w.db.drop().await;
}

#[tokio::test]
async fn a_text_written_to_the_row_during_the_run_survives_the_save() {
    let w = world().await;
    w.during(During::WriteRow);
    w.script_repro(repro());

    assert_eq!(w.lane.tick(w.id).await.unwrap(), Outcome::Advanced);

    assert!(w.mark_at_run().is_some(), "taken before the run");
    let (title, body, state) = w.row().await;
    assert_eq!(state, "reproducing", "the tick saved the bug");
    assert_eq!(title, "Written during the run");
    assert_eq!(body, "Body written during the run.");
    assert!(w.mark_is_earlier().await, "the save writes no mark");
    w.db.drop().await;
}

#[tokio::test]
async fn a_run_refused_by_a_held_plan_window_clears_the_mark() {
    let w = world().await;
    w.fake
        .with(|f| f.hold_runs = Some("waiting: plan window at 88 %".into()));

    let err = w.lane.tick(w.id).await.unwrap_err();

    assert!(err.downcast_ref::<PlanWindowHeld>().is_some(), "{err:#}");
    assert!(w.mark_at_run().is_some(), "taken before the run");
    assert_eq!(w.mark().await, None);
    let (title, body, state) = w.row().await;
    assert_eq!((title.as_str(), body.as_str()), (OLD_TITLE, OLD_BODY));
    assert_eq!(state, "recorded");

    // The window frees: the next pass takes the text again.
    w.fake.with(|f| f.hold_runs = None);
    w.script_repro(repro());
    assert_eq!(w.lane.tick(w.id).await.unwrap(), Outcome::Advanced);
    assert!(w.mark().await.is_some());
    w.db.drop().await;
}

#[tokio::test]
async fn a_run_refused_by_a_failed_clone_clears_the_mark() {
    let w = world().await;
    // A run of another bug is no run of this one.
    let other: i64 = sqlx::query_scalar(
        "insert into bugs (repo_id, issue_number, title, body, state) \
         select repo_id, 8, 'Other', '', 'recorded' from bugs returning id",
    )
    .fetch_one(&w.db.pool)
    .await
    .unwrap();
    add_run(&w.db.pool, other, "other").await;
    w.during(During::FailClone);

    let err = w.lane.tick(w.id).await.unwrap_err();

    assert!(format!("{err:#}").contains("git clone failed"), "{err:#}");
    assert!(w.mark_at_run().is_some(), "taken before the run");
    assert_eq!(w.mark().await, None);
    assert_eq!(w.row().await.2, "recorded");
    w.db.drop().await;
}

#[tokio::test]
async fn a_run_that_fails_with_a_step_runs_row_keeps_the_mark() {
    let w = world().await;
    w.during(During::FailWithRow);

    let err = w.lane.tick(w.id).await.unwrap_err();

    assert!(format!("{err:#}").contains("the container died"), "{err:#}");
    assert!(w.mark_at_run().is_some(), "taken before the run");
    assert_eq!(w.mark().await, w.mark_at_run());

    // A later refused run does not clear it either: the bug has a run.
    w.set_mark_earlier().await;
    w.during(During::FailClone);
    w.lane.tick(w.id).await.unwrap_err();
    assert!(w.mark_is_earlier().await);
    w.db.drop().await;
}

#[tokio::test]
async fn a_failed_step_keeps_the_mark() {
    let w = world().await;
    w.script_repro(StepScript::failed(
        FailReason::AgentError,
        "the agent gave up",
    ));

    assert_eq!(w.lane.tick(w.id).await.unwrap(), Outcome::Advanced);

    assert_eq!(w.row().await.2, "recorded");
    assert!(w.mark_at_run().is_some(), "taken before the run");
    assert_eq!(w.mark().await, w.mark_at_run());

    // The rerun works on the same text and leaves the mark of the first take.
    w.set_mark_earlier().await;
    w.script_repro(repro());
    assert_eq!(w.lane.tick(w.id).await.unwrap(), Outcome::Advanced);
    assert_eq!(w.row().await.2, "reproducing");
    assert!(w.mark_is_earlier().await);
    w.fake
        .with(|f| assert!(f.runs[1].prompt.contains(OLD_BODY)));
    w.db.drop().await;
}
