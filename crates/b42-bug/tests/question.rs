//! SYS-141, SYS-146: marked questions of a handoff become `question` items (arc42 08,
//! "Questions to the owner").

mod common;

use anyhow::Result;
use async_trait::async_trait;
use b42_bug::ports::{Inbox, Step};
use b42_bug::question::{Work, parse, record};
use b42_inbox::{Item, Notifier, assert_self_contained, cli, store};
use common::TestDb;

/// A row of `questions`: bug_id, feature_id, story_id, step, branch.
type QuestionRow = (
    Option<i64>,
    Option<i64>,
    Option<String>,
    String,
    Option<String>,
);

/// A handoff with its four sections and `next` as the body of `## Next`.
fn handoff(next: &str) -> String {
    format!(
        "# Handoff\n\n## State\nThe export drops empty rows.\n\n## Assumptions\nnone\n\n\
         ## Owner answers\nnone\n\n## Next\n{next}\n"
    )
}

#[test]
fn two_questions_are_read_in_order_without_the_marker() {
    let text = handoff("- QUESTION: Keep or drop the rows?\n- QUESTION: Which `--flag`, \"a\"?");
    assert_eq!(
        parse(&text),
        ["Keep or drop the rows?", "Which `--flag`, \"a\"?"]
    );
}

#[test]
fn every_list_marker_starts_a_question() {
    let text =
        handoff("- QUESTION: One?\n* QUESTION: Two?\n\n1. QUESTION: Three?\n2. QUESTION: Four?");
    assert_eq!(parse(&text), ["One?", "Two?", "Three?", "Four?"]);
}

#[test]
fn wrapped_lines_of_a_question_are_joined_with_one_space() {
    let text = handoff("- QUESTION: Keep the empty rows\n  or drop them\n  from the export?");
    assert_eq!(
        parse(&text),
        ["Keep the empty rows or drop them from the export?"]
    );
}

#[test]
fn a_question_ends_at_the_next_item_a_blank_line_or_a_heading() {
    let text = handoff(
        "- QUESTION: First?\n- A note for Build.\n- QUESTION: Second?\n\nLoose text.\n\n\
         - QUESTION: Third?\n### Details\nMore text.",
    );
    assert_eq!(parse(&text), ["First?", "Second?", "Third?"]);
}

#[test]
fn text_in_a_fenced_block_is_not_read() {
    let text = handoff(
        "```text\n- QUESTION: Quoted in a fence?\n```\n\n- QUESTION: Asked for real?\n\
         ```\n## Next\n- QUESTION: Also quoted?\n```",
    );
    assert_eq!(parse(&text), ["Asked for real?"]);
}

#[test]
fn question_in_lower_case_or_later_in_an_item_is_not_read() {
    let text = handoff(
        "- question: lower case?\n- Question: capitalised?\n- Note: QUESTION: inside?\n\
         QUESTION: not a list item?\n\n- QUESTION: The only one?",
    );
    assert_eq!(parse(&text), ["The only one?"]);
}

#[test]
fn only_the_next_section_is_read() {
    let text = "## State\n- QUESTION: In State?\n\n## Assumptions\n- QUESTION: Assumed?\n\n\
                ## Owner answers\n- QUESTION: Answered?\n\n## Next\n- QUESTION: In Next?\n\n\
                ## Other\n- QUESTION: After Next?\n";
    assert_eq!(parse(text), ["In Next?"]);
}

#[test]
fn a_handoff_with_notes_and_no_question_item_has_no_questions() {
    let text = handoff("- Fix the export.\n- Is there a question here? Not a marked one.");
    assert_eq!(parse(&text), Vec::<String>::new());
}

/// The rows a question can belong to.
struct World {
    db: TestDb,
    bug: i64,
    feature: i64,
}

impl World {
    async fn new() -> World {
        let db = TestDb::migrated().await;
        db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
            .await
            .unwrap();
        let bug = sqlx::query_scalar(
            "insert into bugs (repo_id, issue_number, title, state) \
             select id, 12, 'Rows vanish', 'recorded' from repos returning id",
        )
        .fetch_one(&db.pool)
        .await
        .unwrap();
        let feature = sqlx::query_scalar(
            "insert into features (repo_id, issue_number, title, state) \
             select id, 54, 'CSV export', 'building' from repos returning id",
        )
        .fetch_one(&db.pool)
        .await
        .unwrap();
        sqlx::query(
            "insert into stories (feature_id, story_id, position, n, title, paths, spec, branch) \
             values ($1, 'csv', 0, 2, 'Write the file', '{a}', 's', 'story/54/csv')",
        )
        .bind(feature)
        .execute(&db.pool)
        .await
        .unwrap();
        World { db, bug, feature }
    }

    /// `record` in a transaction of its own, committed.
    async fn record(
        &self,
        work: &Work,
        step: Step,
        branch: Option<&str>,
        path: &str,
        text: &str,
    ) -> Vec<i64> {
        let mut tx = self.db.pool.begin().await.unwrap();
        let ids = record(&mut tx, work, step, branch, path, text)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        ids
    }

    async fn items(&self) -> Vec<Item> {
        store::list(&self.db.pool, true).await.unwrap()
    }

    async fn count(&self, table: &str) -> i64 {
        sqlx::query_scalar(&format!("select count(*) from {table}"))
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }
}

const PATH: &str = "docs/bugs/12/handoffs/reproduce.md";

struct Silent;

impl Notifier for Silent {
    fn notify(&self, _title: &str, _body: &str) {}
}

#[tokio::test]
async fn a_question_reaches_the_inbox() {
    let w = World::new().await;
    let text = handoff("- QUESTION: Keep or drop the rows?");
    w.record(
        &Work::Bug(w.bug),
        Step::Reproduce,
        Some("bug/12"),
        PATH,
        &text,
    )
    .await;

    let mut out = Vec::new();
    let list = cli::InboxCommand::List {
        all: false,
        json: false,
    };
    assert_eq!(
        cli::execute(list, &w.db.pool, &Silent, &mut out)
            .await
            .unwrap(),
        0
    );
    let out = String::from_utf8(out).unwrap();
    assert_eq!(out.lines().count(), 1, "{out}");
    assert!(out.contains("[question] bug #12"), "{out}");
    assert!(out.contains("Keep or drop the rows?"), "{out}");
    w.db.drop().await;
}

#[tokio::test]
async fn two_questions_raise_one_open_item_and_one_row_each_with_the_words_unchanged() {
    let w = World::new().await;
    let first = "Keep `rows` with \"quotes\", or drop 'them' — 100%?";
    let second = "Which name: a_b or a*b?";
    let text = handoff(&format!("- QUESTION: {first}\n- QUESTION: {second}"));
    let ids = w
        .record(
            &Work::Bug(w.bug),
            Step::Reproduce,
            Some("bug/12"),
            PATH,
            &text,
        )
        .await;

    assert_eq!(ids.len(), 2);
    let items = w.items().await;
    assert_eq!(items.iter().map(|i| i.id).collect::<Vec<_>>(), ids);
    for (item, question, other) in [(&items[0], first, second), (&items[1], second, first)] {
        assert_eq!(item.kind, "question");
        assert_eq!(item.subject, "bug #12");
        assert_eq!(item.options, ["answer"]);
        // SYS-146: nothing answers it for the owner.
        assert_eq!(item.answer, None);
        assert_eq!(item.note, None);
        assert!(item.body.contains(question), "{}", item.body);
        assert!(
            !item.title.contains(other),
            "one question per item: {}",
            item.title
        );
    }

    type Row = (
        i64,
        Option<i64>,
        Option<i64>,
        Option<String>,
        String,
        String,
        Option<String>,
        String,
        bool,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "select inbox_item_id, bug_id, feature_id, story_id, step, question, branch, path, \
         settled_at is null from questions order by seq",
    )
    .fetch_all(&w.db.pool)
    .await
    .unwrap();
    let row = |id: i64, question: &str| -> Row {
        (
            id,
            Some(w.bug),
            None,
            None,
            "reproduce".into(),
            question.into(),
            Some("bug/12".into()),
            PATH.into(),
            true,
        )
    };
    assert_eq!(rows, [row(ids[0], first), row(ids[1], second)]);
    w.db.drop().await;
}

#[tokio::test]
async fn the_body_of_a_question_item_holds_all_the_owner_needs() {
    let w = World::new().await;
    let text = handoff("- Fix starts after this.\n- QUESTION: Keep or drop the rows?");
    w.record(
        &Work::Bug(w.bug),
        Step::Reproduce,
        Some("bug/12"),
        PATH,
        &text,
    )
    .await;

    let items = w.items().await;
    assert_eq!(items.len(), 1);
    let body = &items[0].body;
    let lower = body.to_lowercase();
    assert!(body.contains("Keep or drop the rows?"), "{body}");
    assert!(lower.contains("reproduce"), "the step: {body}");
    assert!(lower.contains("bug #12"), "the work: {body}");
    assert!(body.contains("Rows vanish"), "its title: {body}");
    assert!(
        body.contains("The export drops empty rows."),
        "State: {body}"
    );
    assert!(body.contains("Fix starts after this."), "Next: {body}");
    assert!(lower.contains("answer"), "what answering does: {body}");
    assert_self_contained(body);
    w.db.drop().await;
}

#[tokio::test]
async fn a_feature_a_story_and_an_acceptance_are_named_as_their_lane_names_them() {
    let w = World::new().await;
    let text = handoff("- QUESTION: Comma or tab?");
    let story = Work::Story {
        feature: w.feature,
        story: "csv".into(),
    };
    let feature = w
        .record(
            &Work::Feature(w.feature),
            Step::Design,
            Some("feature/54"),
            "docs/features/54/handoffs/design.md",
            &text,
        )
        .await;
    // A Test step ending `satisfied` has no branch.
    let story = w
        .record(
            &story,
            Step::Test,
            None,
            "docs/features/54/handoffs/csv-test.md",
            &text,
        )
        .await;
    let accept = w
        .record(
            &Work::Acceptance(w.feature),
            Step::Accept,
            Some("accept/54"),
            "docs/features/54/handoffs/accept.md",
            &text,
        )
        .await;
    assert_eq!((feature.len(), story.len(), accept.len()), (1, 1, 1));

    let items = w.items().await;
    let subjects: Vec<&str> = items.iter().map(|i| i.subject.as_str()).collect();
    assert_eq!(
        subjects,
        [
            "feature #54",
            "feature #54 story csv",
            "feature #54 acceptance"
        ]
    );
    for (item, step, title) in [
        (&items[0], "design", "CSV export"),
        (&items[1], "test", "Write the file"),
        (&items[2], "accept", "CSV export"),
    ] {
        assert_eq!(item.options, ["answer"]);
        assert!(item.body.to_lowercase().contains(step), "{}", item.body);
        assert!(item.body.contains("#54"), "{}", item.body);
        assert!(item.body.contains(title), "{}", item.body);
    }

    let rows: Vec<QuestionRow> = sqlx::query_as(
        "select bug_id, feature_id, story_id, step, branch from questions \
             order by inbox_item_id",
    )
    .fetch_all(&w.db.pool)
    .await
    .unwrap();
    let f = Some(w.feature);
    assert_eq!(
        rows,
        [
            (None, f, None, "design".into(), Some("feature/54".into())),
            (None, f, Some("csv".into()), "test".into(), None),
            (None, f, None, "accept".into(), Some("accept/54".into())),
        ]
    );
    w.db.drop().await;
}

#[tokio::test]
async fn a_question_item_is_named_by_the_work_that_asked_in_the_reference_column() {
    let w = World::new().await;
    let text = handoff("- QUESTION: Comma or tab?");
    let works = [
        (Work::Bug(w.bug), Step::Fix, "demo#12"),
        (Work::Feature(w.feature), Step::Cut, "demo F54"),
        (
            Work::Story {
                feature: w.feature,
                story: "csv".into(),
            },
            Step::Build,
            "demo F54.2",
        ),
        (Work::Acceptance(w.feature), Step::Accept, "demo F54"),
    ];
    for (work, step, want) in works {
        let ids = w.record(&work, step, Some("b"), "h.md", &text).await;
        let got: String = sqlx::query_scalar(&format!(
            "select {} from inbox_items i where i.id = $1",
            b42_store::refs::of_item("i")
        ))
        .bind(ids[0])
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
        assert_eq!(got, want, "{work:?}");
    }
    w.db.drop().await;
}

#[tokio::test]
async fn shape_asks_nothing() {
    let w = World::new().await;
    let text = handoff("- QUESTION: Comma or tab?");
    let ids = w
        .record(
            &Work::Feature(w.feature),
            Step::Shape,
            Some("feature/54"),
            "docs/features/54/handoffs/shape.md",
            &text,
        )
        .await;
    assert!(ids.is_empty());
    assert_eq!(w.count("inbox_items").await, 0);
    assert_eq!(w.count("questions").await, 0);
    w.db.drop().await;
}

#[tokio::test]
async fn no_question_raises_no_item() {
    let w = World::new().await;
    let text = handoff("- Fix the export.\n- A note, not a question.");
    let ids = w
        .record(
            &Work::Bug(w.bug),
            Step::Reproduce,
            Some("bug/12"),
            PATH,
            &text,
        )
        .await;
    assert!(ids.is_empty());
    assert_eq!(w.count("inbox_items").await, 0);
    assert_eq!(w.count("questions").await, 0);
    w.db.drop().await;
}

#[tokio::test]
async fn items_and_rows_are_part_of_the_callers_transaction() {
    let w = World::new().await;
    let text = handoff("- QUESTION: Keep or drop the rows?");
    let mut tx = w.db.pool.begin().await.unwrap();
    let ids = record(
        &mut tx,
        &Work::Bug(w.bug),
        Step::Reproduce,
        Some("bug/12"),
        PATH,
        &text,
    )
    .await
    .unwrap();
    assert_eq!(ids.len(), 1);
    tx.rollback().await.unwrap();
    assert_eq!(w.count("inbox_items").await, 0);
    assert_eq!(w.count("questions").await, 0);
    w.db.drop().await;
}

/// An Inbox that says nothing about toasts.
struct Quiet;

#[async_trait]
impl Inbox for Quiet {
    async fn raise_exception(&self, _: &str, _: &str, _: &str, _: &[&str]) -> Result<i64> {
        anyhow::bail!("not used")
    }

    async fn answer(&self, _: i64) -> Result<Option<String>> {
        anyhow::bail!("not used")
    }
}

#[tokio::test]
async fn the_toast_of_an_inserted_item_does_nothing_by_default() {
    assert!(Quiet.toast(1).await.is_ok());
}
