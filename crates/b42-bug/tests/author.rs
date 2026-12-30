//! Who answered (F179, arc42 08 "Who answered"): the bug lane passes bureau42's
//! notes on as unconfirmed, and reruns on them.

mod common;

use b42_bug::fakes::*;
use b42_bug::ports::*;
use b42_bug::store;
use b42_bug::{Lane, Outcome, Ports};
use b42_inbox::{Author, author_words};
use common::TestDb;
use std::sync::Arc;

const TEST_FILE: &str = "tests/test_model.py";

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    lane: Lane,
    id: i64,
}

async fn world() -> World {
    let db = TestDb::migrated().await;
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
    let (repo_id,): (i64,) = sqlx::query_as(
        "insert into repos (name, github) values ('demo', 'resema/bureau42-demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let lane = Lane::new(
        db.pool.clone(),
        Ports {
            forge: fake.clone(),
            code: fake.clone(),
            runner: fake.clone(),
            queue: fake.clone(),
            inbox: fake.clone(),
        },
    );
    lane.intake(repo_id).await.unwrap();
    let id = store::list(&db.pool).await.unwrap()[0].id;
    World { db, fake, lane, id }
}

impl World {
    async fn drive(&self) -> Outcome {
        for _ in 0..60 {
            let o = self.lane.tick(self.id).await.unwrap();
            if o != Outcome::Advanced {
                return o;
            }
        }
        panic!("bug does not come to rest");
    }

    fn runs(&self) -> Vec<StepRequest> {
        self.fake.with(|f| f.runs.clone())
    }

    /// A Reproduce run that ends over budget: an exception that offers `retry`, at once.
    fn over_budget(&self) {
        self.fake.with(|f| {
            f.reproduce
                .push_back(StepScript::failed(FailReason::Budget, "over budget"))
        });
    }
}

fn words(decision: i64) -> String {
    author_words(Author::Bureau42 {
        decision,
        kept: false,
    })
}

fn pack_text(run: &StepRequest) -> String {
    run.context_pack
        .iter()
        .map(|(_, c)| c.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn f179_bureau42s_retry_of_a_bug_reruns_with_its_words_when_nothing_else_changed() {
    let w = world().await;
    w.over_budget();
    w.over_budget();
    w.over_budget();
    assert_eq!(w.drive().await, Outcome::Waiting);

    w.fake
        .answer_as_bureau42(1, "retry", Some("try a smaller test"), 1);
    assert_eq!(w.drive().await, Outcome::Waiting);
    // The second time there is no note: the decision number alone makes the input new.
    w.fake.answer_as_bureau42(2, "retry", None, 2);
    assert_eq!(w.drive().await, Outcome::Waiting);

    let runs = w.runs();
    assert_eq!(runs.len(), 3);
    for (run, decision) in [(&runs[1], 1), (&runs[2], 2)] {
        assert!(run.prompt.contains(&words(decision)), "{}", run.prompt);
        assert!(pack_text(run).contains(&words(decision)));
        assert!(!run.prompt.contains("Owner's note"), "{}", run.prompt);
    }
    assert!(runs[1].prompt.contains("try a smaller test"));
    // SYS-9: the two reruns differ although the failure was the same.
    assert_ne!(runs[1].prompt, runs[2].prompt);
    w.db.drop().await;
}

#[tokio::test]
async fn f179_the_note_of_the_owners_retry_is_in_the_bugs_rerun() {
    let w = world().await;
    w.over_budget();
    w.over_budget();
    assert_eq!(w.drive().await, Outcome::Waiting);
    w.fake
        .answer_with_note(1, "retry", Some("start at the rounding helper"));
    assert_eq!(w.drive().await, Outcome::Waiting);

    let runs = w.runs();
    assert_eq!(runs.len(), 2);
    assert!(
        runs[1].prompt.contains("start at the rounding helper"),
        "{}",
        runs[1].prompt
    );
    assert!(!runs[1].prompt.contains("bureau42 in auto mode"));
    w.db.drop().await;
}

#[tokio::test]
async fn f179_a_send_back_of_a_bug_fix_names_bureau42_in_the_fix_rerun() {
    let note = "Round in one place only.";
    let by_bureau42 = format!("{}: {note}", words(7));
    // (the queue's detail, what the prompt says, what it must not say)
    for (detail, says, never) in [
        (
            note.to_owned(),
            format!("The owner sent the pull request back: {note}"),
            "bureau42 in auto mode",
        ),
        (by_bureau42.clone(), by_bureau42, "The owner sent"),
    ] {
        let w = world().await;
        w.fake.with(|f| {
            f.reproduce.push_back(StepScript::ok(vec![commit(
                "Reproduce #7: Zero discount gives -0.00",
                &[(
                    TEST_FILE,
                    &["def test_zero_discount():", "    assert False"],
                )],
            )]));
            for line in ["    return abs(total)", "    return round(abs(total), 2)"] {
                f.fix.push_back(StepScript::ok(vec![commit(
                    "Fix #7: Zero discount gives -0.00",
                    &[("src/invoice/model.py", &[line])],
                )]));
            }
            f.ci_for_pushes.extend([
                ci_red(vec![failed_test("tests.test_model", "test_zero_discount")]),
                ci_green(),
                ci_green(),
            ]);
            f.queue_outcomes.push_back(QueueEntryState {
                state: QueueState::SentBack,
                detail: detail.clone(),
            });
        });
        assert_eq!(w.drive().await, Outcome::Stopped);

        let runs = w.runs();
        assert_eq!(runs.len(), 3);
        let rerun = &runs[2];
        assert!(rerun.prompt.contains(&says), "{}", rerun.prompt);
        assert!(!rerun.prompt.contains(never), "{}", rerun.prompt);
        assert!(pack_text(rerun).contains(&detail));
        w.db.drop().await;
    }
}
