//! Undo in the bug lane (F179 story `undo-bug`, ADR-0034): `tick` carries out an
//! open undo of its bug, and the question is raised again by the same code.

use b42_auto::review;
use b42_bug::fakes::*;
use b42_bug::ports::*;
use b42_bug::store::{self, Bug};
use b42_bug::{Lane, Outcome, Ports};
use b42_testdb::TestSchema;
use sqlx::PgPool;
use std::sync::Arc;

const TEST_FILE: &str = "tests/test_model.py";
const NOTE: &str = "Round in one place only.";

struct World {
    pool: PgPool,
    repo: i64,
    fake: Arc<Fake>,
    lane: Lane,
    id: i64,
    _schema: TestSchema,
}

async fn world() -> World {
    let schema = TestSchema::create("undo_bug").await;
    let pool = PgPool::connect(&schema.url).await.unwrap();
    b42_store::migrate(&pool).await.unwrap();
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.issues.push(Issue {
            number: 7,
            title: "Zero discount gives -0.00".into(),
            body: "A discount equal to the subtotal prints -0.00.".into(),
        });
        s.main_suite = vec![passing("tests.test_model", "test_round_money_half_up")];
        s.config = Some("test = \"uv run pytest\"\n".into());
    });
    let repo: i64 = sqlx::query_scalar(
        "insert into repos (name, github) values ('demo', 'resema/bureau42-demo') returning id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let lane = Lane::new(
        pool.clone(),
        Ports {
            forge: fake.clone(),
            code: fake.clone(),
            runner: fake.clone(),
            queue: fake.clone(),
            inbox: fake.clone(),
        },
    )
    .with_undo(fake.clone());
    lane.intake(repo).await.unwrap();
    let id = store::list(&pool).await.unwrap()[0].id;
    World {
        pool,
        repo,
        fake,
        lane,
        id,
        _schema: schema,
    }
}

fn entry(state: QueueState, detail: &str) -> QueueEntryState {
    QueueEntryState {
        state,
        detail: detail.into(),
    }
}

fn waiting_in_queue() -> QueueEntryState {
    entry(QueueState::Checking, "")
}

fn merged_by_queue() -> QueueEntryState {
    entry(QueueState::Merged, "")
}

fn sent_back() -> QueueEntryState {
    entry(QueueState::SentBack, NOTE)
}

impl World {
    /// Tick until the bug comes to rest.
    async fn drive(&self) -> Outcome {
        for _ in 0..60 {
            let o = self.lane.tick(self.id).await.unwrap();
            if o != Outcome::Advanced {
                return o;
            }
        }
        panic!("bug does not come to rest");
    }

    async fn bug(&self) -> Bug {
        store::get(&self.pool, self.id).await.unwrap().unwrap()
    }

    fn runs(&self) -> usize {
        self.fake.with(|f| f.runs.len())
    }

    fn enqueued(&self) -> Vec<(i32, String)> {
        self.fake.with(|f| f.enqueued.clone())
    }

    /// The head the fix was pushed as: the second push of the bug's branch.
    fn first_fix(&self) -> String {
        self.fake.with(|f| f.pushes[1].1.clone())
    }

    /// A good Reproduce run, `fixes` good Fix runs and the CI results of their pushes.
    fn script(&self, fixes: usize) {
        self.fake.with(|f| {
            f.reproduce.push_back(StepScript::ok(vec![commit(
                "Reproduce #7: Zero discount gives -0.00",
                &[(
                    TEST_FILE,
                    &["def test_zero_discount():", "    assert False"],
                )],
            )]));
            f.ci_for_pushes.push_back(ci_red(vec![failed_test(
                "tests.test_model",
                "test_zero_discount",
            )]));
        });
        for n in 0..fixes {
            self.script_fix(n);
        }
        // One for each fix, and for whatever an undo pushes.
        self.fake
            .with(|f| f.ci_for_pushes.extend(std::iter::repeat_n(ci_green(), 6)));
    }

    fn script_fix(&self, n: usize) {
        let line = format!("    return abs(total)  # {n}");
        self.fake.with(|f| {
            f.fix.push_back(StepScript::ok(vec![commit(
                "Fix #7: Zero discount gives -0.00",
                &[("src/invoice/model.py", &[line.as_str()])],
            )]));
        });
    }

    fn fix_over_budget(&self) {
        self.fake.with(|f| {
            f.fix
                .push_back(StepScript::failed(FailReason::Budget, "over budget"))
        });
    }

    /// An Inbox row. The first one has the id of the fake's first item.
    async fn item(&self) -> i64 {
        sqlx::query_scalar(
            "insert into inbox_items (repo_id, kind, subject, title, options)
             values ($1, 'exception', 'bug #7', 'Question',
                     array['approve','send back','retry','drop'])
             returning id",
        )
        .bind(self.repo)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    /// The queue's row of the fake's next entry, in the order the fake numbers them.
    async fn queue_row(&self, id: i64, state: &str, ask: Option<i64>) {
        let merged = (state == "merged").then_some("mergesha");
        let row: i64 = sqlx::query_scalar(
            "insert into queue_entries (repo_id, pr_number, branch, state, merged_sha, ask_item_id)
             values ($1, 101, 'bug/7', $2, $3, $4) returning id",
        )
        .bind(self.repo)
        .bind(state)
        .bind(merged)
        .bind(ask)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        assert_eq!(row, id);
    }

    /// bureau42 answers `item`, the decision is recorded and the owner asks to undo it.
    async fn undo(
        &self,
        item: i64,
        case: &str,
        answer: &str,
        asked: &str,
        head: Option<&str>,
    ) -> i64 {
        let note = (answer == "send back").then_some(NOTE);
        let mut conn = self.pool.acquire().await.unwrap();
        b42_inbox::store::answer_as_bureau42(&mut conn, item, answer, note)
            .await
            .unwrap();
        drop(conn);
        let decision: i64 = sqlx::query_scalar(
            "insert into auto_decisions (period, item_id, item_case, thing, asked, answer, note,
                 why, undo, critical, head)
             values (1, $1, $2, $3, $4, $5, $6, 'Tests cover it', 'Revert the merge', true, $7)
             returning number",
        )
        .bind(item)
        .bind(case)
        .bind(format!("bug {}", self.id))
        .bind(asked)
        .bind(answer)
        .bind(note)
        .bind(head)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        review::undo(&self.pool, decision).await.unwrap();
        decision
    }

    async fn undo_state(&self, decision: i64) -> String {
        sqlx::query_scalar("select state from auto_undos where decision = $1")
            .bind(decision)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn row_state(&self, id: i64) -> String {
        sqlx::query_scalar("select state from queue_entries where id = $1")
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// The states of the queue entries of the revert pull request.
    async fn revert_rows(&self, decision: i64) -> Vec<String> {
        sqlx::query_scalar("select state from queue_entries where branch = $1 order by id")
            .bind(format!("undo/{decision}"))
            .fetch_all(&self.pool)
            .await
            .unwrap()
    }

    async fn merge_revert(&self, decision: i64) {
        sqlx::query(
            "update queue_entries set state = 'merged', merged_sha = 'revertsha' where branch = $1",
        )
        .bind(format!("undo/{decision}"))
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// The revert of pull request #101 is in the queue; nothing else happens until it merged.
    async fn assert_reverting(&self, decision: i64) {
        let (runs, enqueued) = (self.runs(), self.enqueued());
        for _ in 0..3 {
            assert_eq!(self.drive().await, Outcome::Waiting);
        }
        assert_eq!(
            self.fake.reverts(),
            [(decision, vec![(101, "mergesha".to_owned())])]
        );
        assert_eq!(self.revert_rows(decision).await, ["queued"]);
        assert_eq!(self.undo_state(decision).await, "reverting");
        assert_eq!(self.runs(), runs, "no step starts while the undo is open");
        assert_eq!(self.enqueued(), enqueued);
        assert!(self.fake.reapplied().is_empty());
    }

    /// The judged change is on a fresh branch and its pull request is in the queue again.
    async fn assert_asked_again_on_a_fresh_branch(&self, decision: i64, judged: &str) {
        assert_eq!(self.undo_state(decision).await, "done");
        let enqueued = self.enqueued();
        let (pr, branch) = enqueued.last().unwrap().clone();
        assert_ne!(pr, 101, "pull request #101 is merged: a new one asks");
        assert_eq!(self.fake.reapplied(), [(branch, judged.to_owned())]);
        let bug = self.bug().await;
        assert_eq!(bug.state, "queued");
        assert_eq!(bug.pr_number, Some(pr));
        assert_eq!(bug.merge_sha, None);
    }

    /// The exception the fake raised first is raised again, and the bug waits on it.
    async fn assert_exception_raised_again(&self) {
        let inbox = self.fake.with(|f| f.inbox.clone());
        assert_eq!(inbox.len(), 2, "{inbox:?}");
        assert_eq!(inbox[1].0, inbox[0].0, "subject");
        assert_eq!(inbox[1].1, inbox[0].1, "title");
        assert_eq!(inbox[1].3, ["retry", "drop"]);
        let bug = self.bug().await;
        assert_eq!(bug.state, "exception");
        assert_eq!(bug.inbox_item_id, Some(2));
    }

    /// The question of the fake's first exception, as the deciding pass records it.
    fn first_asked(&self) -> String {
        self.fake
            .with(|f| format!("{}\n\n{}", f.inbox[0].1, f.inbox[0].2))
    }
}

#[tokio::test]
async fn f179_undo_of_a_protected_path_approval_not_merged_stops_the_work_and_asks_again() {
    let w = world().await;
    w.script(1);
    w.fake.with(|f| {
        f.queue_outcomes
            .extend([waiting_in_queue(), waiting_in_queue()])
    });
    assert_eq!(w.drive().await, Outcome::Waiting);
    let judged = w.first_fix();
    let item = w.item().await;
    w.queue_row(1, "checking", Some(item)).await;
    let decision = w
        .undo(
            item,
            "protected-path",
            "approve",
            "Protected paths",
            Some(&judged),
        )
        .await;

    assert_eq!(w.drive().await, Outcome::Waiting);

    assert_eq!(w.row_state(1).await, "cancelled");
    assert_eq!(w.undo_state(decision).await, "done");
    assert_eq!(w.fake.branch_head("bug/7"), Some(judged.clone()));
    // The queue raises the protected-path item for the entry the lane puts in again.
    assert_eq!(
        w.enqueued(),
        [(101, "bug/7".to_owned()), (101, "bug/7".to_owned())]
    );
    let bug = w.bug().await;
    assert_eq!(bug.state, "queued");
    assert_eq!(bug.queue_entry_id, Some(2));
    assert_eq!(bug.green_sha, Some(judged));
    assert_eq!(w.runs(), 2, "no step runs");
    assert!(w.fake.reverts().is_empty(), "nothing was merged");
}

#[tokio::test]
async fn f179_undo_of_a_send_back_not_merged_puts_the_judged_head_back_and_asks_again() {
    let w = world().await;
    w.script(2);
    w.fake.with(|f| {
        f.queue_outcomes
            .extend([sent_back(), waiting_in_queue(), waiting_in_queue()])
    });
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.runs(), 3, "the fix was redone");
    let judged = w.first_fix();
    assert_ne!(w.fake.branch_head("bug/7"), Some(judged.clone()));
    let item = w.item().await;
    w.queue_row(1, "cancelled", Some(item)).await;
    w.queue_row(2, "checking", None).await;
    let decision = w
        .undo(
            item,
            "protected-path",
            "send back",
            "Protected paths",
            Some(&judged),
        )
        .await;

    assert_eq!(w.drive().await, Outcome::Waiting);

    assert_eq!(w.row_state(2).await, "cancelled");
    assert_eq!(w.undo_state(decision).await, "done");
    assert_eq!(w.fake.branch_head("bug/7"), Some(judged.clone()));
    assert_eq!(w.enqueued().len(), 3);
    assert_eq!(w.enqueued()[2], (101, "bug/7".to_owned()));
    let bug = w.bug().await;
    assert_eq!(bug.state, "queued");
    assert_eq!(bug.queue_entry_id, Some(3));
    assert_eq!(bug.green_sha, Some(judged));
    assert_eq!(bug.owner_note, None, "the send back is taken back");
    assert_eq!(w.runs(), 3, "no step runs");
    assert!(w.fake.reverts().is_empty(), "nothing was merged");
}

#[tokio::test]
async fn f179_undo_of_a_retry_not_merged_stops_the_rerun_work_and_raises_the_item_again() {
    let w = world().await;
    w.fix_over_budget();
    w.script(1);
    w.fake
        .with(|f| f.queue_outcomes.push_back(waiting_in_queue()));
    assert_eq!(w.drive().await, Outcome::Waiting);
    let judged = w.bug().await.red_sha.unwrap();
    let item = w.item().await;
    let asked = w.first_asked();
    w.fake.answer_as_bureau42(1, "retry", None, 1);
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.enqueued().len(), 1, "the rerun's fix is in the queue");
    w.queue_row(1, "checking", None).await;
    let decision = w.undo(item, "retry", "retry", &asked, None).await;

    assert_eq!(w.drive().await, Outcome::Waiting);

    assert_eq!(w.row_state(1).await, "cancelled");
    assert_eq!(w.undo_state(decision).await, "done");
    assert_eq!(w.fake.branch_head("bug/7"), Some(judged));
    w.assert_exception_raised_again().await;
    assert_eq!(w.runs(), 3, "no step runs");
    assert_eq!(w.enqueued().len(), 1);
    assert!(w.fake.reverts().is_empty(), "nothing was merged");
}

#[tokio::test]
async fn f179_a_bug_with_an_open_undo_starts_no_step() {
    let w = world().await;
    w.fix_over_budget();
    w.script(1);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let item = w.item().await;
    let asked = w.first_asked();
    w.fake.answer_as_bureau42(1, "retry", None, 1);
    // The answer is read; the rerun is the next tick's work.
    assert_eq!(w.lane.tick(w.id).await.unwrap(), Outcome::Advanced);
    assert_eq!(w.runs(), 2);
    let decision = w.undo(item, "retry", "retry", &asked, None).await;

    assert_eq!(w.drive().await, Outcome::Waiting);

    assert_eq!(w.runs(), 2, "the retried step does not start");
    assert_eq!(w.undo_state(decision).await, "done");
    w.assert_exception_raised_again().await;
    // The item raised again is the bug's: the owner's answer to it is followed.
    w.fake.answer_with_note(2, "drop", None);
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert!(w.bug().await.dropped());
}

#[tokio::test]
async fn f179_undo_of_a_merged_protected_path_approval_reverts_it_and_asks_again() {
    let w = world().await;
    w.script(1);
    w.fake.with(|f| {
        f.queue_outcomes
            .extend([merged_by_queue(), waiting_in_queue()])
    });
    assert_eq!(w.drive().await, Outcome::Stopped);
    let judged = w.first_fix();
    let item = w.item().await;
    w.queue_row(1, "merged", Some(item)).await;
    let decision = w
        .undo(
            item,
            "protected-path",
            "approve",
            "Protected paths",
            Some(&judged),
        )
        .await;

    w.assert_reverting(decision).await;
    w.merge_revert(decision).await;
    assert_eq!(w.drive().await, Outcome::Waiting);

    w.assert_asked_again_on_a_fresh_branch(decision, &judged)
        .await;
    assert_eq!(w.enqueued().len(), 2);
    assert_eq!(w.bug().await.queue_entry_id, Some(2));
    assert_eq!(w.runs(), 2, "the same change, no step runs");
    assert_eq!(w.fake.reverts().len(), 1);
}

#[tokio::test]
async fn f179_undo_of_a_merged_send_back_reverts_the_redone_fix_and_asks_again() {
    let w = world().await;
    w.script(2);
    w.fake.with(|f| {
        f.queue_outcomes
            .extend([sent_back(), merged_by_queue(), waiting_in_queue()])
    });
    assert_eq!(w.drive().await, Outcome::Stopped);
    let judged = w.first_fix();
    let item = w.item().await;
    w.queue_row(1, "cancelled", Some(item)).await;
    w.queue_row(2, "merged", None).await;
    let decision = w
        .undo(
            item,
            "protected-path",
            "send back",
            "Protected paths",
            Some(&judged),
        )
        .await;

    w.assert_reverting(decision).await;
    w.merge_revert(decision).await;
    assert_eq!(w.drive().await, Outcome::Waiting);

    w.assert_asked_again_on_a_fresh_branch(decision, &judged)
        .await;
    assert_eq!(w.enqueued().len(), 3);
    assert_eq!(
        w.bug().await.owner_note,
        None,
        "the send back is taken back"
    );
    assert_eq!(w.runs(), 3, "no step runs");
}

#[tokio::test]
async fn f179_undo_of_a_merged_retry_reverts_the_rerun_and_raises_the_item_again() {
    let w = world().await;
    w.fix_over_budget();
    w.script(1);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let item = w.item().await;
    let asked = w.first_asked();
    w.fake.answer_as_bureau42(1, "retry", None, 1);
    assert_eq!(w.drive().await, Outcome::Stopped);
    w.queue_row(1, "merged", None).await;
    let decision = w.undo(item, "retry", "retry", &asked, None).await;

    w.assert_reverting(decision).await;
    assert_eq!(
        w.fake.with(|f| f.inbox.len()),
        1,
        "not asked before the revert"
    );
    w.merge_revert(decision).await;
    assert_eq!(w.drive().await, Outcome::Waiting);

    assert_eq!(w.undo_state(decision).await, "done");
    w.assert_exception_raised_again().await;
    assert_eq!(w.runs(), 3, "no step runs");
}
