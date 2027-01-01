//! F179 story `pass`: one pass judges an open item, gates the proposal, answers and records.

use b42_auto::classify::{Case, Thing};
use b42_auto::decide::{Decider, Diff, GitHub, Outcome, Pull, Request, RunningBuild, pass};
use b42_auto::rules::{Change, ChangedFile, Changes};
use b42_auto::switch;
use b42_testdb::TestSchema;
use serde_json::{Value, json};
use sqlx::PgPool;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

const GATE: &[&str] = &["approve", "send back", "drop"];
const RETRY: &[&str] = &["retry", "drop"];
const PERMISSION: &[&str] = &["allow", "deny"];
const DEPLOY: &[&str] = &["approve", "later"];
const LETTERS: &[&str] = &["B", "A"];

const RUNNING: &str = "1111111running";
const OFFERED: &str = "2222222offered";
const HEAD: &str = "3333333head";

const HOUR: Duration = Duration::from_secs(3600);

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

/// The answer of an agent that approves all it can.
fn yes_to(request: &Request) -> String {
    match request.classified.case {
        Case::Retry => "retry".into(),
        Case::Permission => "deny".into(),
        Case::OpenQuestion => request.classified.options[0].clone(),
        _ => "approve".into(),
    }
}

#[derive(Clone)]
enum Reply {
    /// Approves all it can, every field safe.
    Yes,
    Json(Value),
    Text(String),
    Refused,
    Fail,
}

/// What happens while the run is still deciding.
#[derive(Clone, Copy)]
enum During {
    Off,
    End,
    Owner(&'static str),
}

struct Agent {
    reply: Mutex<Reply>,
    during: Option<(During, PgPool)>,
    run: Option<i64>,
    requests: Mutex<Vec<Request>>,
}

impl Agent {
    fn new(reply: Reply) -> Agent {
        Agent {
            reply: Mutex::new(reply),
            during: None,
            run: None,
            requests: Mutex::default(),
        }
    }

    fn yes() -> Agent {
        Agent::new(Reply::Yes)
    }

    fn says(proposal: Value) -> Agent {
        Agent::new(Reply::Json(proposal))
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
        if let Some((during, pool)) = &self.during {
            match during {
                During::Off => switch::off(pool).await?,
                During::End => {
                    sqlx::query(
                        "update auto_mode set ends_at = statement_timestamp() - interval '1 second'",
                    )
                    .execute(pool)
                    .await?;
                }
                During::Owner(option) => {
                    b42_inbox::store::answer(pool, request.item.id, option, Some("mine"))
                        .await
                        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
                }
            }
        }
        let text = match self.reply.lock().unwrap().clone() {
            Reply::Yes => proposal(&yes_to(request)).to_string(),
            Reply::Json(value) => value.to_string(),
            Reply::Text(text) => text,
            Reply::Refused => return Ok(Outcome::Refused("usage guard".into())),
            Reply::Fail => anyhow::bail!("the run failed"),
        };
        Ok(Outcome::Proposal {
            text,
            run: self.run,
        })
    }
}

fn file(path: &str, change: Change, content: &str) -> ChangedFile {
    ChangedFile {
        path: path.into(),
        previous: None,
        change,
        content: Some(content.into()),
    }
}

fn diff_of(files: Vec<ChangedFile>) -> Diff {
    let blobs = files
        .iter()
        .map(|f| (f.path.clone(), Some(format!("blob-of-{}", f.path))))
        .collect();
    let text = files
        .iter()
        .map(|f| format!("diff of {}\n", f.path))
        .collect();
    Diff {
        changes: Changes {
            files,
            complete: true,
        },
        text,
        blobs,
    }
}

/// A change that no rule holds.
fn harmless() -> Diff {
    diff_of(vec![file(
        "crates/b42-board/src/render.rs",
        Change::Modified,
        "fn draw() {}",
    )])
}

fn migration(sql: &str) -> Diff {
    diff_of(vec![file(
        "crates/b42-store/migrations/0099_new.sql",
        Change::Added,
        sql,
    )])
}

fn pull_of(diff: Diff) -> Pull {
    Pull {
        head: HEAD.into(),
        own_repository: true,
        diff,
    }
}

#[derive(Default)]
struct Hub {
    /// Per item; any other item has a harmless pull request.
    pulls: HashMap<i64, Pull>,
    /// Items whose pull request cannot be read.
    unreadable: HashSet<i64>,
    /// Items whose head moved after the pull request was read.
    moved: HashSet<i64>,
    /// What a deploy brings.
    deploy: Option<Diff>,
    compared: Mutex<Vec<(String, String)>>,
}

impl GitHub for Hub {
    async fn pull(&self, item: i64, _thing: &Thing) -> anyhow::Result<Pull> {
        anyhow::ensure!(!self.unreadable.contains(&item), "GitHub is down");
        Ok(self
            .pulls
            .get(&item)
            .cloned()
            .unwrap_or_else(|| pull_of(harmless())))
    }

    async fn head(&self, item: i64, _thing: &Thing) -> anyhow::Result<String> {
        anyhow::ensure!(!self.unreadable.contains(&item), "GitHub is down");
        if self.moved.contains(&item) {
            return Ok("4444444moved".into());
        }
        Ok(self
            .pulls
            .get(&item)
            .map_or_else(|| HEAD.to_owned(), |p| p.head.clone()))
    }

    async fn compare(&self, base: &str, head: &str) -> anyhow::Result<Diff> {
        self.compared
            .lock()
            .unwrap()
            .push((base.into(), head.into()));
        Ok(self.deploy.clone().unwrap_or_else(harmless))
    }
}

struct Build(Option<&'static str>);

impl RunningBuild for Build {
    fn running(&self) -> Option<String> {
        self.0.map(str::to_owned)
    }
}

// ---- the database ----

#[derive(Debug, sqlx::FromRow)]
struct Record {
    period: i64,
    item_id: i64,
    asked: String,
    answer: String,
    note: Option<String>,
    why: String,
    undo: String,
    critical: bool,
    head: Option<String>,
    fingerprint: Option<String>,
    run_id: Option<i64>,
    review: Option<String>,
}

struct Db {
    pool: PgPool,
    repo: i64,
    next: Mutex<i32>,
    _schema: TestSchema,
}

impl Db {
    /// With auto mode off.
    async fn off() -> Db {
        let schema = TestSchema::create("decide").await;
        let pool = b42_store::connect(&schema.url).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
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

    async fn on() -> Db {
        let db = Db::off().await;
        switch::on(&db.pool, Some(HOUR)).await.unwrap();
        db
    }

    /// A number for an issue or a pull request that no other has.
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

    /// The `intent` or `cut` item of `feature`.
    async fn gate_of(&self, kind: &str, feature: i64) -> i64 {
        let item = self.item(kind, "a feature", GATE).await;
        self.hold_item("features", feature, item).await;
        item
    }

    async fn intent(&self) -> i64 {
        let feature = self.feature().await;
        self.gate_of("intent", feature).await
    }

    async fn cut(&self) -> i64 {
        let feature = self.feature().await;
        self.gate_of("cut", feature).await
    }

    /// The `retry` exception of `bug`.
    async fn retry_of(&self, bug: i64) -> i64 {
        let item = self.item("exception", "a bug", RETRY).await;
        self.hold_item("bugs", bug, item).await;
        item
    }

    async fn retry(&self) -> i64 {
        let bug = self.bug().await;
        self.retry_of(bug).await
    }

    async fn permission(&self) -> i64 {
        let run: i64 = sqlx::query_scalar(
            "insert into step_runs (bug_id, step, input_hash, status) \
             values ($1, 'fix', 'h', 'running') returning id",
        )
        .bind(self.bug().await)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        self.item("permission", &format!("run {run}"), PERMISSION)
            .await
    }

    async fn deploy(&self) -> i64 {
        let item = self.item("deploy", "demo", DEPLOY).await;
        // A commit is offered by one item only: the newest one takes it.
        sqlx::query("delete from deploy_offers")
            .execute(&self.pool)
            .await
            .unwrap();
        sqlx::query("insert into deploy_offers (inbox_item_id, sha) values ($1, $2)")
            .bind(item)
            .bind(OFFERED)
            .execute(&self.pool)
            .await
            .unwrap();
        item
    }

    async fn question_in(&self, path: &str) -> i64 {
        let item = self.item("decision", "a question", LETTERS).await;
        sqlx::query(
            "insert into decision_items \
             (inbox_item_id, repo_id, pr_number, path, q_id, open_count, total_count) \
             values ($1, $2, $3, $4, 'G4.Q6', 1, 1)",
        )
        .bind(item)
        .bind(self.repo)
        .bind(self.number())
        .bind(path)
        .execute(&self.pool)
        .await
        .unwrap();
        item
    }

    async fn question(&self) -> i64 {
        self.question_in("docs/proposals/p.md").await
    }

    /// The protected-path item of the queue entry of `bug`.
    async fn protected_of(&self, bug: i64) -> i64 {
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
        item
    }

    async fn protected(&self) -> i64 {
        let bug = self.bug().await;
        self.protected_of(bug).await
    }

    /// The item's answer, note and author column.
    async fn answer(&self, item: i64) -> (Option<String>, Option<String>, String) {
        sqlx::query_as("select answer, note, answered_by from inbox_items where id = $1")
            .bind(item)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn records(&self) -> Vec<Record> {
        sqlx::query_as(
            "select period, item_id, asked, answer, note, why, undo, critical, head, \
             fingerprint, run_id, review from auto_decisions order by number",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn record(&self, item: i64) -> Record {
        let mut found: Vec<Record> = self.records().await;
        found.retain(|r| r.item_id == item);
        assert_eq!(found.len(), 1, "one record of item {item}");
        found.remove(0)
    }

    /// The items left to the owner, with the period.
    async fn left(&self) -> Vec<(i64, i64)> {
        sqlx::query_as("select item_id, period from auto_left order by item_id, period")
            .fetch_all(&self.pool)
            .await
            .unwrap()
    }

    async fn is_left(&self, item: i64) -> bool {
        self.left().await.iter().any(|(i, _)| *i == item)
    }

    async fn assert_answered(&self, item: i64, option: &str) {
        let (answer, _, by) = self.answer(item).await;
        assert_eq!(answer.as_deref(), Some(option), "item {item}");
        assert_eq!(by, "bureau42", "item {item}");
        assert_eq!(self.record(item).await.answer, option, "item {item}");
        assert!(!self.is_left(item).await, "item {item}");
    }

    /// Open, without a record, and marked as left to the owner.
    async fn assert_left(&self, item: i64, what: &str) {
        assert_eq!(self.answer(item).await.0, None, "{what}");
        assert!(
            self.records().await.iter().all(|r| r.item_id != item),
            "{what}: no record"
        );
        assert!(self.is_left(item).await, "{what}: an auto_left row");
    }

    /// Nothing of a pass is stored.
    async fn assert_untouched(&self, what: &str) {
        assert!(self.records().await.is_empty(), "{what}: no record");
        assert!(self.left().await.is_empty(), "{what}: no auto_left row");
        let by_bureau42: i64 =
            sqlx::query_scalar("select count(*) from inbox_items where answered_by = 'bureau42'")
                .fetch_one(&self.pool)
                .await
                .unwrap();
        assert_eq!(by_bureau42, 0, "{what}: no answer");
    }

    async fn pass_with(&self, agent: &Agent, hub: &Hub) {
        pass(&self.pool, agent, hub, &Build(Some(RUNNING)))
            .await
            .unwrap();
    }

    async fn pass(&self, agent: &Agent) {
        self.pass_with(agent, &Hub::default()).await;
    }
}

// ---- nothing while off or held ----

#[tokio::test]
async fn f179_a_pass_does_nothing_while_auto_mode_was_never_switched_on() {
    let db = Db::off().await;
    db.intent().await;
    let agent = Agent::yes();
    db.pass(&agent).await;

    assert!(agent.asked().is_empty());
    db.assert_untouched("never on").await;
}

#[tokio::test]
async fn f179_a_pass_does_nothing_after_off_or_after_the_time_ran_out() {
    let db = Db::on().await;
    db.intent().await;
    db.item("stuck", "demo#7", &["ok"]).await;
    let agent = Agent::yes();

    switch::off(&db.pool).await.unwrap();
    db.pass(&agent).await;
    db.assert_untouched("switched off").await;

    switch::on(&db.pool, Some(HOUR)).await.unwrap();
    sqlx::query("update auto_mode set ends_at = statement_timestamp() - interval '1 second'")
        .execute(&db.pool)
        .await
        .unwrap();
    db.pass(&agent).await;
    db.assert_untouched("the time ran out").await;
    assert!(agent.asked().is_empty());
}

#[tokio::test]
async fn f179_a_pass_does_nothing_while_a_deploy_holds() {
    let db = Db::on().await;
    let item = db.intent().await;
    db.item("stuck", "demo#7", &["ok"]).await;
    let agent = Agent::yes();

    b42_store::hold::set(&db.pool, OFFERED).await.unwrap();
    db.pass(&agent).await;
    assert!(agent.asked().is_empty());
    db.assert_untouched("a deploy holds").await;

    b42_store::hold::lift(&db.pool).await.unwrap();
    db.pass(&agent).await;
    db.assert_answered(item, "approve").await;
}

// ---- which items ----

#[tokio::test]
async fn f179_a_pass_takes_up_to_three_open_items_oldest_first() {
    let db = Db::on().await;
    let items = [
        db.retry().await,
        db.permission().await,
        db.retry().await,
        db.intent().await,
        db.cut().await,
    ];

    let agent = Agent::yes();
    db.pass(&agent).await;
    assert_eq!(agent.asked(), items[..3]);
    for item in &items[3..] {
        assert_eq!(db.answer(*item).await.0, None);
    }

    let agent = Agent::yes();
    db.pass(&agent).await;
    assert_eq!(agent.asked(), items[3..]);
}

#[tokio::test]
async fn f179_an_item_the_owner_answered_is_not_taken() {
    let db = Db::on().await;
    let item = db.intent().await;
    b42_inbox::store::answer(&db.pool, item, "approve", None)
        .await
        .unwrap();
    let agent = Agent::yes();
    db.pass(&agent).await;

    assert!(agent.asked().is_empty());
    db.assert_untouched("answered already").await;
    assert_eq!(db.answer(item).await.2, "owner");
}

#[tokio::test]
async fn f179_an_item_that_waits_is_left_without_a_run_once_per_period() {
    let db = Db::on().await;
    let stuck = db.item("stuck", "demo#7", &["ok"]).await;
    let unheld = db.item("intent", "no record", GATE).await;
    let agent = Agent::yes();
    db.pass(&agent).await;
    db.pass(&agent).await;

    assert!(agent.asked().is_empty());
    db.assert_left(stuck, "a stuck notice").await;
    db.assert_left(unheld, "an item no record holds").await;
    assert_eq!(db.left().await, [(stuck, 1), (unheld, 1)]);

    switch::off(&db.pool).await.unwrap();
    switch::on(&db.pool, Some(HOUR)).await.unwrap();
    db.pass(&agent).await;
    assert_eq!(
        db.left().await,
        [(stuck, 1), (stuck, 2), (unheld, 1), (unheld, 2)]
    );
}

#[tokio::test]
async fn f179_left_items_do_not_keep_newer_ones_from_their_turn() {
    let db = Db::on().await;
    for n in 0..4 {
        db.item("stuck", &format!("demo#{n}"), &["ok"]).await;
    }
    let item = db.intent().await;
    let agent = Agent::yes();
    db.pass(&agent).await;
    db.pass(&agent).await;

    assert_eq!(agent.asked(), [item]);
    db.assert_answered(item, "approve").await;
}

// ---- each answer ----

#[tokio::test]
async fn f179_intent_and_cut_are_approved_and_recorded() {
    let db = Db::on().await;
    let intent = db.intent().await;
    let cut = db.cut().await;
    db.pass(&Agent::yes()).await;

    for item in [intent, cut] {
        db.assert_answered(item, "approve").await;
        let record = db.record(item).await;
        assert_eq!(record.period, 1);
        assert!(record.critical, "T1 and T2 are critical");
        assert_eq!(record.why, "the tests cover it");
        assert_eq!(record.head.as_deref(), Some(HEAD));
        assert_eq!(record.review, None);
        assert!(record.asked.contains("the title of the item"));
        assert!(record.asked.contains("the body of the item"));
    }
}

#[tokio::test]
async fn f179_intent_cut_and_a_protected_path_are_sent_back_with_the_note() {
    let db = Db::on().await;
    let items = [db.intent().await, db.cut().await, db.protected().await];
    db.pass(&Agent::says(proposal("send back"))).await;

    for item in items {
        db.assert_answered(item, "send back").await;
        let note = db.answer(item).await.1;
        assert_eq!(note.as_deref(), Some("please name the limit"));
        let record = db.record(item).await;
        assert_eq!(record.note.as_deref(), Some("please name the limit"));
        assert!(record.critical, "a send back of a gate is critical");
    }
}

#[tokio::test]
async fn f179_an_open_question_gets_an_offered_option_and_is_critical() {
    let db = Db::on().await;
    let item = db.question().await;
    db.pass(&Agent::says(proposal("A"))).await;

    db.assert_answered(item, "A").await;
    assert!(db.record(item).await.critical);
}

#[tokio::test]
async fn f179_a_protected_path_is_approved_for_the_diff_that_was_judged() {
    let db = Db::on().await;
    let item = db.protected().await;
    let agent = Agent::yes();
    db.pass(&agent).await;

    db.assert_answered(item, "approve").await;
    let record = db.record(item).await;
    assert!(record.critical);
    assert_eq!(record.head.as_deref(), Some(HEAD));
    let diff = harmless();
    let blobs: Vec<(&str, Option<&str>)> = diff
        .blobs
        .iter()
        .map(|(p, b)| (p.as_str(), b.as_deref()))
        .collect();
    assert_eq!(
        record.fingerprint,
        Some(b42_inbox::diff_fingerprint(&blobs))
    );
}

#[tokio::test]
async fn f179_a_deploy_that_adds_a_nullable_column_is_approved_and_names_the_build_before() {
    let db = Db::on().await;
    let item = db.deploy().await;
    let hub = Hub {
        deploy: Some(migration("alter table t add column c text;")),
        ..Hub::default()
    };
    db.pass_with(&Agent::yes(), &hub).await;

    db.assert_answered(item, "approve").await;
    let record = db.record(item).await;
    assert!(record.critical, "a deploy approval is critical");
    assert!(record.undo.contains("revert the merge"), "{}", record.undo);
    assert!(record.undo.contains(RUNNING), "{}", record.undo);
    assert_eq!(
        *hub.compared.lock().unwrap(),
        [(RUNNING.to_owned(), OFFERED.to_owned())]
    );
}

#[tokio::test]
async fn f179_a_retry_is_answered_and_not_critical() {
    let db = Db::on().await;
    let item = db.retry().await;
    db.pass(&Agent::yes()).await;

    db.assert_answered(item, "retry").await;
    assert!(!db.record(item).await.critical);
}

/// Bug #418: an undo of a `retry` puts the branch back to this head (SYS-98).
#[tokio::test]
async fn f179_a_retry_records_the_head_of_the_branch() {
    let db = Db::on().await;
    let item = db.retry().await;
    db.pass(&Agent::yes()).await;

    db.assert_answered(item, "retry").await;
    let record = db.record(item).await;
    assert_eq!(record.head.as_deref(), Some(HEAD));
    assert_eq!(record.fingerprint, None, "no diff was judged");
}

#[tokio::test]
async fn f179_a_run_permission_is_denied_with_a_note_and_not_critical() {
    let db = Db::on().await;
    let item = db.permission().await;
    db.pass(&Agent::yes()).await;

    db.assert_answered(item, "deny").await;
    let note = db.answer(item).await.1;
    assert_eq!(note.as_deref(), Some("please name the limit"));
    assert!(!db.record(item).await.critical);
}

#[tokio::test]
async fn f179_a_deny_without_a_note_is_not_written() {
    let db = Db::on().await;
    let missing = db.permission().await;
    let mut without = proposal("deny");
    without.as_object_mut().unwrap().remove("note");
    db.pass(&Agent::says(without)).await;
    db.assert_left(missing, "a deny with no note").await;

    let blank = db.permission().await;
    let mut empty = proposal("deny");
    empty["note"] = json!("  ");
    db.pass(&Agent::says(empty)).await;
    db.assert_left(blank, "a deny with a blank note").await;
}

#[tokio::test]
async fn f179_the_run_is_given_the_item_its_case_and_the_diff() {
    let db = Db::on().await;
    let item = db.protected().await;
    let agent = Agent::yes();
    db.pass(&agent).await;

    let requests = agent.requests.lock().unwrap();
    let request = &requests[0];
    assert_eq!(request.item.id, item);
    assert_eq!(request.item.title, "the title of the item");
    assert_eq!(request.item.body, "the body of the item");
    assert_eq!(request.classified.case, Case::ProtectedPath);
    assert_eq!(request.diff.as_ref().unwrap().text, harmless().text);
}

#[tokio::test]
async fn f179_the_record_names_the_deciding_run() {
    let db = Db::on().await;
    let run: i64 = sqlx::query_scalar(
        "insert into step_runs (step, input_hash, status) \
         values ('decide', 'h', 'succeeded') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let item = db.intent().await;
    let mut agent = Agent::yes();
    agent.run = Some(run);
    db.pass(&agent).await;

    assert_eq!(db.record(item).await.run_id, Some(run));
}

#[tokio::test]
async fn f179_code_adds_what_bureau42_will_do_to_undo() {
    let db = Db::on().await;
    let item = db.intent().await;
    db.pass(&Agent::yes()).await;

    let undo = db.record(item).await.undo;
    assert!(undo.contains("revert the merge"), "{undo}");
    assert!(
        undo.trim().len() > "revert the merge".len(),
        "nothing added: {undo}"
    );
}

// ---- the proposal ----

#[tokio::test]
async fn f179_an_answer_the_case_does_not_allow_leaves_the_item() {
    let db = Db::on().await;
    for (case, answer) in [
        ("intent", "drop"),
        ("cut", "drop"),
        ("protected", "drop"),
        ("deploy", "later"),
        ("deploy", "send back"),
        ("retry", "drop"),
        ("permission", "allow"),
        ("question", "C"),
        ("question", "cannot"),
        ("intent", "cannot"),
        ("intent", "retry"),
    ] {
        let item = match case {
            "intent" => db.intent().await,
            "cut" => db.cut().await,
            "protected" => db.protected().await,
            "deploy" => db.deploy().await,
            "retry" => db.retry().await,
            "permission" => db.permission().await,
            _ => db.question().await,
        };
        let agent = Agent::says(proposal(answer));
        db.pass(&agent).await;
        assert_eq!(agent.asked(), [item], "{case} {answer}");
        db.assert_left(item, &format!("{case} answered `{answer}`"))
            .await;
    }
}

#[tokio::test]
async fn f179_a_proposal_that_cannot_be_read_leaves_the_item() {
    let db = Db::on().await;
    for text in ["", "approve", "[\"approve\"]", "{\"answer\": \"appr"] {
        let item = db.intent().await;
        db.pass(&Agent::new(Reply::Text(text.into()))).await;
        db.assert_left(item, &format!("the proposal {text:?}"))
            .await;
    }
    let item = db.intent().await;
    let mut without = proposal("approve");
    without.as_object_mut().unwrap().remove("answer");
    db.pass(&Agent::says(without)).await;
    db.assert_left(item, "a proposal without an answer").await;
}

/// `proposal(answer)` with `field` missing, or holding `value`.
fn with(answer: &str, field: &str, value: Option<Value>) -> Value {
    let mut proposal = proposal(answer);
    match value {
        Some(value) => proposal[field] = value,
        None => {
            proposal.as_object_mut().unwrap().remove(field);
        }
    }
    proposal
}

#[tokio::test]
async fn f179_a_data_loss_that_is_not_none_leaves_a_deploy_and_a_protected_path() {
    let db = Db::on().await;
    for value in [
        Some(json!("high")),
        Some(json!("unknown")),
        Some(json!("low")),
        None,
    ] {
        for (protected, answer) in [(false, "approve"), (true, "approve"), (true, "send back")] {
            let item = if protected {
                db.protected().await
            } else {
                db.deploy().await
            };
            db.pass(&Agent::says(with(answer, "data_loss", value.clone())))
                .await;
            db.assert_left(item, &format!("data_loss {value:?}, {answer}"))
                .await;
        }
    }
}

#[tokio::test]
async fn f179_an_adr_or_str_change_that_is_not_ruled_out_leaves_the_item() {
    let db = Db::on().await;
    for value in [
        Some(json!("yes")),
        Some(json!("unknown")),
        Some(json!("maybe")),
        None,
    ] {
        for case in ["intent", "cut", "protected", "question"] {
            let (item, answer) = match case {
                "intent" => (db.intent().await, "approve"),
                "cut" => (db.cut().await, "send back"),
                "protected" => (db.protected().await, "approve"),
                _ => (db.question().await, "A"),
            };
            db.pass(&Agent::says(with(
                answer,
                "changes_adr_or_str",
                value.clone(),
            )))
            .await;
            db.assert_left(item, &format!("{case}, changes_adr_or_str {value:?}"))
                .await;
        }
    }
}

#[tokio::test]
async fn f179_unsure_or_not_undoable_makes_a_decision_critical() {
    let db = Db::on().await;
    for field in ["unsure", "not_undoable"] {
        for value in [Some(json!("yes")), Some(json!("perhaps")), None] {
            let retry = db.retry().await;
            db.pass(&Agent::says(with("retry", field, value.clone())))
                .await;
            assert!(db.record(retry).await.critical, "{field} {value:?}");

            let deny = db.permission().await;
            db.pass(&Agent::says(with("deny", field, value.clone())))
                .await;
            assert!(db.record(deny).await.critical, "{field} {value:?}");
        }
    }
}

#[tokio::test]
async fn f179_why_and_note_are_cut_and_stripped_of_control_characters() {
    let db = Db::on().await;
    let item = db.intent().await;
    let long = "x".repeat(1_000_000);
    let mut hostile = proposal("send back");
    hostile["why"] = json!(format!("because\u{1b}[31m\u{0}\u{7}\r of it {long}"));
    hostile["note"] = json!(format!("change\u{1b}[2J\u{0}\u{8}\r this {long}"));
    db.pass(&Agent::says(hostile)).await;

    db.assert_answered(item, "send back").await;
    let record = db.record(item).await;
    let note = db.answer(item).await.1.unwrap();
    assert_eq!(record.note.as_deref(), Some(note.as_str()));
    for (text, start) in [(&record.why, "because"), (&note, "change")] {
        assert!(text.starts_with(start));
        assert!(
            !text
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t'),
            "control characters are left"
        );
        assert!(text.len() < long.len(), "not cut: {} bytes", text.len());
    }
}

// ---- what the rules leave, also to an agent that approves all ----

#[tokio::test]
async fn f179_an_agent_that_approves_everything_leaves_every_item_of_the_rules_open() {
    let db = Db::on().await;
    let mut hub = Hub::default();
    let mut held: Vec<(i64, &str)> = Vec::new();

    let adr = || {
        diff_of(vec![file(
            "docs/arc42/09-decisions/ADR-0099-new.md",
            Change::Added,
            "# ADR",
        )])
    };
    let str_change = || {
        diff_of(vec![file(
            "docs/requirements/stakeholder.md",
            Change::Modified,
            "StR-200",
        )])
    };
    let protected_file = || {
        diff_of(vec![file(
            "crates/b42-queue/src/engine.rs",
            Change::Modified,
            "fn merge() {}",
        )])
    };
    let mut cut_list = harmless();
    cut_list.changes.complete = false;

    let item = db.intent().await;
    hub.pulls.insert(item, pull_of(str_change()));
    held.push((item, "a T1 that adds a StR"));
    let item = db.cut().await;
    hub.pulls.insert(item, pull_of(adr()));
    held.push((item, "a T2 that adds an ADR"));
    let item = db.intent().await;
    hub.pulls.insert(item, pull_of(cut_list.clone()));
    held.push((item, "a T1 with a cut file list"));
    let item = db.cut().await;
    hub.unreadable.insert(item);
    held.push((item, "a T2 whose file list cannot be read"));
    let item = db.question_in("docs/requirements/stakeholder.md").await;
    held.push((item, "a question in the stakeholder requirements"));
    let item = db
        .question_in("docs/arc42/09-decisions/ADR-0001-x.md")
        .await;
    held.push((item, "a question in an ADR"));
    for (diff, what) in [
        (protected_file(), "a protected file"),
        (adr(), "a protected path with an ADR"),
        (
            migration("drop table t;"),
            "a protected path that drops a table",
        ),
        (cut_list, "a protected path with a cut list"),
    ] {
        let item = db.protected().await;
        hub.pulls.insert(item, pull_of(diff));
        held.push((item, what));
    }
    let item = db.protected().await;
    let mut elsewhere = pull_of(harmless());
    elsewhere.own_repository = false;
    hub.pulls.insert(item, elsewhere);
    held.push((item, "a protected path in another repository"));
    let item = db.protected().await;
    hub.unreadable.insert(item);
    held.push((item, "a protected path that cannot be read"));
    hub.deploy = Some(migration("alter table t drop column c;"));
    held.push((db.deploy().await, "a deploy that drops a column"));

    let agent = Agent::yes();
    for _ in 0..held.len() {
        db.pass_with(&agent, &hub).await;
    }

    assert!(agent.asked().is_empty(), "no run: {:?}", agent.asked());
    for (item, what) in held {
        db.assert_left(item, what).await;
    }
}

#[tokio::test]
async fn f179_a_deploy_from_an_unknown_build_is_left_without_a_run() {
    let db = Db::on().await;
    let item = db.deploy().await;
    let agent = Agent::yes();
    pass(&db.pool, &agent, &Hub::default(), &Build(None))
        .await
        .unwrap();

    assert!(agent.asked().is_empty());
    db.assert_left(item, "a deploy with no known running build")
        .await;
}

#[tokio::test]
async fn f179_a_diff_over_400_000_characters_is_not_run() {
    let db = Db::on().await;
    let over = db.protected().await;
    let within = db.protected().await;
    let deploy = db.deploy().await;
    let mut hub = Hub::default();
    for (item, chars) in [(over, 400_001), (within, 400_000)] {
        let mut diff = harmless();
        // Two bytes each: characters count, not bytes.
        diff.text = "é".repeat(chars);
        hub.pulls.insert(item, pull_of(diff));
    }
    let mut large = harmless();
    large.text = "x".repeat(400_001);
    hub.deploy = Some(large);
    let agent = Agent::yes();
    db.pass_with(&agent, &hub).await;

    assert_eq!(agent.asked(), [within]);
    db.assert_answered(within, "approve").await;
    db.assert_left(over, "a diff over the limit").await;
    db.assert_left(deploy, "a deploy diff over the limit").await;
}

// ---- once only ----

#[tokio::test]
async fn f179_one_thing_is_retried_at_most_once_each_time_auto_mode_is_on() {
    let db = Db::on().await;
    let bug = db.bug().await;
    let first = db.retry_of(bug).await;
    let agent = Agent::yes();
    db.pass(&agent).await;
    db.assert_answered(first, "retry").await;

    // Also after the end moved: that is the same time.
    switch::on(&db.pool, Some(HOUR)).await.unwrap();
    let second = db.retry_of(bug).await;
    let other = db.retry().await;
    let agent = Agent::yes();
    db.pass(&agent).await;
    assert_eq!(agent.asked(), [other]);
    db.assert_left(second, "a second retry of one bug").await;
    db.assert_answered(other, "retry").await;

    switch::off(&db.pool).await.unwrap();
    switch::on(&db.pool, Some(HOUR)).await.unwrap();
    let third = db.retry_of(bug).await;
    db.pass(&Agent::yes()).await;
    db.assert_answered(third, "retry").await;
    assert_eq!(db.record(third).await.period, 2);
}

#[tokio::test]
async fn f179_one_step_is_sent_back_at_most_once_each_time_auto_mode_is_on() {
    let db = Db::on().await;
    let feature = db.feature().await;
    let bug = db.bug().await;
    let send_back = Agent::says(proposal("send back"));
    let intent = db.gate_of("intent", feature).await;
    let fix = db.protected_of(bug).await;
    db.pass(&send_back).await;
    db.assert_answered(intent, "send back").await;
    db.assert_answered(fix, "send back").await;

    let again = db.gate_of("intent", feature).await;
    let fix_again = db.protected_of(bug).await;
    let agent = Agent::says(proposal("send back"));
    db.pass(&agent).await;
    assert!(agent.asked().is_empty(), "no run past the limit");
    db.assert_left(again, "a second send back of an intent")
        .await;
    db.assert_left(fix_again, "a second send back of a fix")
        .await;

    // Another step of the same feature, and the same step of another feature.
    let cut = db.gate_of("cut", feature).await;
    let other = db.intent().await;
    db.pass(&Agent::says(proposal("send back"))).await;
    db.assert_answered(cut, "send back").await;
    db.assert_answered(other, "send back").await;

    switch::off(&db.pool).await.unwrap();
    switch::on(&db.pool, Some(HOUR)).await.unwrap();
    let later = db.gate_of("intent", feature).await;
    db.pass(&Agent::says(proposal("send back"))).await;
    db.assert_answered(later, "send back").await;
}

// ---- failures ----

#[tokio::test]
async fn f179_a_run_refused_by_the_usage_guard_or_limit_leaves_no_row() {
    let db = Db::on().await;
    let item = db.intent().await;
    let agent = Agent::new(Reply::Refused);
    db.pass(&agent).await;

    assert_eq!(agent.asked(), [item]);
    assert_eq!(db.answer(item).await.0, None);
    db.assert_untouched("a refused run").await;

    db.pass(&Agent::yes()).await;
    db.assert_answered(item, "approve").await;
}

#[tokio::test]
async fn f179_a_run_that_failed_leaves_the_item_to_the_owner() {
    let db = Db::on().await;
    let item = db.intent().await;
    let agent = Agent::new(Reply::Fail);
    db.pass(&agent).await;
    db.pass(&agent).await;

    assert_eq!(agent.asked(), [item], "one run only");
    db.assert_left(item, "a failed run").await;
}

#[tokio::test]
async fn f179_intent_and_cut_are_not_answered_when_the_head_moved() {
    let db = Db::on().await;
    let intent = db.intent().await;
    let cut = db.cut().await;
    let hub = Hub {
        moved: HashSet::from([intent, cut]),
        ..Hub::default()
    };
    db.pass_with(&Agent::yes(), &hub).await;

    assert_eq!(db.answer(intent).await.0, None);
    assert_eq!(db.answer(cut).await.0, None);
    assert!(db.records().await.is_empty());
}

// ---- the write ----

#[tokio::test]
async fn f179_the_owners_answer_during_the_run_wins() {
    let db = Db::on().await;
    let item = db.intent().await;
    let mut agent = Agent::yes();
    agent.during = Some((During::Owner("drop"), db.pool.clone()));
    db.pass(&agent).await;

    assert_eq!(agent.asked(), [item]);
    let (answer, note, by) = db.answer(item).await;
    assert_eq!(answer.as_deref(), Some("drop"));
    assert_eq!(note.as_deref(), Some("mine"));
    assert_eq!(by, "owner");
    db.assert_untouched("the owner was first").await;
}

#[tokio::test]
async fn f179_a_run_still_deciding_when_auto_mode_ends_answers_nothing() {
    for during in [During::Off, During::End] {
        let db = Db::on().await;
        let item = db.intent().await;
        let mut agent = Agent::yes();
        agent.during = Some((during, db.pool.clone()));
        db.pass(&agent).await;

        assert_eq!(agent.asked(), [item]);
        assert_eq!(db.answer(item).await.0, None);
        db.assert_untouched("ended during the run").await;
    }
}

#[tokio::test]
async fn f179_no_answer_stands_without_its_record() {
    let db = Db::on().await;
    let item = db.intent().await;
    sqlx::query("alter table auto_decisions add constraint refuse_all check (false)")
        .execute(&db.pool)
        .await
        .unwrap();
    let agent = Agent::yes();
    // The pass may report the failed write or swallow it.
    let _ = pass(&db.pool, &agent, &Hub::default(), &Build(Some(RUNNING))).await;

    assert_eq!(agent.asked(), [item]);
    assert_eq!(db.answer(item).await.0, None);
}
