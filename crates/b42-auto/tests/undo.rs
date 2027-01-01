//! Shared undo behavior for the lanes (ADR-0034).

use anyhow::Result;
use b42_auto::classify::Thing;
use b42_auto::decide::{Decider, Diff, GitHub, Outcome, Pull, Request, RunningBuild, pass};
use b42_auto::rules::Changes;
use b42_auto::undo::{Containers, MergedPull, Revert, Reverter, Work, carry, open};
use b42_auto::{review, switch};
use b42_testdb::TestSchema;
use sqlx::PgPool;
use std::sync::Mutex;
use std::time::Duration;

struct Db {
    pool: PgPool,
    repo: i64,
    _schema: TestSchema,
}

impl Db {
    async fn new() -> Self {
        let schema = TestSchema::create("undo_core").await;
        let pool = PgPool::connect(&schema.url).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
        let repo = sqlx::query_scalar(
            "insert into repos (name, github) values ('demo', 'o/r') returning id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        Self {
            pool,
            repo,
            _schema: schema,
        }
    }

    async fn feature(&self, issue: i32) -> i64 {
        sqlx::query_scalar(
            "insert into features (repo_id, issue_number, title, state)
             values ($1, $2, 'Example feature', 'shaped') returning id",
        )
        .bind(self.repo)
        .bind(issue)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn item(&self, kind: &str, title: &str) -> i64 {
        sqlx::query_scalar(
            "insert into inbox_items (kind, subject, title, options, repo_id)
             values ($1, 'Example feature', $2, array['approve','send back','drop'], $3) returning id",
        )
        .bind(kind).bind(title).bind(self.repo).fetch_one(&self.pool).await.unwrap()
    }

    async fn intent(&self, feature: i64) -> i64 {
        let item = self.item("intent", "Approve the intent").await;
        sqlx::query("update features set inbox_item_id = $1 where id = $2")
            .bind(item)
            .bind(feature)
            .execute(&self.pool)
            .await
            .unwrap();
        item
    }

    async fn record_approval(&self, feature: i64) -> i64 {
        let item = self.intent(feature).await;
        let mut conn = self.pool.acquire().await.unwrap();
        b42_inbox::store::answer_as_bureau42(&mut conn, item, "approve", None)
            .await
            .unwrap();
        sqlx::query_scalar(
            "insert into auto_decisions (period, item_id, item_case, thing, asked, answer,
                why, undo, critical)
             values (1, $1, 'intent', $2, 'Approve the intent', 'approve',
                'The tests cover it', 'Revert the merge', true) returning number",
        )
        .bind(item)
        .bind(format!("feature {feature}"))
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn requested_undo(&self) -> (Thing, i64) {
        let feature = self.feature(219).await;
        let decision = self.record_approval(feature).await;
        review::undo(&self.pool, decision).await.unwrap();
        (Thing::Feature(feature), decision)
    }

    async fn entry(&self, pr: i32, state: &str, branch: &str) -> i64 {
        sqlx::query_scalar(
            "insert into queue_entries (repo_id, pr_number, state, branch)
             values ($1, $2, $3, $4) returning id",
        )
        .bind(self.repo)
        .bind(pr)
        .bind(state)
        .bind(branch)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn answer(&self, item: i64) -> Option<String> {
        sqlx::query_scalar("select answer from inbox_items where id = $1")
            .bind(item)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn state(&self, entry: i64) -> String {
        sqlx::query_scalar("select state from queue_entries where id = $1")
            .bind(entry)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn carry(&self, decision: i64, work: &Work, ports: &Ports) {
        carry(&self.pool, self.repo, decision, work, ports, ports)
            .await
            .unwrap();
    }

    async fn assert_exception(&self, thing: &Thing, decision: i64, reason: &str) {
        assert_eq!(
            open(&self.pool, thing).await.unwrap(),
            None,
            "undo is finished"
        );
        let (failure,): (String,) =
            sqlx::query_as("select failure from auto_undos where decision = $1")
                .bind(decision)
                .fetch_one(&self.pool)
                .await
                .unwrap();
        assert!(failure.to_lowercase().contains(reason), "{failure}");
        let items: Vec<(String, String)> = sqlx::query_as(
            "select title, body from inbox_items where kind = 'exception' and answer is null",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap();
        assert_eq!(items.len(), 1, "one Inbox exception for the failed undo");
        let (title, body) = &items[0];
        assert!(
            format!("{title}\n{body}").to_lowercase().contains(reason),
            "{title}\n{body}"
        );
    }
}

#[derive(Clone, Copy)]
enum Reply {
    Conflict,
    AppliedMigration,
    Open,
}

struct Ports {
    reply: Option<Reply>,
    removed: Mutex<Vec<String>>,
    reverts: Mutex<Vec<(i64, Vec<i32>)>>,
    stopped_before_revert: Option<(PgPool, i64, i64)>,
}

impl Ports {
    fn new(reply: Option<Reply>) -> Self {
        Self {
            reply,
            removed: Mutex::default(),
            reverts: Mutex::default(),
            stopped_before_revert: None,
        }
    }
}

impl Containers for Ports {
    async fn remove(&self, container: &str) -> Result<()> {
        self.removed.lock().unwrap().push(container.into());
        Ok(())
    }
}

impl Reverter for Ports {
    async fn revert(&self, decision: i64, merged: &[MergedPull]) -> Result<Revert> {
        if let Some((db, entry, item)) = &self.stopped_before_revert {
            let stopped: (bool, bool) = sqlx::query_as(
                "select e.state = 'cancelled', i.answer is not null
                 from queue_entries e, inbox_items i where e.id = $1 and i.id = $2",
            )
            .bind(entry)
            .bind(item)
            .fetch_one(db)
            .await?;
            assert_eq!(
                stopped,
                (true, true),
                "stop queued work before preparing the revert"
            );
            assert_eq!(*self.removed.lock().unwrap(), ["bureau42-run-219"]);
        }
        self.reverts
            .lock()
            .unwrap()
            .push((decision, merged.iter().map(|pr| pr.number).collect()));
        Ok(match self.reply.expect("there is work to revert") {
            Reply::Conflict => Revert::Conflict("conflict in src/example.rs".into()),
            Reply::AppliedMigration => {
                Revert::AppliedMigration("migration 0045 has already run".into())
            }
            Reply::Open => Revert::Opened(37),
        })
    }
}

fn merged_work() -> Work {
    Work {
        merged: vec![MergedPull {
            number: 12,
            sha: "merged-sha".into(),
        }],
        ..Work::default()
    }
}

#[tokio::test]
async fn an_open_undo_is_found_for_its_thing() {
    let db = Db::new().await;
    let (thing, decision) = db.requested_undo().await;
    let unrelated = Thing::Feature(db.feature(220).await);

    assert_eq!(open(&db.pool, &thing).await.unwrap(), Some(decision));
    assert_eq!(open(&db.pool, &unrelated).await.unwrap(), None);
}

#[tokio::test]
async fn undo_stops_unmerged_work_by_cancelling_its_queue_closing_its_items_and_removing_its_container()
 {
    let db = Db::new().await;
    let (_, decision) = db.requested_undo().await;
    let entry = db.entry(12, "queued", "story/219/fix").await;
    let unrelated_entry = db.entry(13, "queued", "story/220/fix").await;
    let step = db.item("exception", "Work needs attention").await;
    let approval = db.item("exception", "Protected paths").await;
    let unrelated_item = db
        .item("exception", "Another feature needs attention")
        .await;
    sqlx::query("update queue_entries set ask_item_id = $1 where id = $2")
        .bind(approval)
        .bind(entry)
        .execute(&db.pool)
        .await
        .unwrap();

    let ports = Ports::new(None);
    db.carry(
        decision,
        &Work {
            queue_entry: Some(entry),
            items: vec![step, approval],
            container: Some("bureau42-run-219".into()),
            ..Work::default()
        },
        &ports,
    )
    .await;

    assert_eq!(db.state(entry).await, "cancelled");
    for item in [step, approval] {
        assert!(db.answer(item).await.is_some(), "item {item} is closed");
    }
    assert_eq!(*ports.removed.lock().unwrap(), ["bureau42-run-219"]);
    assert!(ports.reverts.lock().unwrap().is_empty());
    assert_eq!(db.state(unrelated_entry).await, "queued");
    assert_eq!(db.answer(unrelated_item).await, None);
}

async fn cannot_prepare_revert(reply: Reply, reason: &str) {
    let db = Db::new().await;
    let (thing, decision) = db.requested_undo().await;
    let original = db.entry(12, "merged", "story/219/fix").await;
    let queued = db.entry(13, "queued", "story/219/next").await;
    let item = db.item("exception", "Work needs attention").await;
    let mut ports = Ports::new(Some(reply));
    ports.stopped_before_revert = Some((db.pool.clone(), queued, item));
    let work = Work {
        queue_entry: Some(queued),
        items: vec![item],
        container: Some("bureau42-run-219".into()),
        ..merged_work()
    };

    db.carry(decision, &work, &ports).await;

    assert_eq!(*ports.reverts.lock().unwrap(), [(decision, vec![12])]);
    assert_eq!(db.state(original).await, "merged");
    let entries: i64 =
        sqlx::query_scalar("select count(*) from queue_entries where branch like 'undo/%'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(entries, 0, "an unsafe revert never enters the queue");
    db.assert_exception(&thing, decision, reason).await;
}

#[tokio::test]
async fn a_revert_conflict_ends_the_undo_in_an_inbox_exception() {
    cannot_prepare_revert(Reply::Conflict, "conflict").await;
}

#[tokio::test]
async fn a_migration_that_has_run_ends_the_undo_in_an_inbox_exception() {
    cannot_prepare_revert(Reply::AppliedMigration, "0045").await;
}

async fn queued_revert_failed(owner_answer: Option<&str>, detail: &str, reason: &str) {
    let db = Db::new().await;
    let (thing, decision) = db.requested_undo().await;
    let original = db.entry(12, "merged", "story/219/fix").await;
    let ports = Ports::new(Some(Reply::Open));
    let work = merged_work();
    db.carry(decision, &work, &ports).await;
    let branch = format!("undo/{decision}");
    let (entry, pr, state): (i64, i32, String) = sqlx::query_as(
        "select id, pr_number, state from queue_entries where repo_id = $1 and branch = $2",
    )
    .bind(db.repo)
    .bind(&branch)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!((pr, state.as_str()), (37, "queued"));

    // The queue writes these results. Its tests drive the forge and owner side of the gate.
    let item = if let Some(answer) = owner_answer {
        let item = db.item("exception", "Protected paths in the revert").await;
        let note = (answer == "send back").then_some("Keep the existing behavior");
        b42_inbox::store::answer(&db.pool, item, answer, note)
            .await
            .unwrap();
        Some(item)
    } else {
        None
    };
    sqlx::query(
        "update queue_entries set state = 'failed', detail = $1, ask_item_id = $2 where id = $3",
    )
    .bind(detail)
    .bind(item)
    .bind(entry)
    .execute(&db.pool)
    .await
    .unwrap();
    db.carry(decision, &work, &ports).await;

    assert_eq!(*ports.reverts.lock().unwrap(), [(decision, vec![12])]);
    assert_eq!(db.state(original).await, "merged");
    assert_eq!(db.state(entry).await, "failed");
    db.assert_exception(&thing, decision, reason).await;
}

#[tokio::test]
async fn red_ci_on_the_revert_ends_the_undo_in_an_inbox_exception() {
    queued_revert_failed(None, "checks failed: rust", "rust").await;
}

#[tokio::test]
async fn sending_back_the_revert_ends_the_undo_in_an_inbox_exception() {
    queued_revert_failed(
        Some("send back"),
        "sent back by the owner: Keep the existing behavior",
        "back",
    )
    .await;
}

#[tokio::test]
async fn dropping_the_revert_ends_the_undo_in_an_inbox_exception() {
    queued_revert_failed(Some("drop"), "dropped by the owner", "drop").await;
}

struct Agent {
    seen: Mutex<Vec<i64>>,
    request_during_run: Option<(PgPool, i64)>,
}

impl Decider for Agent {
    async fn decide(&self, request: &Request) -> Result<Outcome> {
        self.seen.lock().unwrap().push(request.item.id);
        if let Some((pool, decision)) = &self.request_during_run {
            review::undo(pool, *decision).await?;
        }
        Ok(Outcome::Proposal {
            text: serde_json::json!({
                "answer": "approve",
                "why": "The tests cover it",
                "undo": "Revert the merge",
                "unsure": "no",
                "not_undoable": "no",
                "changes_adr_or_str": "no"
            })
            .to_string(),
            run: None,
        })
    }
}

struct GitHubAndBuild;

impl GitHub for GitHubAndBuild {
    async fn pull(&self, _: i64, _: &Thing) -> Result<Pull> {
        Ok(Pull {
            head: "judged-head".into(),
            own_repository: true,
            diff: Diff {
                changes: Changes {
                    complete: true,
                    files: vec![],
                },
                text: String::new(),
                blobs: vec![],
            },
        })
    }

    async fn head(&self, _: i64, _: &Thing) -> Result<String> {
        Ok("judged-head".into())
    }

    async fn compare(&self, _: &str, _: &str) -> Result<Diff> {
        panic!("this pass only sees intent items")
    }
}

impl RunningBuild for GitHubAndBuild {
    fn running(&self) -> Option<String> {
        None
    }
}

async fn assert_no_answer(db: &Db, item: i64) {
    assert_eq!(db.answer(item).await, None);
    let written: bool =
        sqlx::query_scalar("select exists (select 1 from auto_decisions where item_id = $1)")
            .bind(item)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert!(
        !written,
        "the pass recorded a decision for an item with an open undo"
    );
}

#[tokio::test]
async fn the_pass_skips_a_thing_with_an_open_undo_and_answers_unrelated_work() {
    let db = Db::new().await;
    switch::on(&db.pool, Some(Duration::from_secs(3600)))
        .await
        .unwrap();
    let (Thing::Feature(feature), _) = db.requested_undo().await else {
        unreachable!()
    };
    let held = db.intent(feature).await;
    let unrelated = db.intent(db.feature(220).await).await;
    let agent = Agent {
        seen: Mutex::default(),
        request_during_run: None,
    };

    pass(&db.pool, &agent, &GitHubAndBuild, &GitHubAndBuild)
        .await
        .unwrap();

    assert_no_answer(&db, held).await;
    assert_eq!(db.answer(unrelated).await.as_deref(), Some("approve"));
    assert_eq!(*agent.seen.lock().unwrap(), [unrelated]);
}

#[tokio::test]
async fn the_pass_writes_no_answer_when_an_undo_is_requested_during_the_deciding_run() {
    let db = Db::new().await;
    switch::on(&db.pool, Some(Duration::from_secs(3600)))
        .await
        .unwrap();
    let feature = db.feature(219).await;
    let prior = db.record_approval(feature).await;
    let item = db.intent(feature).await;
    let agent = Agent {
        seen: Mutex::default(),
        request_during_run: Some((db.pool.clone(), prior)),
    };

    pass(&db.pool, &agent, &GitHubAndBuild, &GitHubAndBuild)
        .await
        .unwrap();

    assert_eq!(*agent.seen.lock().unwrap(), [item]);
    assert_no_answer(&db, item).await;
}

// ---- an item raised again after a carried-out undo (#419, SYS-98) ----

const GATE: &[&str] = &["approve", "send back", "drop"];
const RETRY: &[&str] = &["retry", "drop"];
const LETTERS: &[&str] = &["B", "A"];

/// Would give the undone answer a second time.
struct Again(&'static str);

impl Decider for Again {
    async fn decide(&self, _: &Request) -> Result<Outcome> {
        Ok(Outcome::Proposal {
            text: serde_json::json!({
                "answer": self.0,
                "why": "The tests cover it",
                "undo": "Revert the merge",
                "unsure": "no",
                "not_undoable": "no",
                "changes_adr_or_str": "no"
            })
            .to_string(),
            run: None,
        })
    }
}

impl Db {
    async fn open_item(&self, kind: &str, options: &[&str]) -> i64 {
        sqlx::query_scalar(
            "insert into inbox_items (kind, subject, title, options, repo_id)
             values ($1, 'subject', 'title', $2, $3) returning id",
        )
        .bind(kind)
        .bind(options)
        .bind(self.repo)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    /// Make `item` the one that the record in `table` with `key` = `id` holds.
    async fn hold(&self, table: &str, key: &str, id: i64, item: i64) {
        sqlx::query(&format!(
            "update {table} set inbox_item_id = $1 where {key} = $2"
        ))
        .bind(item)
        .bind(id)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// bureau42 answers `item`, the owner undoes that and the undo is carried out.
    async fn answered_and_undone(&self, item: i64, case: &str, thing: &str, answer: &str) {
        let mut conn = self.pool.acquire().await.unwrap();
        b42_inbox::store::answer_as_bureau42(&mut conn, item, answer, None)
            .await
            .unwrap();
        drop(conn);
        let decision: i64 = sqlx::query_scalar(
            "insert into auto_decisions (period, item_id, item_case, thing, asked, answer,
                why, undo, critical)
             values (1, $1, $2, $3, 'asked', $4, 'why', 'undo', true) returning number",
        )
        .bind(item)
        .bind(case)
        .bind(thing)
        .bind(answer)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        review::undo(&self.pool, decision).await.unwrap();
        self.carry(decision, &Work::default(), &Ports::new(None))
            .await;
        let state: String = sqlx::query_scalar("select state from auto_undos where decision = $1")
            .bind(decision)
            .fetch_one(&self.pool)
            .await
            .unwrap();
        assert_eq!(state, "done", "the undo is carried out");
    }

    /// The pass leaves the item raised again, says why, and the owner's answer is taken.
    async fn assert_left_to_the_owner(&self, item: i64, answer: &'static str) {
        pass(&self.pool, &Again(answer), &GitHubAndBuild, &GitHubAndBuild)
            .await
            .unwrap();

        assert_no_answer(self, item).await;
        let why: Option<String> =
            sqlx::query_scalar("select why from auto_left where item_id = $1")
                .bind(item)
                .fetch_optional(&self.pool)
                .await
                .unwrap();
        let why = why.expect("the item is left to the owner (auto_left)");
        assert!(
            why.contains("undo") || why.contains("undid"),
            "the reason names the undo: {why}"
        );

        b42_inbox::store::answer(&self.pool, item, answer, None)
            .await
            .unwrap();
        assert_eq!(self.answer(item).await.as_deref(), Some(answer));
    }

    /// A later period, in which the once-only retry limit of the first is not in the way.
    async fn switch_off_and_on(&self) {
        switch::off(&self.pool).await.unwrap();
        switch::on(&self.pool, Some(Duration::from_secs(3600)))
            .await
            .unwrap();
    }

    async fn auto_on() -> Self {
        let db = Self::new().await;
        switch::on(&db.pool, Some(Duration::from_secs(3600)))
            .await
            .unwrap();
        db
    }
}

#[tokio::test]
async fn the_pass_leaves_a_bug_item_raised_again_after_an_undo_to_the_owner() {
    let db = Db::auto_on().await;
    let bug: i64 = sqlx::query_scalar(
        "insert into bugs (repo_id, issue_number, title, state)
         values ($1, 7, 'a bug', 'exception') returning id",
    )
    .bind(db.repo)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let first = db.open_item("exception", RETRY).await;
    db.hold("bugs", "id", bug, first).await;
    db.answered_and_undone(first, "retry", &format!("bug {bug}"), "retry")
        .await;

    let again = db.open_item("exception", RETRY).await;
    db.hold("bugs", "id", bug, again).await;
    db.switch_off_and_on().await;

    db.assert_left_to_the_owner(again, "retry").await;
}

#[tokio::test]
async fn the_pass_leaves_a_feature_item_raised_again_after_an_undo_to_the_owner() {
    let db = Db::auto_on().await;
    let feature = db.feature(219).await;
    let first = db.open_item("intent", GATE).await;
    db.hold("features", "id", feature, first).await;
    db.answered_and_undone(first, "intent", &format!("feature {feature}"), "approve")
        .await;

    let again = db.open_item("intent", GATE).await;
    db.hold("features", "id", feature, again).await;

    db.assert_left_to_the_owner(again, "approve").await;
}

#[tokio::test]
async fn the_pass_leaves_a_story_item_raised_again_after_an_undo_to_the_owner() {
    let db = Db::auto_on().await;
    let feature = db.feature(219).await;
    sqlx::query(
        "insert into stories (feature_id, story_id, n, position, title, paths, spec)
         values ($1, 'a-story', 1, 0, 'a story', array['src/**'], 'spec')",
    )
    .bind(feature)
    .execute(&db.pool)
    .await
    .unwrap();
    let first = db.open_item("exception", RETRY).await;
    db.hold("stories", "feature_id", feature, first).await;
    let thing = format!("story {feature}/a-story");
    db.answered_and_undone(first, "retry", &thing, "retry")
        .await;

    let again = db.open_item("exception", RETRY).await;
    db.hold("stories", "feature_id", feature, again).await;
    db.switch_off_and_on().await;

    db.assert_left_to_the_owner(again, "retry").await;
}

#[tokio::test]
async fn the_pass_leaves_an_accept_item_raised_again_after_an_undo_to_the_owner() {
    let db = Db::auto_on().await;
    let feature = db.feature(219).await;
    sqlx::query("insert into accepts (feature_id, state) values ($1, 'exception')")
        .bind(feature)
        .execute(&db.pool)
        .await
        .unwrap();
    let first = db.open_item("exception", RETRY).await;
    db.hold("accepts", "feature_id", feature, first).await;
    let thing = format!("acceptance {feature}");
    db.answered_and_undone(first, "retry", &thing, "retry")
        .await;

    let again = db.open_item("exception", RETRY).await;
    db.hold("accepts", "feature_id", feature, again).await;
    db.switch_off_and_on().await;

    db.assert_left_to_the_owner(again, "retry").await;
}

#[tokio::test]
async fn the_pass_leaves_a_decision_item_raised_again_after_an_undo_to_the_owner() {
    let db = Db::auto_on().await;
    let ask = async |item: i64| {
        sqlx::query(
            "insert into decision_items
             (inbox_item_id, repo_id, pr_number, path, q_id, open_count, total_count)
             values ($1, $2, 12, 'docs/proposals/p.md', 'G4.Q6', 1, 1)",
        )
        .bind(item)
        .bind(db.repo)
        .execute(&db.pool)
        .await
        .unwrap();
    };
    let first = db.open_item("decision", LETTERS).await;
    ask(first).await;
    let thing = format!("question {}#12 docs/proposals/p.md G4.Q6", db.repo);
    db.answered_and_undone(first, "question", &thing, "A").await;

    // As after an undo: the old row goes, and the open question is a new item.
    sqlx::query("delete from decision_items where inbox_item_id = $1")
        .bind(first)
        .execute(&db.pool)
        .await
        .unwrap();
    let again = db.open_item("decision", LETTERS).await;
    ask(again).await;

    db.assert_left_to_the_owner(again, "A").await;
}
