//! U10: decision PRs as inbox items, against a fake `gh`.

mod common;

use b42_inbox::Notifier;
use b42_wire::decisions::{DecisionSync, LABEL};
use b42_wire::gh::Gh;
use base64::Engine;
use common::*;
use sqlx::PgPool;
use std::sync::{Arc, Mutex};

const DOC: &str = "# Design\n\n### Q1: Are runs interactive? Decided: A\n\n\
| Option | Means |\n| --- | --- |\n| **A. Interactive (decided)** | Yes |\n| B. Read-only | No |\n\n\
### Q2: May the board chat act?\n\nThe chat pane may do things for you.\n\n\
| Option | Means |\n| --- | --- |\n\
| A. Explain only | It reads state |\n\
| **B. Act on your yes** | It acts after you say yes |\n\
| C. Act freely | It answers itself |\n\nIt stays your call.\n\n\
### Q3: When does the plan tab come?\n\n\
| Option | Means |\n| --- | --- |\n| **A. G4** | Later |\n| B. G2 | Sooner |\n";

const PATH: &str = "docs/design/UI.md";

fn b64(s: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(s)
}

fn contents(doc: &str, sha: &str) -> String {
    format!(r#"{{"content": "{}", "sha": "{sha}"}}"#, b64(doc))
}

#[derive(Default)]
struct Rec(Mutex<Vec<(String, String)>>);

impl Notifier for Rec {
    fn notify(&self, title: &str, body: &str) {
        self.0.lock().unwrap().push((title.into(), body.into()));
    }
}

/// A fake `gh` with PR #29 (labelled), PR #30 (not labelled) and `doc` on
/// the branch of #29.
fn fake(name: &str, doc: &str) -> FakeGh {
    FakeGh::new(name)
        .route(
            "GET repos/o/r/pulls?state=open&per_page=100",
            &format!(
                r#"[{{"number": 29, "labels": [{{"name": "{LABEL}"}}], "head": {{"ref": "ui-board-herdr", "repo": {{"full_name": "o/r"}}}}}},
                    {{"number": 30, "labels": [{{"name": "bug"}}], "head": {{"ref": "other", "repo": {{"full_name": "o/r"}}}}}}]"#
            ),
        )
        .route(
            "GET repos/o/r/pulls/29/files?per_page=100&page=1",
            &format!(
                r#"[{{"filename": "{PATH}", "status": "added"}},
                    {{"filename": "docs/gone.md", "status": "removed"}},
                    {{"filename": "docs/img.png", "status": "added"}},
                    {{"filename": "crates/x.md", "status": "added"}}]"#
            ),
        )
        .route(
            "GET repos/o/r/pulls/29",
            r#"{"state": "open", "head": {"ref": "ui-board-herdr", "repo": {"full_name": "o/r"}}}"#,
        )
        .route(
            &format!("GET repos/o/r/contents/{PATH}?ref=ui-board-herdr"),
            &contents(doc, "abc123"),
        )
        .route(&format!("PUT repos/o/r/contents/{PATH}"), "{}")
}

fn sync(pool: &PgPool, f: FakeGh, rec: &Arc<Rec>) -> (DecisionSync, FakeGh) {
    let (bin, f) = f.build();
    let s = DecisionSync::new(
        pool.clone(),
        Gh::with_bin(bin.display().to_string()),
        rec.clone(),
    );
    (s, f)
}

type Item = (
    i64,
    String,
    String,
    String,
    String,
    Vec<String>,
    Option<String>,
);

async fn items(pool: &PgPool) -> Vec<Item> {
    sqlx::query_as(
        "select id, kind, subject, title, body, options, answer from inbox_items order by id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn u10_an_open_question_becomes_one_decision_item_without_duplicates() {
    let db = TestDb::migrated().await;
    db.repo("demo", "o/r").await;
    let rec = Arc::new(Rec::default());
    let (s, f) = sync(&db.pool, fake("u10-a", DOC), &rec);
    assert_eq!(s.pass().await, Vec::<String>::new());
    let got = items(&db.pool).await;
    // Q1 is decided; Q2 and Q3 are open.
    assert_eq!(got.len(), 2, "{got:?}");
    let (_, kind, subject, title, body, options, answer) = &got[0];
    assert_eq!((kind.as_str(), subject.as_str()), ("decision", "PR #29"));
    assert_eq!(title, "Q2: May the board chat act?");
    // Recommended first, then document order.
    assert_eq!(options, &["B", "A", "C"]);
    assert_eq!(*answer, None);
    // SYS-30: the question's own text, then every option with its meaning.
    let lines: Vec<_> = body.lines().collect();
    assert_eq!(lines[0], "The chat pane may do things for you.");
    assert!(body.contains("It stays your call.\n"), "{body}");
    let at = lines.iter().position(|l| *l == "Options:").unwrap();
    assert_eq!(
        lines[at + 1],
        "B  Act on your yes: It acts after you say yes (recommended)"
    );
    assert_eq!(lines[at + 2], "A  Explain only: It reads state");
    assert_eq!(lines[at + 3], "C  Act freely: It answers itself");
    assert!(
        body.contains("The change merges only on your say."),
        "{body}"
    );
    b42_inbox::assert_self_contained(body);
    assert_eq!(got[1].3, "Q3: When does the plan tab come?");
    assert_eq!(got[1].5, ["A", "B"]);
    // `k of m open`: two of three questions are open.
    let counts: Vec<(i32, i32)> =
        sqlx::query_as("select open_count, total_count from decision_items order by q_id")
            .fetch_all(&db.pool)
            .await
            .unwrap();
    assert_eq!(counts, [(2, 3), (2, 3)]);
    assert_eq!(rec.0.lock().unwrap().len(), 2, "one toast per new item");
    // The unlabelled PR was never read.
    assert!(f.calls().iter().all(|c| !c.contains("pulls/30")));

    // Another pass: nothing new, nothing more toasted.
    let (s, _) = sync(&db.pool, fake("u10-a2", DOC), &rec);
    assert!(s.pass().await.is_empty());
    assert_eq!(items(&db.pool).await.len(), 2);
    assert_eq!(rec.0.lock().unwrap().len(), 2);
    db.drop().await;
}

#[tokio::test]
async fn u10_a_question_decided_on_github_closes_its_item() {
    let db = TestDb::migrated().await;
    db.repo("demo", "o/r").await;
    let rec = Arc::new(Rec::default());
    let (s, _) = sync(&db.pool, fake("u10-b", DOC), &rec);
    s.pass().await;

    let decided = DOC.replace(
        "### Q2: May the board chat act?",
        "### Q2: May the board chat act? Decided: C",
    );
    let (s, f) = sync(&db.pool, fake("u10-b2", &decided), &rec);
    assert!(s.pass().await.is_empty());
    let got = items(&db.pool).await;
    assert_eq!(got[0].6.as_deref(), Some("C"), "closed with the decision");
    assert_eq!(got[1].6, None, "Q3 is still open");
    // Closing is not an answer to commit: no PUT.
    assert!(f.calls().iter().all(|c| !c.contains("-X PUT")));
    let (note,): (Option<String>,) = sqlx::query_as("select note from inbox_items where id = $1")
        .bind(got[0].0)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(note.as_deref(), Some("decided on GitHub"));
    // k of m is refreshed on the item that stays open.
    let (open, total): (i32, i32) =
        sqlx::query_as("select open_count, total_count from decision_items where q_id = 'Q3'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!((open, total), (1, 3));
    db.drop().await;
}

#[tokio::test]
async fn u10_an_answer_is_committed_to_the_pr_branch_and_the_pr_is_not_merged() {
    let db = TestDb::migrated().await;
    db.repo("demo", "o/r").await;
    let rec = Arc::new(Rec::default());
    let (s, _) = sync(&db.pool, fake("u10-c", DOC), &rec);
    s.pass().await;
    let id = items(&db.pool).await[0].0;

    // The owner picks A (not the recommended B) with a note; `a` works too.
    b42_inbox::store::answer(&db.pool, id, "a", Some("read-only first"))
        .await
        .unwrap();
    let (s, f) = sync(&db.pool, fake("u10-c2", DOC), &rec);
    assert!(s.pass().await.is_empty(), "no errors");
    let puts: Vec<String> = f
        .calls()
        .into_iter()
        .filter(|c| c.contains("-X PUT"))
        .collect();
    assert_eq!(puts.len(), 1, "{puts:?}");
    let put = &puts[0];
    assert!(
        put.starts_with(&format!("api -X PUT repos/o/r/contents/{PATH} ")),
        "{put}"
    );
    assert!(
        put.contains("-f message=Q2 A decided by the owner"),
        "{put}"
    );
    assert!(put.contains("-f sha=abc123"), "{put}");
    assert!(put.contains("-f branch=ui-board-herdr"), "{put}");
    let content = put
        .split("-f content=")
        .nth(1)
        .unwrap()
        .split(' ')
        .next()
        .unwrap();
    let text = String::from_utf8(
        base64::engine::general_purpose::STANDARD
            .decode(content)
            .unwrap(),
    )
    .unwrap();
    let (day,): (String,) = sqlx::query_as(
        "select to_char(answered_at at time zone 'UTC', 'YYYY-MM-DD') from inbox_items where id = $1",
    )
    .bind(id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let want = b42_inbox::decision::decide(DOC, "Q2", "A", Some("read-only first"), &day).unwrap();
    assert_eq!(text, want);
    assert!(text.contains("### Q2: May the board chat act? Decided: A\n"));
    assert!(text.contains("| **A. Explain only (decided)** | It reads state |"));
    assert!(text.contains(&format!("Owner's note ({day}): read-only first")));
    // Never a merge.
    assert!(
        f.calls().iter().all(|c| !c.contains("merge")),
        "{:?}",
        f.calls()
    );

    // Committed once: the next pass does not PUT again.
    let (s, f) = sync(&db.pool, fake("u10-c3", DOC), &rec);
    assert!(s.pass().await.is_empty());
    assert!(f.calls().iter().all(|c| !c.contains("-X PUT")));
    db.drop().await;
}

#[tokio::test]
async fn u10_a_failed_commit_is_reported_and_retried() {
    let db = TestDb::migrated().await;
    db.repo("demo", "o/r").await;
    let rec = Arc::new(Rec::default());
    let (s, _) = sync(&db.pool, fake("u10-d", DOC), &rec);
    s.pass().await;
    let id = items(&db.pool).await[0].0;
    b42_inbox::store::answer(&db.pool, id, "B", None)
        .await
        .unwrap();
    let broken = FakeGh::new("u10-d2")
        .route(
            "GET repos/o/r/pulls?state=open&per_page=100",
            &format!(
                r#"[{{"number": 29, "labels": [{{"name": "{LABEL}"}}], "head": {{"ref": "ui-board-herdr", "repo": {{"full_name": "o/r"}}}}}}]"#
            ),
        )
        .route("GET repos/o/r/pulls/29/files?per_page=100&page=1", "[]")
        .route(
            "GET repos/o/r/pulls/29",
            r#"{"state": "closed", "head": {"ref": "ui-board-herdr", "repo": {"full_name": "o/r"}}}"#,
        );
    let (s, _) = sync(&db.pool, broken, &rec);
    let errors = s.pass().await;
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("not open"), "{errors:?}");
    let (done,): (bool,) = sqlx::query_as(
        "select committed_at is not null from decision_items where inbox_item_id = $1",
    )
    .bind(id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert!(!done);
    // The PR is fine again: the retry commits.
    let (s, f) = sync(&db.pool, fake("u10-d3", DOC), &rec);
    assert!(s.pass().await.is_empty());
    assert!(f.calls().iter().any(|c| c.contains("-X PUT")));
    db.drop().await;
}

/// bureau42 answers a decision item and records it. Returns the record's number.
async fn bureau42(
    pool: &PgPool,
    item: i64,
    letter: &str,
    note: Option<&str>,
    review: Option<&str>,
) -> i64 {
    let mut conn = pool.acquire().await.unwrap();
    b42_inbox::store::answer_as_bureau42(&mut conn, item, letter, note)
        .await
        .unwrap();
    sqlx::query_scalar(
        "insert into auto_decisions (period, item_id, item_case, thing, asked, answer, note, \
         why, undo, critical, review) \
         values (1, $1, 'question', 't', 'a', $2, $3, 'w', 'u', true, $4) returning number",
    )
    .bind(item)
    .bind(letter)
    .bind(note)
    .bind(review)
    .fetch_one(&mut *conn)
    .await
    .unwrap()
}

/// The PUT of `q_id`'s commit and the document it writes.
fn put_of(f: &FakeGh, q_id: &str) -> (String, String) {
    let put = f
        .calls()
        .into_iter()
        .find(|c| c.contains("-X PUT") && c.contains(&format!("-f message={q_id} ")))
        .unwrap_or_else(|| panic!("no commit for {q_id}: {:?}", f.calls()));
    let content = put
        .split("-f content=")
        .nth(1)
        .unwrap()
        .split(' ')
        .next()
        .unwrap();
    let text = base64::engine::general_purpose::STANDARD
        .decode(content)
        .unwrap();
    (put, String::from_utf8(text).unwrap())
}

async fn day_of(pool: &PgPool, item: i64) -> String {
    sqlx::query_scalar(
        "select to_char(answered_at at time zone 'UTC', 'YYYY-MM-DD') from inbox_items \
         where id = $1",
    )
    .bind(item)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn sys95_the_commit_and_the_line_under_the_table_name_who_decided() {
    let db = TestDb::migrated().await;
    db.repo("demo", "o/r").await;
    let rec = Arc::new(Rec::default());
    let (s, _) = sync(&db.pool, fake("f179-a", DOC), &rec);
    s.pass().await;
    let got = items(&db.pool).await;
    let (q2, q3) = (got[0].0, got[1].0);
    let n = bureau42(&db.pool, q2, "A", Some("read-only first"), None).await;
    bureau42(&db.pool, q3, "B", Some("sooner"), Some("kept")).await;

    let (s, f) = sync(&db.pool, fake("f179-a2", DOC), &rec);
    assert_eq!(s.pass().await, Vec::<String>::new());

    let (put, text) = put_of(&f, "Q2");
    assert!(
        put.contains("-f message=Q2 A decided by bureau42 in auto mode (ASSUMPTION) -f "),
        "{put}"
    );
    assert!(!put.contains("decided by the owner"), "{put}");
    assert!(text.contains("### Q2: May the board chat act? Decided: A\n"));
    assert!(!text.contains("Owner's note"), "{text}");
    let lines: Vec<_> = text.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.contains("read-only first"))
        .unwrap_or_else(|| panic!("no note: {text}"));
    assert!(lines[at].starts_with("ASSUMPTION"), "{}", lines[at]);
    let author = format!("bureau42 in auto mode, unconfirmed (ASSUMPTION), decision {n}");
    assert!(lines[at].contains(&author), "{}", lines[at]);
    // Under the table of Q2.
    assert_eq!(lines[at - 2], "| C. Act freely | It answers itself |");
    assert_eq!(lines[at - 1], "");

    // A decision the owner kept reads as the owner's.
    let (put, text) = put_of(&f, "Q3");
    assert!(
        put.contains("-f message=Q3 B decided by the owner -f "),
        "{put}"
    );
    let day = day_of(&db.pool, q3).await;
    assert!(
        text.contains(&format!("Owner's note ({day}): sooner")),
        "{text}"
    );
    assert!(!text.contains("bureau42"), "{text}");
    db.drop().await;
}

#[tokio::test]
async fn sys95_a_decision_of_bureau42_without_a_note_is_still_marked_in_the_document() {
    let db = TestDb::migrated().await;
    db.repo("demo", "o/r").await;
    let rec = Arc::new(Rec::default());
    let (s, _) = sync(&db.pool, fake("f179-b", DOC), &rec);
    s.pass().await;
    let q3 = items(&db.pool).await[1].0;
    let n = bureau42(&db.pool, q3, "B", None, None).await;

    let (s, f) = sync(&db.pool, fake("f179-b2", DOC), &rec);
    assert_eq!(s.pass().await, Vec::<String>::new());
    let (_, text) = put_of(&f, "Q3");
    let author = format!("bureau42 in auto mode, unconfirmed (ASSUMPTION), decision {n}");
    let under_q3 = text.split("### Q3").nth(1).unwrap();
    assert!(
        under_q3
            .lines()
            .any(|l| l.starts_with("ASSUMPTION") && l.contains(&author)),
        "{text}"
    );
    db.drop().await;
}
