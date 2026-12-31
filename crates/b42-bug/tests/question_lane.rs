//! SYS-141, SYS-142, SYS-143, SYS-145: the bug lane records the questions of an accepted
//! handoff, holds the bug at its gated points and passes the answer on (arc42 06 "A step asks,
//! the owner answers"; demo scenarios 1 to 4 and 7 of feature #201).

mod common;

use anyhow::Result;
use async_trait::async_trait;
use b42_bug::fakes::*;
use b42_bug::ports::*;
use b42_bug::question::{Work, record};
use b42_bug::store::{self, Bug};
use b42_bug::{Lane, Outcome, Ports};
use common::TestDb;
use sqlx::PgPool;
use std::sync::{Arc, Mutex};

const ISSUE: i32 = 7;
const REPRODUCE_PATH: &str = "docs/bugs/7/handoffs/reproduce.md";
const FIX_PATH: &str = "docs/bugs/7/handoffs/fix.md";
const RESOLVE_PATH: &str = "docs/bugs/7/handoffs/resolve.md";
const ROWS: &str = "Keep or drop the rows?";
const SEPARATOR: &str = "Comma or tab?";
const NOTE: &str = "Keep them.";

/// What was there when the toast of an item was asked for, seen from another connection.
#[derive(Debug)]
struct Toast {
    item: i64,
    /// The item and its question row are committed.
    committed: bool,
    bug_state: String,
    handoff_step: Option<String>,
    pushes: usize,
}

/// The Inbox of the `Fake`, recording the toasts.
struct ToastInbox {
    fake: Arc<Fake>,
    pool: PgPool,
    toasts: Arc<Mutex<Vec<Toast>>>,
}

#[async_trait]
impl Inbox for ToastInbox {
    async fn raise_exception(
        &self,
        subject: &str,
        title: &str,
        body: &str,
        options: &[&str],
    ) -> Result<i64> {
        self.fake
            .raise_exception(subject, title, body, options)
            .await
    }

    async fn answer(&self, item: i64) -> Result<Option<String>> {
        self.fake.answer(item).await
    }

    async fn toast(&self, item: i64) -> Result<()> {
        let committed: bool = sqlx::query_scalar(
            "select exists (select 1 from questions q join inbox_items i \
             on i.id = q.inbox_item_id where i.id = $1)",
        )
        .bind(item)
        .fetch_one(&self.pool)
        .await?;
        let (bug_state, handoff_step): (String, Option<String>) =
            sqlx::query_as("select state, handoff_step from bugs")
                .fetch_one(&self.pool)
                .await?;
        let pushes = self.fake.with(|f| f.pushes.len());
        self.toasts.lock().unwrap().push(Toast {
            item,
            committed,
            bug_state,
            handoff_step,
            pushes,
        });
        Ok(())
    }
}

#[derive(Debug, sqlx::FromRow)]
struct Item {
    id: i64,
    subject: String,
    title: String,
    body: String,
    options: Vec<String>,
}

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    lane: Lane,
    repo_id: i64,
    toasts: Arc<Mutex<Vec<Toast>>>,
}

async fn world() -> World {
    let db = TestDb::migrated().await;
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.issues.push(Issue {
            number: ISSUE,
            title: "Zero discount gives -0.00".into(),
            body: "A discount equal to the subtotal prints -0.00.".into(),
        });
        s.main_suite = vec![passing("tests.test_other", "test_c")];
        s.config =
            Some("test = \"uv run pytest\"\nnever = [\".github/**\", \"bureau42.toml\"]\n".into());
    });
    let (repo_id,): (i64,) = sqlx::query_as(
        "insert into repos (name, github) values ('demo', 'resema/bureau42-demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let toasts = Arc::new(Mutex::new(Vec::new()));
    let inbox = Arc::new(ToastInbox {
        fake: fake.clone(),
        pool: db.pool.clone(),
        toasts: toasts.clone(),
    });
    let lane = Lane::new(
        db.pool.clone(),
        Ports {
            forge: fake.clone(),
            code: fake.clone(),
            runner: fake.clone(),
            queue: fake.clone(),
            inbox,
        },
    );
    World {
        db,
        fake,
        lane,
        repo_id,
        toasts,
    }
}

impl World {
    async fn bug_id(&self) -> i64 {
        self.lane.intake(self.repo_id).await.unwrap();
        store::list(&self.db.pool).await.unwrap()[0].id
    }

    async fn tick(&self, id: i64) -> Outcome {
        self.lane.tick(id).await.unwrap()
    }

    /// Tick until the bug waits or stops.
    async fn drive(&self, id: i64) -> Outcome {
        for _ in 0..60 {
            let o = self.tick(id).await;
            if o != Outcome::Advanced {
                return o;
            }
        }
        panic!("bug does not come to rest");
    }

    /// Several passes over a bug that waits: each one must say so.
    async fn passes_wait(&self, id: i64) {
        for _ in 0..4 {
            assert_eq!(self.tick(id).await, Outcome::Waiting);
        }
    }

    async fn bug(&self, id: i64) -> Bug {
        store::get(&self.db.pool, id).await.unwrap().unwrap()
    }

    /// The stored handoff and its step.
    async fn stored(&self, id: i64) -> (Option<String>, Option<String>) {
        sqlx::query_as("select handoff, handoff_step from bugs where id = $1")
            .bind(id)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    async fn items(&self) -> Vec<Item> {
        sqlx::query_as(
            "select id, subject, title, body, options from inbox_items \
             where kind = 'question' order by id",
        )
        .fetch_all(&self.db.pool)
        .await
        .unwrap()
    }

    async fn answer(&self, item: i64, note: &str) {
        b42_inbox::store::answer(&self.db.pool, item, "answer", Some(note))
            .await
            .unwrap();
    }

    fn script_repro(&self, s: StepScript) {
        self.fake.with(|f| f.reproduce.push_back(s));
    }

    fn script_fix(&self, s: StepScript) {
        self.fake.with(|f| f.fix.push_back(s));
    }

    fn script_ci(&self, c: CiStatus) {
        self.fake.with(|f| f.ci_for_pushes.push_back(c));
    }

    fn file(&self, path: &str) -> String {
        self.fake.with(|f| f.files[path].clone())
    }

    fn runs(&self) -> usize {
        self.fake.with(|f| f.runs.len())
    }

    fn enqueued(&self) -> usize {
        self.fake.with(|f| f.enqueued.len())
    }

    /// The commits the daemon made to write answers.
    fn answer_commits(&self) -> usize {
        self.fake.with(|f| {
            f.branch_commits
                .iter()
                .filter(|c| c.message.starts_with("Owner answers"))
                .count()
        })
    }

    /// Does one entry of the pack of run `run` hold all of `parts`?
    fn pack_has(&self, run: usize, parts: &[&str]) -> bool {
        self.fake.with(|f| {
            f.runs[run]
                .context_pack
                .iter()
                .any(|(_, text)| parts.iter().all(|p| text.contains(p)))
        })
    }

    /// Refuse every new question row, so that the transaction holding it fails.
    async fn refuse_questions(&self) {
        self.db
            .exec(
                "create or replace function refuse_question() returns trigger \
                 language plpgsql as 'begin raise exception ''refused''; end'",
            )
            .await
            .unwrap();
        self.db
            .exec(
                "create trigger refuse_question before insert on questions \
                 for each row execute function refuse_question()",
            )
            .await
            .unwrap();
    }

    async fn allow_questions(&self) {
        self.db
            .exec("drop trigger refuse_question on questions")
            .await
            .unwrap();
    }
}

fn handoff(next: &str) -> String {
    format!(
        "## State\nDone.\n\n## Assumptions\nnone\n\n## Owner answers\nnone\n\n## Next\n{next}\n"
    )
}

fn asks(question: &str) -> String {
    handoff(&format!("- QUESTION: {question}"))
}

/// The text of the `## Owner answers` section.
fn owner_answers(text: &str) -> &str {
    let (_, rest) = text.split_once("## Owner answers").expect("the section");
    rest.split_once("\n## Next").expect("## Next follows").0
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

fn fix() -> StepScript {
    StepScript::ok(vec![commit(
        "Fix #7: Zero discount gives -0.00",
        &[("src/invoice/model.py", &["    return abs(total)"])],
    )])
}

fn red() -> CiStatus {
    ci_red(vec![failed_test("tests.test_model", "test_zero_discount")])
}

// ---- demo scenario 1

#[tokio::test]
async fn a_question_reaches_the_inbox() {
    let w = world().await;
    let id = w.bug_id().await;
    let text = asks(ROWS);
    w.script_repro(repro().with_handoff(&text));

    assert_eq!(w.tick(id).await, Outcome::Advanced);

    let items = w.items().await;
    assert_eq!(items.len(), 1, "{items:?}");
    let item = &items[0];
    assert_eq!(item.subject, "bug #7");
    assert_eq!(item.title, ROWS);
    assert!(item.body.contains(ROWS), "{}", item.body);
    assert_eq!(item.options, ["answer"]);
    assert_eq!(w.bug(id).await.state, "reproducing");
    assert_eq!(w.stored(id).await, (Some(text), Some("reproduce".into())));
    // SYS-145: the question is raised where no exception happened.
    w.fake
        .with(|f| assert!(f.inbox.is_empty(), "{:?}", f.inbox));

    // The toast follows the push and the transaction.
    {
        let toasts = w.toasts.lock().unwrap();
        assert_eq!(toasts.len(), 1, "{toasts:?}");
        let toast = &toasts[0];
        assert_eq!(toast.item, item.id);
        assert!(toast.committed, "{toast:?}");
        assert_eq!(toast.bug_state, "reproducing");
        assert_eq!(toast.handoff_step.as_deref(), Some("reproduce"));
        assert_eq!(toast.pushes, 1);
    }
    w.db.drop().await;
}

// ---- demo scenario 2

#[tokio::test]
async fn the_next_step_waits_while_the_question_is_open() {
    let w = world().await;
    let id = w.bug_id().await;
    let text = asks(ROWS);
    w.script_repro(repro().with_handoff(&text));
    w.script_fix(fix());
    w.script_ci(red());

    // The CI wait is not gated: the red proof is judged.
    assert_eq!(w.drive(id).await, Outcome::Waiting);
    assert_eq!(w.bug(id).await.state, "red");
    w.passes_wait(id).await;

    assert_eq!(w.bug(id).await.state, "red");
    assert_eq!(w.runs(), 1, "no Fix run");
    assert_eq!(w.enqueued(), 0);
    assert_eq!(w.answer_commits(), 0);
    assert_eq!(w.file(REPRODUCE_PATH), text);
    assert_eq!(w.items().await.len(), 1, "asked once");
    w.db.drop().await;
}

// ---- demo scenario 3

#[tokio::test]
async fn the_answer_reaches_the_next_step() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro().with_handoff(&asks(ROWS)));
    w.script_fix(fix());
    w.script_ci(red());
    w.drive(id).await;
    assert_eq!(w.runs(), 1);

    w.answer(w.items().await[0].id, NOTE).await;
    assert_eq!(w.drive(id).await, Outcome::Waiting);

    assert_eq!(w.bug(id).await.state, "fixing");
    assert_eq!(w.runs(), 2);
    assert_eq!(w.answer_commits(), 1);
    let file = w.file(REPRODUCE_PATH);
    assert!(owner_answers(&file).contains(NOTE), "{file}");
    w.fake.with(|f| assert_eq!(f.runs[1].step, Step::Fix));
    assert!(w.pack_has(1, &[ROWS, NOTE]));
    w.db.drop().await;
}

// ---- bug #357: the handoff the daemon writes answers into passes the markdown check

#[tokio::test]
async fn bug357_the_written_answer_leaves_a_blank_line_after_the_heading() {
    let w = world().await;
    let id = w.bug_id().await;
    // As the step left it, this handoff passes markdownlint.
    let text = format!(
        "# Handoff\n\n## State\n\nDone.\n\n## Assumptions\n\nnone\n\n\
         ## Owner answers\n\nnone\n\n## Next\n\n- QUESTION: {ROWS}\n"
    );
    w.script_repro(repro().with_handoff(&text));
    w.script_fix(fix());
    w.script_ci(red());
    w.drive(id).await;
    w.answer(w.items().await[0].id, NOTE).await;
    w.drive(id).await;

    assert_eq!(w.answer_commits(), 1);
    let file = w.file(REPRODUCE_PATH);
    // MD022: a blank line below every heading.
    assert!(file.contains("## Owner answers\n\n"), "{file}");
    w.db.drop().await;
}

// ---- demo scenario 4

#[tokio::test]
async fn two_questions_hold_until_both_are_answered() {
    let w = world().await;
    let id = w.bug_id().await;
    let text = handoff(&format!("- QUESTION: {ROWS}\n- QUESTION: {SEPARATOR}"));
    w.script_repro(repro().with_handoff(&text));
    w.script_fix(fix());
    w.script_ci(red());
    w.drive(id).await;
    let items = w.items().await;
    assert_eq!(items.len(), 2, "{items:?}");
    assert_eq!(w.toasts.lock().unwrap().len(), 2);

    w.answer(items[0].id, NOTE).await;
    w.passes_wait(id).await;
    assert_eq!(w.runs(), 1, "still held");
    assert_eq!(w.enqueued(), 0);
    assert_eq!(w.answer_commits(), 0);
    assert_eq!(w.file(REPRODUCE_PATH), text);

    w.answer(items[1].id, "Tab.").await;
    w.drive(id).await;
    assert_eq!(w.runs(), 2);
    assert_eq!(w.answer_commits(), 1);
    let file = w.file(REPRODUCE_PATH);
    let answers = owner_answers(&file);
    assert!(answers.contains(NOTE) && answers.contains("Tab."), "{file}");
    assert!(w.pack_has(1, &[ROWS, NOTE, SEPARATOR, "Tab."]));
    w.db.drop().await;
}

#[tokio::test]
async fn no_answer_is_committed_while_ci_is_pending() {
    let w = world().await;
    let id = w.bug_id().await;
    let text = asks(ROWS);
    w.script_repro(repro().with_handoff(&text));
    w.script_fix(fix());
    assert_eq!(w.drive(id).await, Outcome::Waiting);
    let item = w.items().await[0].id;

    w.answer(item, NOTE).await;
    w.passes_wait(id).await;
    assert_eq!(w.bug(id).await.state, "reproducing");
    assert_eq!(w.answer_commits(), 0);
    assert_eq!(w.file(REPRODUCE_PATH), text);

    let sha = w.bug(id).await.red_sha.unwrap();
    w.fake.with(|f| f.ci.insert(sha, red()));
    w.drive(id).await;
    assert_eq!(w.answer_commits(), 1);
    assert_eq!(w.runs(), 2);
    assert!(w.pack_has(1, &[NOTE]));
    w.db.drop().await;
}

// ---- demo scenario 7, then a question of the Fix step

#[tokio::test]
async fn notes_only_go_on_and_a_fix_question_holds_the_pull_request() {
    let w = world().await;
    let id = w.bug_id().await;
    let notes = handoff("- The export has two callers.\n- question: not marked?");
    w.script_repro(repro().with_handoff(&notes));
    w.script_fix(fix().with_handoff(&asks(ROWS)));
    w.script_ci(red());

    // Notes only: no item, and the Fix step starts.
    assert_eq!(w.tick(id).await, Outcome::Advanced);
    assert!(w.items().await.is_empty());
    assert_eq!(w.tick(id).await, Outcome::Advanced);
    assert_eq!(w.tick(id).await, Outcome::Advanced);
    assert_eq!(w.runs(), 2);

    let items = w.items().await;
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0].title, ROWS);
    assert_eq!(w.stored(id).await.1.as_deref(), Some("fix"));
    {
        let toasts = w.toasts.lock().unwrap();
        assert_eq!(toasts.len(), 1, "{toasts:?}");
        assert!(toasts[0].committed, "{toasts:?}");
        assert_eq!(toasts[0].bug_state, "fixing");
        assert_eq!(toasts[0].handoff_step.as_deref(), Some("fix"));
        assert_eq!(toasts[0].pushes, 2);
    }

    // The CI wait goes on; opening the pull request does not.
    assert_eq!(w.drive(id).await, Outcome::Waiting);
    let sha = w.bug(id).await.green_sha.unwrap();
    w.fake.with(|f| f.ci.insert(sha, ci_green()));
    assert_eq!(w.drive(id).await, Outcome::Waiting);
    w.passes_wait(id).await;
    assert_eq!(w.bug(id).await.state, "green");
    w.fake.with(|f| assert!(f.prs.is_empty(), "{:?}", f.prs));
    assert_eq!(w.enqueued(), 0);
    assert_eq!(w.answer_commits(), 0);

    w.answer(items[0].id, NOTE).await;
    assert_eq!(w.drive(id).await, Outcome::Stopped);
    assert_eq!(w.answer_commits(), 1);
    assert!(owner_answers(&w.file(FIX_PATH)).contains(NOTE));
    assert_eq!(w.enqueued(), 1);
    w.fake.with(|f| {
        assert_eq!(f.prs.len(), 1);
        assert!(f.prs[0].1.contains(NOTE), "{}", f.prs[0].1);
    });
    w.db.drop().await;
}

// ---- an open pull request: queueing is gated, the description rebuilt, polls go on

#[tokio::test]
async fn a_question_holds_the_requeue_and_the_description_is_rebuilt() {
    let w = world().await;
    let id = w.bug_id().await;
    w.fake.with(|s| {
        s.queue_outcomes.push_back(QueueEntryState {
            state: QueueState::Failed,
            detail: "checks failed".into(),
        })
    });
    w.script_repro(repro());
    w.script_ci(red());
    w.script_fix(fix());
    w.script_ci(ci_green());
    w.script_fix(fix().with_handoff(&asks(ROWS)));
    w.script_ci(ci_green());

    assert_eq!(w.drive(id).await, Outcome::Waiting);
    w.passes_wait(id).await;
    assert_eq!(w.bug(id).await.state, "green");
    assert_eq!(w.enqueued(), 1, "not queued again");
    let items = w.items().await;
    assert_eq!(items.len(), 1, "{items:?}");

    w.answer(items[0].id, NOTE).await;
    for _ in 0..5 {
        if w.bug(id).await.state == "queued" {
            break;
        }
        w.tick(id).await;
    }
    assert_eq!(w.bug(id).await.state, "queued");
    assert_eq!(w.enqueued(), 2);
    assert_eq!(w.answer_commits(), 1);
    w.fake.with(|f| {
        assert_eq!(f.prs.len(), 1);
        let (pr, body) = f.pr_edits.last().expect("the description is rebuilt");
        assert_eq!(*pr, 101);
        assert!(body.contains(NOTE), "{body}");
    });

    // A question that is open now does not stop the queue poll or the CI wait on main.
    let mut transaction = w.db.pool.begin().await.unwrap();
    record(
        &mut transaction,
        &Work::Bug(id),
        Step::Fix,
        Some("bug/7"),
        FIX_PATH,
        &asks(SEPARATOR),
    )
    .await
    .unwrap();
    transaction.commit().await.unwrap();
    assert_eq!(w.drive(id).await, Outcome::Stopped);
    assert_eq!(w.bug(id).await.state, "done");
    w.db.drop().await;
}

// ---- the merge of main is a Fix run

#[tokio::test]
async fn a_merge_run_gets_the_answers_and_its_question_holds_the_queue() {
    let w = world().await;
    let id = w.bug_id().await;
    w.fake.with(|s| {
        s.queue_outcomes.push_back(QueueEntryState {
            state: QueueState::Failed,
            detail: QUEUE_CONFLICT.into(),
        })
    });
    w.script_repro(repro().with_handoff(&asks(ROWS)));
    w.script_ci(red());
    w.script_fix(fix());
    w.script_ci(ci_green());
    // The merge's diff against main keeps the bug's test.
    let merge = StepScript::ok(vec![merge_commit(
        "Merge main into bug/7",
        &[
            ("tests/test_model.py", &["def test_zero_discount():"]),
            ("src/invoice/model.py", &["    return abs(total)"]),
        ],
        "main0",
    )]);
    w.script_fix(merge.with_handoff(&asks(SEPARATOR)));
    w.script_ci(ci_green());

    w.drive(id).await;
    w.answer(w.items().await[0].id, NOTE).await;
    assert_eq!(w.drive(id).await, Outcome::Waiting);

    assert_eq!(w.runs(), 3);
    assert!(w.pack_has(2, &[ROWS, NOTE]), "the merge run gets them");
    w.passes_wait(id).await;
    assert_eq!(w.bug(id).await.state, "green");
    assert_eq!(w.enqueued(), 1, "not queued again");
    let items = w.items().await;
    assert_eq!(items.len(), 2, "{items:?}");
    assert_eq!(items[1].title, SEPARATOR);

    w.answer(items[1].id, "Tab.").await;
    assert_eq!(w.drive(id).await, Outcome::Stopped);
    assert_eq!(w.enqueued(), 2);
    assert!(owner_answers(&w.file(RESOLVE_PATH)).contains("Tab."));
    w.db.drop().await;
}

// ---- Reproduce is gated too

#[tokio::test]
async fn a_rerun_of_reproduce_waits_and_gets_the_answer() {
    let w = world().await;
    let id = w.bug_id().await;
    w.script_repro(repro().with_handoff(&asks(ROWS)));
    w.script_repro(repro());
    // The test passes on CI: the bug goes back to `recorded` for one rerun.
    w.script_ci(ci_green());

    assert_eq!(w.drive(id).await, Outcome::Waiting);
    assert_eq!(w.bug(id).await.state, "recorded");
    w.passes_wait(id).await;
    assert_eq!(w.runs(), 1, "no second Reproduce run");
    assert_eq!(w.items().await.len(), 1);

    w.answer(w.items().await[0].id, NOTE).await;
    assert_eq!(w.drive(id).await, Outcome::Waiting);
    assert_eq!(w.runs(), 2);
    assert_eq!(w.bug(id).await.state, "reproducing");
    assert!(w.pack_has(1, &[ROWS, NOTE]));
    w.db.drop().await;
}

#[tokio::test]
async fn only_an_accepted_handoff_records_its_questions() {
    let w = world().await;
    let id = w.bug_id().await;
    // Rejected: the reproduce commit changes a file outside the test paths.
    w.script_repro(
        StepScript::ok(vec![commit(
            "Reproduce #7",
            &[("src/invoice/model.py", &["x = 1"])],
        )])
        .with_handoff(&asks("Asked by a rejected reproduce?")),
    );
    w.script_repro(repro().with_handoff(&asks(ROWS)));
    w.script_ci(red());
    // Rejected: the handoff lacks sections.
    w.script_fix(fix().with_handoff("## Next\n- QUESTION: Asked by a rejected fix?\n"));
    w.script_fix(fix().with_handoff(&asks(SEPARATOR)));

    assert_eq!(w.tick(id).await, Outcome::Advanced);
    assert_eq!(w.bug(id).await.state, "recorded");
    assert!(w.items().await.is_empty());
    assert_eq!(w.drive(id).await, Outcome::Waiting);
    let items = w.items().await;
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0].title, ROWS);

    w.answer(items[0].id, NOTE).await;
    assert_eq!(w.tick(id).await, Outcome::Advanced);
    assert_eq!(w.bug(id).await.state, "red", "the first fix is rejected");
    assert_eq!(w.items().await.len(), 1);
    assert_eq!(w.tick(id).await, Outcome::Advanced);
    assert_eq!(w.bug(id).await.state, "fixing");
    let titles: Vec<String> = w.items().await.into_iter().map(|i| i.title).collect();
    assert_eq!(titles, [ROWS, SEPARATOR]);
    w.db.drop().await;
}

#[tokio::test]
async fn the_bug_its_handoff_and_the_questions_are_saved_together() {
    let w = world().await;
    let id = w.bug_id().await;

    // Reproduce.
    w.script_repro(repro().with_handoff(&asks(ROWS)));
    w.refuse_questions().await;
    assert!(w.lane.tick(id).await.is_err());
    let bug = w.bug(id).await;
    assert_eq!((bug.state.as_str(), bug.red_sha), ("recorded", None));
    assert_eq!(
        w.stored(id).await,
        (Some(String::new()), None),
        "the column is not null, default empty"
    );
    assert!(w.items().await.is_empty());
    assert!(w.toasts.lock().unwrap().is_empty());
    w.fake
        .with(|f| assert_eq!(f.pushes.len(), 1, "the push comes first"));

    w.allow_questions().await;
    w.script_repro(repro());
    w.script_ci(red());
    assert_eq!(w.tick(id).await, Outcome::Advanced);
    assert_eq!(w.tick(id).await, Outcome::Advanced);
    assert_eq!(w.bug(id).await.state, "red");

    // Fix.
    let before = w.stored(id).await;
    w.script_fix(fix().with_handoff(&asks(SEPARATOR)));
    w.refuse_questions().await;
    assert!(w.lane.tick(id).await.is_err());
    let bug = w.bug(id).await;
    assert_eq!((bug.state.as_str(), bug.green_sha), ("red", None));
    assert_eq!(w.stored(id).await, before);
    assert!(w.items().await.is_empty());
    assert!(w.toasts.lock().unwrap().is_empty());
    w.fake.with(|f| assert_eq!(f.pushes.len(), 3));

    w.allow_questions().await;
    w.script_fix(fix().with_handoff(&asks(SEPARATOR)));
    assert_eq!(w.tick(id).await, Outcome::Advanced);
    assert_eq!(w.bug(id).await.state, "fixing");
    assert_eq!(w.stored(id).await.1.as_deref(), Some("fix"));
    assert_eq!(w.items().await.len(), 1);
    assert_eq!(w.toasts.lock().unwrap().len(), 1);
    w.db.drop().await;
}

// ---- SYS-54 stays before the gate

#[tokio::test]
async fn a_bug_with_an_open_question_still_closes_when_its_test_is_green() {
    const TEST: &str = "tests/acceptance/3/test_export.py::test_two_lines";
    let w = world().await;
    w.fake.with(|s| {
        s.issues[0].body = format!("Red. <!-- b42:acceptance feature=3 test={TEST} -->");
        // The head of main is not green yet.
        s.main_ci = CiStatus::Pending;
    });
    let id = w.bug_id().await;
    w.script_repro(repro().with_handoff(&asks(ROWS)));
    w.script_ci(red());
    assert_eq!(w.tick(id).await, Outcome::Advanced);
    assert_eq!(w.tick(id).await, Outcome::Advanced);
    assert_eq!(w.bug(id).await.state, "red");
    assert_eq!(w.items().await.len(), 1);
    w.passes_wait(id).await;

    w.fake.with(|s| {
        s.main_ci_at.insert("main0".into(), ci_green());
        s.ci_cases = Some(vec![passing(
            "tests.acceptance.3.test_export",
            "test_two_lines",
        )]);
    });
    assert_eq!(w.drive(id).await, Outcome::Stopped);
    assert_eq!(w.bug(id).await.state, "done");
    assert_eq!(w.runs(), 1);
    w.fake.with(|f| assert_eq!(f.closed.len(), 1));
    w.db.drop().await;
}
