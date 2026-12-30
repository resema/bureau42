//! SYS-141 to SYS-143, SYS-145: a question of the Accept step reaches the Inbox and holds the
//! merge of its pull request (F201, arc42 06 "Where the gate is"), against the fakes.

mod common;

use anyhow::Result;
use async_trait::async_trait;
use b42_bug::fakes::{Fake, StepScript, ci_green, ci_red, commit, failed_test};
use b42_bug::ports::{
    CiStatus, Queue, QueueEntryState, QueueState, RepoRef, Step, StepRequest, TestCase, TestOutcome,
};
use b42_bug::question::{self, Work};
use b42_feature::Outcome;
use b42_feature::accept::{AcceptLane, AcceptRow, Ports, get, state};
use b42_feature::fakes::FakeDesign;
use b42_feature::ports::{Answer, FeatureInbox};
use b42_feature::store;
use b42_inbox::store::Item;
use common::TestDb;
use std::sync::{Arc, Mutex};

const ISSUE: i32 = 3;
const TEST_FILE: &str = "tests/acceptance/3/test_export.py";
const CLASS: &str = "tests.acceptance.3.test_export";
const BRANCH: &str = "accept/3";
const PATH: &str = "docs/features/3/handoffs/accept.md";
const ROWS: &str = "Keep or drop the rows?";
const SEPARATOR: &str = "Comma or tab?";

/// An Accept handoff that asks `questions`.
fn handoff(questions: &[&str]) -> String {
    let next: String = questions
        .iter()
        .map(|q| format!("- QUESTION: {q}\n"))
        .collect();
    format!(
        "# Handoff\n\n## State\nThe tests are written.\n\n## Assumptions\nnone\n\n\
         ## Owner answers\nnone\n\n## Next\n{next}"
    )
}

/// The `## Owner answers` section of a handoff.
fn owner_answers(text: &str) -> &str {
    let start = text.find("## Owner answers").expect("the section");
    let end = text.find("## Next").expect("the next section");
    &text[start..end]
}

/// The lane's Inbox: the design fake, noting each toast.
struct Toasting {
    design: Arc<FakeDesign>,
    toasts: Mutex<Vec<i64>>,
}

#[async_trait]
impl FeatureInbox for Toasting {
    async fn raise(
        &self,
        kind: &str,
        subject: &str,
        title: &str,
        body: &str,
        options: &[&str],
    ) -> Result<i64> {
        self.design.raise(kind, subject, title, body, options).await
    }

    async fn answer(&self, item: i64) -> Result<Option<Answer>> {
        FeatureInbox::answer(&*self.design, item).await
    }

    async fn toast(&self, item: i64) -> Result<()> {
        self.toasts.lock().unwrap().push(item);
        Ok(())
    }
}

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    inbox: Arc<Toasting>,
    lane: AcceptLane,
    repo: RepoRef,
    feature_id: i64,
}

/// A `built` feature with its acceptance demo on the default branch.
async fn world() -> World {
    let db = TestDb::migrated().await;
    let fake = Arc::new(Fake::default());
    let design = Arc::new(FakeDesign::default());
    let inbox = Arc::new(Toasting {
        design: design.clone(),
        toasts: Mutex::new(Vec::new()),
    });
    let (repo_id,): (i64,) = sqlx::query_as(
        "insert into repos (name, github) values ('demo', 'resema/bureau42-demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    store::insert_new(
        &db.pool,
        repo_id,
        ISSUE,
        "Export as CSV",
        "Users want a CSV.",
    )
    .await
    .unwrap();
    let feature_id = store::list(&db.pool).await.unwrap()[0].id;
    sqlx::query("update features set state = 'built' where id = $1")
        .bind(feature_id)
        .execute(&db.pool)
        .await
        .unwrap();
    fake.with(|s| {
        s.ci_cases = Some(vec![TestCase {
            classname: CLASS.into(),
            name: "test_two_lines".into(),
            outcome: TestOutcome::Passed,
        }]);
        s.files.insert(
            "docs/features/3/feature.md".into(),
            "# Export as CSV\n## Acceptance demo\nGiven rows a and b\nWhen exported\nThen the CSV has two lines\n"
                .into(),
        );
    });
    let lane = AcceptLane::new(
        db.pool.clone(),
        Ports {
            code: fake.clone(),
            runner: fake.clone(),
            queue: fake.clone(),
            inbox: inbox.clone(),
            host: design.clone(),
        },
        fake.clone(),
    );
    World {
        db,
        fake,
        inbox,
        lane,
        repo: RepoRef {
            id: repo_id,
            name: "demo".into(),
            github: "resema/bureau42-demo".into(),
            default_branch: "main".into(),
        },
        feature_id,
    }
}

impl World {
    async fn row(&self) -> AcceptRow {
        get(&self.db.pool, self.feature_id).await.unwrap().unwrap()
    }

    async fn feature_state(&self) -> String {
        store::get(&self.db.pool, self.feature_id)
            .await
            .unwrap()
            .unwrap()
            .state
    }

    async fn stored_handoff(&self) -> String {
        sqlx::query_scalar("select handoff from accepts where feature_id = $1")
            .bind(self.feature_id)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    async fn drive(&self) -> Outcome {
        for _ in 0..20 {
            let o = self.lane.tick(self.feature_id).await.unwrap();
            if o != Outcome::Advanced {
                return o;
            }
        }
        panic!("accept does not come to rest");
    }

    /// Several passes, each of which ends waiting.
    async fn passes(&self) {
        for _ in 0..4 {
            assert_eq!(self.drive().await, Outcome::Waiting);
        }
    }

    /// The next Accept run writes its test and a handoff asking `questions`.
    fn asks(&self, questions: &[&str]) {
        let script = StepScript::ok(vec![commit(
            "Accept 3: Export as CSV",
            &[(TEST_FILE, &["def test_two_lines():", "    assert True"])],
        )])
        .with_handoff(&handoff(questions));
        self.fake.with(|f| f.accept.push_back(script));
    }

    fn ci(&self, results: Vec<CiStatus>) {
        self.fake.with(|f| f.ci_for_pushes.extend(results));
    }

    fn queue(&self, states: &[QueueState]) {
        self.fake.with(|f| {
            f.queue_outcomes
                .extend(states.iter().map(|&state| QueueEntryState {
                    state,
                    detail: "see the note".into(),
                }))
        });
    }

    fn runs(&self) -> Vec<StepRequest> {
        self.fake.with(|f| f.runs.clone())
    }

    fn enqueued(&self) -> Vec<(i32, String)> {
        self.fake.with(|f| f.enqueued.clone())
    }

    /// The commits that write answers.
    fn answer_commits(&self) -> usize {
        self.fake.with(|f| {
            f.branch_commits
                .iter()
                .filter(|c| c.message.starts_with("Owner answers"))
                .count()
        })
    }

    fn file(&self) -> String {
        self.fake.with(|f| f.files[PATH].clone())
    }

    /// The open `question` items, the oldest first.
    async fn questions(&self) -> Vec<Item> {
        let mut items = b42_inbox::store::list(&self.db.pool, false).await.unwrap();
        items.retain(|i| i.kind == "question");
        items.sort_by_key(|i| i.id);
        items
    }

    async fn answer(&self, item: i64, note: &str) {
        b42_inbox::store::answer(&self.db.pool, item, "answer", Some(note))
            .await
            .unwrap();
    }

    /// A question recorded for `work` outside a run of this test.
    async fn record(&self, work: Work, step: Step, question: &str) -> i64 {
        let mut transaction = self.db.pool.begin().await.unwrap();
        let ids = question::record(
            &mut transaction,
            &work,
            step,
            None,
            PATH,
            &handoff(&[question]),
        )
        .await
        .unwrap();
        transaction.commit().await.unwrap();
        ids[0]
    }
}

/// Every text of the pack of a run.
fn pack(run: &StepRequest) -> String {
    let texts: Vec<&str> = run.context_pack.iter().map(|(_, t)| t.as_str()).collect();
    texts.join("\n")
}

#[tokio::test]
async fn an_accept_question_holds_the_queue_until_the_answer_is_committed() {
    let w = world().await;
    w.asks(&[ROWS]);
    w.ci(vec![ci_green()]);
    w.queue(&[QueueState::Queued]);
    assert_eq!(w.drive().await, Outcome::Waiting);

    // The item, with its toast.
    let items = w.questions().await;
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert_eq!(item.subject, "feature #3 acceptance");
    assert_eq!(item.title, ROWS);
    assert!(item.body.contains(ROWS), "{}", item.body);
    assert_eq!(item.options, ["answer"]);
    assert_eq!(*w.inbox.toasts.lock().unwrap(), [item.id]);

    // The pull request is open and is not queued, pass after pass.
    w.passes().await;
    assert_eq!(w.row().await.state, state::GREEN);
    assert_eq!(w.fake.with(|f| f.prs.len()), 1);
    assert!(w.enqueued().is_empty());
    assert_eq!(w.answer_commits(), 0);
    assert_eq!(w.runs().len(), 1);
    assert_eq!(w.questions().await.len(), 1);

    w.answer(item.id, "Keep them.").await;
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.answer_commits(), 1);
    let file = w.file();
    let answers = owner_answers(&file);
    assert!(answers.contains(ROWS), "{file}");
    assert!(answers.contains("Keep them."), "{file}");
    assert!(!answers.contains("\nnone"), "{file}");
    assert_eq!(w.stored_handoff().await, file);
    assert_eq!(w.enqueued(), [(101, BRANCH.to_string())]);
    assert_eq!(w.row().await.state, state::QUEUED);
    let edits = w.fake.with(|f| f.pr_edits.clone());
    let (pr, body) = edits.last().expect("the description is rebuilt");
    assert_eq!(*pr, 101);
    assert!(body.contains("Keep them."), "{body}");

    // A queue poll is not gated: an open question does not stop it.
    w.record(Work::Acceptance(w.feature_id), Step::Accept, SEPARATOR)
        .await;
    // The lane's entry is swapped for one the queue has merged.
    let merged = w.fake.enqueue(&w.repo, 101, BRANCH).await.unwrap();
    sqlx::query("update accepts set queue_entry_id = $2 where feature_id = $1")
        .bind(w.feature_id)
        .bind(merged)
        .execute(&w.db.pool)
        .await
        .unwrap();
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.feature_state().await, "accepted");
    assert_eq!(w.answer_commits(), 1);
    w.db.drop().await;
}

#[tokio::test]
async fn two_accept_questions_hold_the_queue_until_both_are_answered() {
    let w = world().await;
    w.asks(&[ROWS, SEPARATOR]);
    w.ci(vec![ci_green()]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let items = w.questions().await;
    assert_eq!(items.len(), 2);
    assert_eq!(*w.inbox.toasts.lock().unwrap(), [items[0].id, items[1].id]);

    w.answer(items[0].id, "Keep them.").await;
    w.passes().await;
    assert!(w.enqueued().is_empty());
    assert_eq!(w.answer_commits(), 0);

    w.answer(items[1].id, "Use a tab.").await;
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.answer_commits(), 1);
    let file = w.file();
    for text in [ROWS, "Keep them.", SEPARATOR, "Use a tab."] {
        assert!(owner_answers(&file).contains(text), "{text}: {file}");
    }
    assert_eq!(w.enqueued(), [(101, BRANCH.to_string())]);
    assert_eq!(w.feature_state().await, "accepted");
    w.db.drop().await;
}

#[tokio::test]
async fn an_accept_question_does_not_stop_the_ci_wait() {
    let w = world().await;
    w.asks(&[ROWS]);
    // CI of the push is not in yet.
    assert_eq!(w.drive().await, Outcome::Waiting);
    let item = w.questions().await[0].id;
    w.answer(item, "Keep them.").await;
    w.passes().await;
    assert_eq!(w.row().await.state, state::TESTING);
    assert_eq!(w.answer_commits(), 0, "no commit while CI is pending");

    let sha = w.row().await.head_sha.unwrap();
    w.fake.with(|f| f.ci.insert(sha, ci_green()));
    assert_eq!(w.drive().await, Outcome::Stopped);
    assert_eq!(w.answer_commits(), 1);
    assert_eq!(w.enqueued(), [(101, BRANCH.to_string())]);
    w.db.drop().await;
}

#[tokio::test]
async fn an_accept_question_lets_the_bugs_go_on_and_holds_the_next_accept_run() {
    let w = world().await;
    w.asks(&[ROWS]);
    w.asks(&[]);
    w.ci(vec![
        ci_red(vec![failed_test(CLASS, "test_two_lines")]),
        ci_green(),
    ]);
    // The CI wait and the bugs are not gated.
    assert_eq!(w.drive().await, Outcome::Waiting);
    let row = w.row().await;
    assert_eq!(row.state, state::FIXING);
    assert_eq!(row.bug_issues.len(), 1);
    let items = w.questions().await;
    assert_eq!(items.len(), 1);

    sqlx::query(
        "insert into bugs (repo_id, issue_number, title, body, state) \
         values ($1, $2, 't', 'b', 'done')",
    )
    .bind(w.repo.id)
    .bind(row.bug_issues[0])
    .execute(&w.db.pool)
    .await
    .unwrap();
    w.passes().await;
    assert_eq!(w.row().await.state, state::READY);
    assert_eq!(w.runs().len(), 1, "no Accept run past an open question");

    w.answer(items[0].id, "Keep them.").await;
    assert_eq!(w.drive().await, Outcome::Stopped);
    let runs = w.runs();
    assert_eq!(runs.len(), 2);
    assert!(pack(&runs[1]).contains(ROWS), "{}", pack(&runs[1]));
    assert!(pack(&runs[1]).contains("Keep them."), "{}", pack(&runs[1]));
    assert_eq!(w.answer_commits(), 1);
    assert_eq!(w.feature_state().await, "accepted");
    w.db.drop().await;
}

#[tokio::test]
async fn a_rerun_of_accept_gets_the_answers_of_the_acceptance_and_the_feature() {
    let w = world().await;
    // An answered and written question of the feature itself, from Design.
    let design = w
        .record(Work::Feature(w.feature_id), Step::Design, SEPARATOR)
        .await;
    w.answer(design, "Use a tab.").await;
    let written = question::gate(&w.db.pool, &*w.fake, &w.repo, &Work::Feature(w.feature_id))
        .await
        .unwrap();
    assert!(!written.held);

    w.asks(&[ROWS]);
    w.asks(&[]);
    w.ci(vec![ci_green(), ci_green()]);
    w.queue(&[QueueState::SentBack]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    let items = w.questions().await;
    assert_eq!(items.len(), 1);
    assert_eq!(w.runs().len(), 1);

    w.answer(items[0].id, "Keep them.").await;
    assert_eq!(w.drive().await, Outcome::Stopped);
    let runs = w.runs();
    assert_eq!(runs.len(), 2);
    let second = pack(&runs[1]);
    for text in [ROWS, "Keep them.", SEPARATOR, "Use a tab."] {
        assert!(second.contains(text), "{text}: {second}");
    }
    assert_eq!(w.feature_state().await, "accepted");
    w.db.drop().await;
}

#[tokio::test]
async fn only_an_accepted_accept_handoff_raises_its_question() {
    let w = world().await;
    // Rejected: it writes outside the acceptance folder.
    let rejected = StepScript::ok(vec![commit(
        "Accept 3: Export as CSV",
        &[
            (TEST_FILE, &["def test_two_lines(): pass"]),
            ("src/export/csv.py", &["def write(): ..."]),
        ],
    )])
    .with_handoff(&handoff(&[SEPARATOR]));
    w.fake.with(|f| f.accept.push_back(rejected));
    w.asks(&[ROWS]);
    w.ci(vec![ci_green()]);
    assert_eq!(w.drive().await, Outcome::Waiting);
    assert_eq!(w.runs().len(), 2, "the rejected run is rerun at once");
    let titles: Vec<String> = w.questions().await.into_iter().map(|i| i.title).collect();
    assert_eq!(titles, [ROWS]);
    assert!(w.enqueued().is_empty());
    assert_eq!(w.feature_state().await, "built");
    w.db.drop().await;
}
