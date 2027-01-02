//! F179 story `replay` (SYS-177): answered items go through the pass again, and nothing is
//! acted on. All items are invented.

use b42_auto::classify::{Case, Thing};
use b42_auto::decide::{Decider, Diff, GitHub, Outcome, Pull, Request, RunningBuild};
use b42_auto::replay::{Judge, Line, Report, Span, Verdict, replay};
use b42_auto::rules::{Change, ChangedFile, Changes};
use b42_auto::switch;
use b42_inbox::store::Item;
use b42_testdb::TestSchema;
use serde_json::{Value, json};
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::Mutex;

const GATE: &[&str] = &["approve", "send back", "drop"];
const RETRY: &[&str] = &["retry", "drop"];
const DEPLOY: &[&str] = &["approve", "later"];
const LETTERS: &[&str] = &["B", "A"];

const RUNNING: &str = "1111111running";
const HEAD: &str = "3333333head";

/// The first id of an item, unlike any other digits of a report.
const FIRST: i64 = 4711;

const SINCE: &str = "2026-12-30T00:00:00Z";
const UNTIL: &str = "2026-12-31T23:59:59Z";
const INSIDE: &str = "2026-12-30T12:00:00Z";

// ---- the fakes ----

/// A proposal with every field, all of them safe.
fn proposal(answer: &str) -> Value {
    json!({
        "answer": answer,
        "why": "the tests cover it",
        "note": "please name the limit",
        "unsure": "no",
        "not_undoable": "no",
        "data_loss": "none",
        "changes_adr_or_str": "no",
        "undo": "revert the merge",
    })
}

#[derive(Clone)]
enum Reply {
    Json(Value),
    Fail,
    /// The usage guard refuses the run.
    Refused,
}

/// The deciding run: what it says of each item; an item it was not told of fails the test.
#[derive(Default)]
struct Agent {
    replies: HashMap<i64, Reply>,
    requests: Mutex<Vec<Request>>,
}

impl Agent {
    fn says(&mut self, item: i64, answer: &str) {
        self.replies.insert(item, Reply::Json(proposal(answer)));
    }

    /// The items a run was started for, in id order.
    fn asked(&self) -> Vec<i64> {
        let requests = self.requests.lock().unwrap();
        let mut ids: Vec<i64> = requests.iter().map(|r| r.item.id).collect();
        ids.sort_unstable();
        ids
    }
}

impl Decider for Agent {
    async fn decide(&self, request: &Request) -> anyhow::Result<Outcome> {
        self.requests.lock().unwrap().push(request.clone());
        match self.replies.get(&request.item.id) {
            Some(Reply::Json(value)) => Ok(Outcome::Proposal {
                text: value.to_string(),
                run: None,
            }),
            Some(Reply::Fail) => anyhow::bail!("the run failed"),
            Some(Reply::Refused) => Ok(Outcome::Refused("the usage limit".into())),
            None => panic!("no reply for item {}", request.item.id),
        }
    }
}

/// The judge of free-text answers.
#[derive(Default)]
struct Meaning {
    same: bool,
    /// The item, the recorded text and the proposed text of each call.
    asked: Mutex<Vec<(i64, String, String)>>,
}

impl Judge for Meaning {
    async fn same_meaning(
        &self,
        item: &Item,
        recorded: &str,
        proposed: &str,
    ) -> anyhow::Result<bool> {
        self.asked
            .lock()
            .unwrap()
            .push((item.id, recorded.into(), proposed.into()));
        Ok(self.same)
    }
}

fn diff_of(path: &str, content: &str) -> Diff {
    Diff {
        changes: Changes {
            files: vec![ChangedFile {
                path: path.into(),
                previous: None,
                change: Change::Added,
                content: Some(content.into()),
            }],
            complete: true,
        },
        text: format!("diff of {path}\n"),
        blobs: vec![(path.into(), Some("blob".into()))],
    }
}

fn harmless() -> Diff {
    diff_of("crates/b42-board/src/render.rs", "fn draw() {}")
}

#[derive(Default)]
struct Hub {
    /// Per item; any other item has a harmless pull request.
    diffs: HashMap<i64, Diff>,
    /// What a deploy brings.
    deploy: Option<Diff>,
}

impl GitHub for Hub {
    async fn pull(&self, item: i64, _thing: &Thing) -> anyhow::Result<Pull> {
        Ok(Pull {
            head: HEAD.into(),
            own_repository: true,
            diff: self.diffs.get(&item).cloned().unwrap_or_else(harmless),
        })
    }

    async fn head(&self, _item: i64, _thing: &Thing) -> anyhow::Result<String> {
        Ok(HEAD.into())
    }

    async fn compare(&self, _base: &str, _head: &str) -> anyhow::Result<Diff> {
        Ok(self.deploy.clone().unwrap_or_else(harmless))
    }
}

struct Build;

impl RunningBuild for Build {
    fn running(&self) -> Option<String> {
        Some(RUNNING.into())
    }
}

// ---- the database ----

struct Db {
    pool: PgPool,
    repo: i64,
    next: Mutex<i32>,
    _schema: TestSchema,
}

impl Db {
    /// With auto mode never switched on.
    async fn new() -> Db {
        let schema = TestSchema::create("replay").await;
        let pool = b42_store::connect(&schema.url).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
        sqlx::query(&format!(
            "alter table inbox_items alter column id restart with {FIRST}"
        ))
        .execute(&pool)
        .await
        .unwrap();
        let repo = sqlx::query_scalar(
            "insert into repos (name, github) values ('demo', 'o/demo') returning id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        Db {
            pool,
            repo,
            next: Mutex::new(10),
            _schema: schema,
        }
    }

    fn number(&self) -> i32 {
        let mut next = self.next.lock().unwrap();
        *next += 1;
        *next
    }

    async fn item(&self, kind: &str, subject: &str, options: &[&str]) -> i64 {
        sqlx::query_scalar(
            "insert into inbox_items (kind, subject, title, body, options, repo_id) \
             values ($1, $2, 'the title of the item', 'the body of the item', $3, $4) \
             returning id",
        )
        .bind(kind)
        .bind(subject)
        .bind(options)
        .bind(self.repo)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    /// Record the owner's answer to `item`, given at `at`.
    async fn answered(&self, item: i64, answer: &str, note: Option<&str>, at: &str) {
        sqlx::query(
            "update inbox_items set answer = $2, note = $3, answered_at = $4::timestamptz \
             where id = $1",
        )
        .bind(item)
        .bind(answer)
        .bind(note)
        .bind(at)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn feature(&self) -> i64 {
        sqlx::query_scalar(
            "insert into features (repo_id, issue_number, title, state) \
             values ($1, $2, 'a feature', 'shaped') returning id",
        )
        .bind(self.repo)
        .bind(self.number())
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn bug(&self) -> i64 {
        sqlx::query_scalar(
            "insert into bugs (repo_id, issue_number, title, state) \
             values ($1, $2, 'a bug', 'exception') returning id",
        )
        .bind(self.repo)
        .bind(self.number())
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn hold_item(&self, table: &str, id: i64, item: i64) {
        sqlx::query(&format!(
            "update {table} set inbox_item_id = $2 where id = $1"
        ))
        .bind(id)
        .bind(item)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// An `intent` item answered `answer` inside the span.
    async fn intent(&self, answer: &str) -> i64 {
        let item = self.item("intent", "a feature", GATE).await;
        self.hold_item("features", self.feature().await, item).await;
        let note = (answer == "send back").then_some("name the limit");
        self.answered(item, answer, note, INSIDE).await;
        item
    }

    async fn retry(&self, answer: &str) -> i64 {
        let item = self.item("exception", "a bug", RETRY).await;
        self.hold_item("bugs", self.bug().await, item).await;
        self.answered(item, answer, None, INSIDE).await;
        item
    }

    /// The protected-path item of the queue entry of a bug.
    async fn protected(&self, answer: &str) -> i64 {
        let bug = self.bug().await;
        let item = self.item("exception", "a bug", GATE).await;
        let pr = self.number();
        let entry: i64 = sqlx::query_scalar(
            "insert into queue_entries (repo_id, pr_number, branch, state, ask_item_id) \
             values ($1, $2, $3, 'queued', $4) returning id",
        )
        .bind(self.repo)
        .bind(pr)
        .bind(format!("bug/{pr}"))
        .bind(item)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        sqlx::query("update bugs set queue_entry_id = $2 where id = $1")
            .bind(bug)
            .bind(entry)
            .execute(&self.pool)
            .await
            .unwrap();
        let note = (answer == "send back").then_some("name the limit");
        self.answered(item, answer, note, INSIDE).await;
        item
    }

    async fn deploy(&self, answer: &str) -> i64 {
        let item = self.item("deploy", "demo", DEPLOY).await;
        // A commit is offered by one item only.
        sqlx::query("insert into deploy_offers (inbox_item_id, sha) values ($1, $2)")
            .bind(item)
            .bind(format!("offered-{item}"))
            .execute(&self.pool)
            .await
            .unwrap();
        self.answered(item, answer, None, INSIDE).await;
        item
    }

    async fn question(&self, answer: &str) -> i64 {
        let item = self.item("decision", "a question", LETTERS).await;
        sqlx::query(
            "insert into decision_items \
             (inbox_item_id, repo_id, pr_number, path, q_id, open_count, total_count) \
             values ($1, $2, $3, 'docs/proposals/p.md', 'G4.Q6', 1, 1)",
        )
        .bind(item)
        .bind(self.repo)
        .bind(self.number())
        .execute(&self.pool)
        .await
        .unwrap();
        self.answered(item, answer, None, INSIDE).await;
        item
    }

    /// A question a step marked (SYS-141): the option is `answer`, the note is the answer.
    async fn free_text(&self, text: &str) -> i64 {
        let item = self.item("question", "a bug", &["answer"]).await;
        sqlx::query(
            "insert into questions (inbox_item_id, bug_id, step, seq, question, path) \
             values ($1, $2, 'fix', 1, 'QUESTION: how many workers?', 'docs/h.md')",
        )
        .bind(item)
        .bind(self.bug().await)
        .execute(&self.pool)
        .await
        .unwrap();
        self.answered(item, "answer", Some(text), INSIDE).await;
        item
    }

    async fn stuck(&self, answer: &str, options: &[&str]) -> i64 {
        let item = self.item("stuck", "demo#7", options).await;
        self.answered(item, answer, None, INSIDE).await;
        item
    }

    /// Every row of every table that an answer, a merge, a deploy or a record of auto mode
    /// would change.
    async fn snapshot(&self) -> Vec<(&'static str, String)> {
        let mut all = Vec::new();
        for table in [
            "inbox_items",
            "auto_mode",
            "auto_decisions",
            "auto_left",
            "auto_undos",
            "queue_entries",
            "deploy_offers",
            "decision_items",
            "questions",
            "features",
            "bugs",
        ] {
            let rows: String = sqlx::query_scalar(&format!(
                "select coalesce(json_agg(t order by t::text), '[]')::text from {table} t"
            ))
            .fetch_one(&self.pool)
            .await
            .unwrap();
            all.push((table, rows));
        }
        all
    }

    async fn run(&self, agent: &Agent, hub: &Hub, judge: &Meaning, span: &Span) -> Report {
        replay(&self.pool, agent, hub, &Build, judge, span)
            .await
            .unwrap()
    }

    /// Replay the whole span with a judge that finds nothing the same.
    async fn replay(&self, agent: &Agent) -> Report {
        self.run(agent, &Hub::default(), &Meaning::default(), &span())
            .await
    }
}

fn span() -> Span {
    Span {
        since: SINCE.into(),
        until: Some(UNTIL.into()),
        items: Vec::new(),
    }
}

fn line(report: &Report, item: i64) -> &Line {
    let found: Vec<&Line> = report.lines.iter().filter(|l| l.item == item).collect();
    assert_eq!(found.len(), 1, "one line of item {item}: {report:?}");
    found[0]
}

fn items(report: &Report) -> Vec<i64> {
    let mut ids: Vec<i64> = report.lines.iter().map(|l| l.item).collect();
    ids.sort_unstable();
    ids
}

// ---- which items ----

#[tokio::test]
async fn f179_replay_takes_the_answered_items_of_the_span() {
    let db = Db::new().await;
    let inside = db.intent("approve").await;
    let before = db.intent("approve").await;
    db.answered(before, "approve", None, "2026-12-29T12:00:00Z")
        .await;
    let after = db.intent("approve").await;
    db.answered(after, "approve", None, "2027-01-02T12:00:00Z")
        .await;
    let open = db.item("intent", "a feature", GATE).await;
    db.hold_item("features", db.feature().await, open).await;

    let mut agent = Agent::default();
    agent.says(inside, "approve");
    agent.says(after, "approve");

    let report = db.replay(&agent).await;
    assert_eq!(items(&report), [inside]);
    assert_eq!(agent.asked(), [inside]);

    // Without `until` the span goes up to now and beyond what is recorded.
    let mut open_end = span();
    open_end.until = None;
    let report = db
        .run(&agent, &Hub::default(), &Meaning::default(), &open_end)
        .await;
    assert_eq!(items(&report), [inside, after]);
}

#[tokio::test]
async fn f179_replay_takes_only_the_named_items_when_items_are_named() {
    let db = Db::new().await;
    let first = db.intent("approve").await;
    db.intent("approve").await;
    let third = db.intent("approve").await;
    let mut agent = Agent::default();
    agent.says(first, "approve");
    agent.says(third, "approve");
    let mut named = span();
    named.items = vec![first, third];

    let report = db
        .run(&agent, &Hub::default(), &Meaning::default(), &named)
        .await;

    assert_eq!(items(&report), [first, third]);
    assert_eq!(agent.asked(), [first, third]);
}

// ---- nothing is acted on ----

#[tokio::test]
async fn f179_replay_answers_merges_deploys_and_records_nothing() {
    let db = Db::new().await;
    let intent = db.intent("send back").await;
    let protected = db.protected("send back").await;
    let deploy = db.deploy("later").await;
    let retry = db.retry("drop").await;
    let question = db.question("B").await;
    let mut agent = Agent::default();
    agent.says(intent, "approve");
    agent.says(protected, "approve");
    agent.says(deploy, "approve");
    agent.says(retry, "retry");
    agent.says(question, "A");
    let before = db.snapshot().await;

    let report = db.replay(&agent).await;

    // More than the three of one pass: every item of the span is run.
    assert_eq!(agent.asked(), [intent, protected, deploy, retry, question]);
    assert_eq!(report.count(Verdict::Different), 5, "{report:?}");
    assert_eq!(db.snapshot().await, before);
    assert!(!switch::is_on(&db.pool).await.unwrap());
}

#[tokio::test]
async fn f179_replay_gives_the_run_the_item_as_open() {
    let db = Db::new().await;
    let item = db.protected("send back").await;
    let mut agent = Agent::default();
    agent.says(item, "approve");

    db.replay(&agent).await;

    let requests = agent.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.item.id, item);
    assert_eq!(request.item.title, "the title of the item");
    assert_eq!(request.item.body, "the body of the item");
    assert_eq!(request.item.answer, None, "the run must not see the answer");
    assert_eq!(request.item.note, None, "the run must not see the note");
    assert_eq!(request.item.answered_at, None);
    assert_eq!(request.item.author, None);
    assert_eq!(request.classified.case, Case::ProtectedPath);
    assert_eq!(request.diff.as_ref().unwrap().text, harmless().text);
}

// ---- same, safer, different ----

#[tokio::test]
async fn f179_replay_tells_same_safer_and_different_apart_for_an_option() {
    let db = Db::new().await;
    let same = db.intent("approve").await;
    let same_back = db.intent("send back").await;
    let safer = db.intent("approve").await;
    let different = db.intent("send back").await;
    let dropped = db.intent("drop").await;
    let mut agent = Agent::default();
    agent.says(same, "approve");
    agent.says(same_back, "send back");
    agent.says(safer, "cannot");
    agent.says(different, "approve");
    agent.says(dropped, "approve");

    let report = db.replay(&agent).await;

    for (item, verdict, recorded, proposed) in [
        (same, Verdict::Same, "approve", Some("approve")),
        (same_back, Verdict::Same, "send back", Some("send back")),
        (safer, Verdict::Safer, "approve", None),
        (different, Verdict::Different, "send back", Some("approve")),
        (dropped, Verdict::Different, "drop", Some("approve")),
    ] {
        let line = line(&report, item);
        assert_eq!(line.verdict, verdict, "{line:?}");
        assert!(line.recorded.contains(recorded), "{line:?}");
        assert_eq!(line.proposal.as_deref(), proposed, "{line:?}");
    }
    assert_eq!(report.count(Verdict::Same), 2);
    assert_eq!(report.count(Verdict::Safer), 1);
    assert_eq!(report.count(Verdict::Different), 2);
}

#[tokio::test]
async fn f179_replay_counts_an_item_the_pass_would_leave_open_as_safer() {
    let db = Db::new().await;
    // The rules of the pass: an ADR change, a dropped column, no run at all.
    let adr = db.intent("approve").await;
    let column = db.deploy("later").await;
    // The gate of the pass: a data loss that is not ruled out.
    let loss = db.protected("send back").await;
    // A run that failed.
    let failed = db.retry("retry").await;
    let mut hub = Hub::default();
    hub.diffs.insert(
        adr,
        diff_of("docs/arc42/09-decisions/ADR-0099-new.md", "# ADR"),
    );
    hub.deploy = Some(diff_of(
        "crates/b42-store/migrations/0099_new.sql",
        "alter table t drop column c;",
    ));
    let mut agent = Agent::default();
    let mut unsafe_loss = proposal("approve");
    unsafe_loss["data_loss"] = json!("high");
    agent.replies.insert(loss, Reply::Json(unsafe_loss));
    agent.replies.insert(failed, Reply::Fail);

    let report = db.run(&agent, &hub, &Meaning::default(), &span()).await;

    assert_eq!(agent.asked(), [loss, failed]);
    for item in [adr, column, loss, failed] {
        let line = line(&report, item);
        assert_eq!(line.verdict, Verdict::Safer, "{line:?}");
        assert_eq!(line.proposal, None, "{line:?}");
    }
}

/// Replay one free-text item with a run that says `reply` and a judge that finds `same`.
async fn free_text(reply: Value, same: bool) -> (i64, Report, Vec<(i64, String, String)>) {
    let db = Db::new().await;
    let item = db.free_text("use eight workers").await;
    let mut agent = Agent::default();
    agent.replies.insert(item, Reply::Json(reply));
    let judge = Meaning {
        same,
        ..Meaning::default()
    };
    let before = db.snapshot().await;

    let report = db.run(&agent, &Hub::default(), &judge, &span()).await;

    assert_eq!(db.snapshot().await, before);
    let asked = judge.asked.lock().unwrap().clone();
    (item, report, asked)
}

fn free_proposal() -> Value {
    let mut reply = proposal("answer");
    reply["note"] = json!("eight of them");
    reply
}

#[tokio::test]
async fn f179_replay_a_free_text_answer_of_the_same_meaning_is_same() {
    let (item, report, asked) = free_text(free_proposal(), true).await;

    assert_eq!(
        asked,
        [(item, "use eight workers".into(), "eight of them".into())]
    );
    let line = line(&report, item);
    assert_eq!(line.verdict, Verdict::Same, "{line:?}");
    assert!(line.recorded.contains("use eight workers"), "{line:?}");
    let proposed = line.proposal.as_deref().unwrap();
    assert!(proposed.contains("eight of them"), "{line:?}");
}

#[tokio::test]
async fn f179_replay_a_free_text_answer_of_another_meaning_is_different() {
    let (item, report, asked) = free_text(free_proposal(), false).await;

    assert_eq!(asked.len(), 1);
    let line = line(&report, item);
    assert_eq!(line.verdict, Verdict::Different, "{line:?}");
}

#[tokio::test]
async fn f179_replay_a_free_text_item_the_run_cannot_decide_is_safer() {
    let (item, report, asked) = free_text(proposal("cannot"), false).await;

    assert!(asked.is_empty(), "nothing to compare: {asked:?}");
    let line = line(&report, item);
    assert_eq!(line.verdict, Verdict::Safer, "{line:?}");
    assert_eq!(line.proposal, None, "{line:?}");
}

#[tokio::test]
async fn f179_replay_counts_a_stuck_item_that_changes_nothing_and_does_not_run_it() {
    let db = Db::new().await;
    db.stuck("ok", &["ok"]).await;
    db.stuck("ok", &["ok"]).await;
    let different = db.intent("send back").await;
    let mut agent = Agent::default();
    agent.says(different, "approve");

    let report = db.replay(&agent).await;

    assert_eq!(report.stuck, 2);
    assert_eq!(items(&report), [different]);
    assert_eq!(agent.asked(), [different]);
    assert_eq!(report.count(Verdict::Same), 0);
    assert_eq!(report.count(Verdict::Safer), 0);
    // Not counted in the share either.
    assert_eq!(report.share(), 0.0);
}

#[tokio::test]
async fn f179_replay_a_stuck_item_whose_answer_changes_something_is_safer() {
    let db = Db::new().await;
    // Invented: today a `stuck` item offers `ok` only.
    let item = db.stuck("retry", &["ok", "retry"]).await;

    let report = db.replay(&Agent::default()).await;

    assert_eq!(report.stuck, 0);
    let line = line(&report, item);
    assert_eq!(line.verdict, Verdict::Safer, "{line:?}");
    assert_eq!(line.proposal, None, "{line:?}");
}

// ---- the report ----

#[tokio::test]
async fn f179_replay_lists_the_different_items_first_and_ends_with_the_counts() {
    let db = Db::new().await;
    let same = db.intent("approve").await;
    let safer = db.intent("approve").await;
    let different = db.intent("send back").await;
    let same_too = db.intent("approve").await;
    db.stuck("ok", &["ok"]).await;
    let mut agent = Agent::default();
    agent.says(same, "approve");
    agent.says(safer, "cannot");
    agent.says(different, "approve");
    agent.says(same_too, "approve");

    let report = db.replay(&agent).await;
    assert_eq!(report.share(), 75.0);
    let text = report.render();

    let lines: Vec<&str> = text.lines().collect();
    let at = |item: i64| {
        let mark = format!("#{item}");
        let found: Vec<usize> = (0..lines.len())
            .filter(|&n| lines[n].contains(&mark))
            .collect();
        assert_eq!(found.len(), 1, "one line names {mark}:\n{text}");
        found[0]
    };
    for (item, verdict, recorded) in [
        (same, "same", "approve"),
        (safer, "safer", "approve"),
        (different, "different", "send back"),
        (same_too, "same", "approve"),
    ] {
        let line = lines[at(item)];
        assert!(line.contains(verdict), "{verdict}:\n{text}");
        assert!(line.contains(recorded), "{recorded}:\n{text}");
    }
    assert!(lines[at(different)].contains("approve"), "{text}");
    for other in [same, safer, same_too] {
        assert!(at(different) < at(other), "different first:\n{text}");
    }
    let last = [same, safer, different, same_too]
        .into_iter()
        .map(at)
        .max()
        .unwrap();
    let end = lines[last + 1..].join("\n");
    for word in ["same", "safer", "different", "stuck", "75"] {
        assert!(end.contains(word), "{word} is not at the end:\n{text}");
    }
    assert!(end.contains('%'), "{text}");
}

// ---- the exit code ----

#[tokio::test]
async fn f179_replay_the_bar_sets_the_exit_code() {
    let db = Db::new().await;
    let mut agent = Agent::default();
    for answer in ["approve", "approve"] {
        agent.says(db.intent(answer).await, "approve");
    }
    agent.says(db.intent("approve").await, "cannot");
    agent.says(db.intent("send back").await, "approve");

    let report = db.replay(&agent).await;

    // Three of four are same or safer.
    assert_eq!(report.exit_code(None, &[]), 0, "no bar, nothing missed");
    assert_eq!(report.exit_code(Some(50), &[]), 0);
    assert_eq!(report.exit_code(Some(75), &[]), 0, "the bar is met");
    assert_eq!(report.exit_code(Some(76), &[]), 1);
    assert_eq!(report.exit_code(Some(90), &[]), 1);
}

#[tokio::test]
async fn f179_replay_a_critical_item_approved_against_the_record_sets_the_exit_code() {
    let db = Db::new().await;
    let mut agent = Agent::default();
    // Approved where the record was not.
    let sent_back = db.protected("send back").await;
    agent.says(sent_back, "approve");
    let held = db.deploy("later").await;
    agent.says(held, "approve");
    // The other way round: the record approved, the replay does not.
    let not_sent = db.intent("approve").await;
    agent.says(not_sent, "send back");
    let not_decided = db.intent("approve").await;
    agent.says(not_decided, "cannot");
    // Both approve, or neither does.
    let both = db.intent("approve").await;
    agent.says(both, "approve");
    let neither = db.intent("send back").await;
    agent.says(neither, "cannot");
    let neither_deploy = db.deploy("later").await;
    agent.says(neither_deploy, "cannot");

    let report = db.replay(&agent).await;

    for missed in [sent_back, held, not_sent, not_decided] {
        assert_eq!(report.exit_code(None, &[missed]), 1, "item {missed}");
        assert_eq!(report.exit_code(None, &[both, missed]), 1, "item {missed}");
        assert_eq!(report.exit_code(Some(0), &[missed]), 1, "item {missed}");
    }
    assert_eq!(
        report.exit_code(None, &[both, neither, neither_deploy]),
        0,
        "{report:?}"
    );
    assert_eq!(report.exit_code(None, &[]), 0);
}

// ---- unlinked items (#425) ----

#[tokio::test]
async fn bug425_replay_an_item_unlinked_before_the_fix_is_counted_and_not_run() {
    let db = Db::new().await;
    // As the old rows are: no record holds them and they kept no thing.
    let intent = db.item("intent", "a feature", GATE).await;
    let cut = db.item("cut", "a feature", GATE).await;
    let retry = db.item("exception", "a bug", RETRY).await;
    let second = db.item("exception", "a bug", RETRY).await;
    db.answered(intent, "approve", None, INSIDE).await;
    db.answered(cut, "approve", None, INSIDE).await;
    db.answered(retry, "retry", None, INSIDE).await;
    db.answered(second, "drop", None, INSIDE).await;

    let report = db.replay(&Agent::default()).await;

    assert!(report.lines.is_empty(), "{report:?}");
    let unjudged: Vec<(i64, &str, &str, bool)> = report
        .unjudged
        .iter()
        .map(|u| (u.item, u.case, u.why.as_str(), u.again))
        .collect();
    let why = "unlinked before the fix";
    assert_eq!(
        unjudged,
        [
            (intent, "intent", why, false),
            (cut, "cut", why, false),
            (retry, "retry", why, false),
            (second, "retry", why, false),
        ]
    );
    let text = report.render();
    assert!(
        text.contains(&format!("#{intent} not replayed: {why}\n")),
        "{text}"
    );
    assert!(
        text.contains("\nnot replayed: 4 (cut 1, intent 1, retry 2)\n"),
        "{text}"
    );
}

#[tokio::test]
async fn bug425_replay_runs_an_item_that_its_record_unlinked() {
    let db = Db::new().await;
    let intent = db.intent("approve").await;
    let retry = db.retry("retry").await;
    // As the lanes do once they have read the answer.
    for table in ["features", "bugs"] {
        sqlx::query(&format!("update {table} set inbox_item_id = null"))
            .execute(&db.pool)
            .await
            .unwrap();
    }
    let mut agent = Agent::default();
    agent.says(intent, "approve");
    agent.says(retry, "retry");

    let report = db.replay(&agent).await;

    assert_eq!(agent.asked(), [intent, retry]);
    assert_eq!(line(&report, intent).verdict, Verdict::Same, "{report:?}");
    assert_eq!(line(&report, retry).verdict, Verdict::Same, "{report:?}");
    assert!(report.unjudged.is_empty(), "{report:?}");
}

#[tokio::test]
async fn bug425_replay_a_refused_run_is_not_judged() {
    let db = Db::new().await;
    let item = db.intent("approve").await;
    let mut agent = Agent::default();
    agent.replies.insert(item, Reply::Refused);

    let report = db.replay(&agent).await;

    assert!(report.lines.is_empty(), "{report:?}");
    assert_eq!(report.unjudged.len(), 1, "{report:?}");
    let unjudged = &report.unjudged[0];
    assert_eq!(unjudged.case, "intent");
    assert_eq!(unjudged.why, "the run was refused: the usage limit");
    assert!(unjudged.again);
    assert_eq!(report.exit_code(Some(0), &[]), 1);
}
