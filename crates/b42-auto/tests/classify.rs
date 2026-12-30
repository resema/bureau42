//! F179 story `classify`: say what an open item is, and leave everything else to the owner.

use b42_auto::classify::{Case, Class, Classified, Thing, classify};
use b42_testdb::TestSchema;
use sqlx::PgPool;

const GATE: &[&str] = &["approve", "send back", "drop"];
const RETRY: &[&str] = &["retry", "drop"];

struct Db {
    pool: PgPool,
    repo: i64,
    _schema: TestSchema,
}

impl Db {
    async fn new() -> Db {
        let schema = TestSchema::create("classify").await;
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
            _schema: schema,
        }
    }

    async fn item(&self, kind: &str, subject: &str, options: &[&str]) -> i64 {
        self.item_with_text(kind, subject, "a title", "a body", options)
            .await
    }

    async fn item_with_text(
        &self,
        kind: &str,
        subject: &str,
        title: &str,
        body: &str,
        options: &[&str],
    ) -> i64 {
        sqlx::query_scalar(
            "insert into inbox_items (kind, subject, title, body, options, repo_id) \
             values ($1, $2, $3, $4, $5, $6) returning id",
        )
        .bind(kind)
        .bind(subject)
        .bind(title)
        .bind(body)
        .bind(options)
        .bind(self.repo)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn bug(&self, issue: i32, state: &str) -> i64 {
        sqlx::query_scalar(
            "insert into bugs (repo_id, issue_number, title, state) \
             values ($1, $2, 'a bug', $3) returning id",
        )
        .bind(self.repo)
        .bind(issue)
        .bind(state)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn feature(&self, issue: i32, state: &str) -> i64 {
        sqlx::query_scalar(
            "insert into features (repo_id, issue_number, title, state) \
             values ($1, $2, 'a feature', $3) returning id",
        )
        .bind(self.repo)
        .bind(issue)
        .bind(state)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn story(&self, feature: i64, story: &str, state: &str) {
        sqlx::query(
            "insert into stories (feature_id, story_id, position, title, paths, spec, state) \
             values ($1, $2, 0, 'a story', '{src/**}', 'spec', $3)",
        )
        .bind(feature)
        .bind(story)
        .bind(state)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn accept(&self, feature: i64, state: &str) {
        sqlx::query("insert into accepts (feature_id, state) values ($1, $2)")
            .bind(feature)
            .bind(state)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    /// A queue entry that waits for the answer of `ask_item`, if any.
    async fn entry(&self, pr: i32, branch: &str, ask_item: Option<i64>) -> i64 {
        sqlx::query_scalar(
            "insert into queue_entries (repo_id, pr_number, branch, state, ask_item_id) \
             values ($1, $2, $3, 'queued', $4) returning id",
        )
        .bind(self.repo)
        .bind(pr)
        .bind(branch)
        .bind(ask_item)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    /// The protected-path item of a new queue entry, as the queue raises it.
    async fn protected(&self, pr: i32, branch: &str) -> (i64, i64) {
        let item = self.item("exception", "a subject", GATE).await;
        let entry = self.entry(pr, branch, Some(item)).await;
        (item, entry)
    }

    async fn decision(&self, pr: i32) -> i64 {
        let item = self.item("decision", "a subject", &["B", "A"]).await;
        sqlx::query(
            "insert into decision_items \
             (inbox_item_id, repo_id, pr_number, path, q_id, open_count, total_count) \
             values ($1, $2, $3, 'docs/proposals/p.md', 'G4.Q6', 1, 1)",
        )
        .bind(item)
        .bind(self.repo)
        .bind(pr)
        .execute(&self.pool)
        .await
        .unwrap();
        item
    }

    /// Put `value` into an id column of one row, chosen by `key`.
    async fn hold(&self, table: &str, column: &str, key: &str, id: i64, value: i64) {
        let done = sqlx::query(&format!(
            "update {table} set {column} = $2 where {key} = $1"
        ))
        .bind(id)
        .bind(value)
        .execute(&self.pool)
        .await
        .unwrap()
        .rows_affected();
        assert_eq!(done, 1, "{table}.{column}");
    }

    async fn class(&self, item: i64) -> Class {
        classify(&self.pool, item).await.unwrap()
    }

    async fn assert_case(&self, item: i64, case: Case, thing: Thing, options: &[&str]) {
        let expected = Class::Case(Classified {
            case,
            thing,
            options: options.iter().map(|o| o.to_string()).collect(),
        });
        assert_eq!(self.class(item).await, expected);
    }

    async fn assert_waits(&self, item: i64, what: &str) {
        let class = self.class(item).await;
        assert!(
            matches!(class, Class::Waits(_)),
            "{what} must wait for the owner, got {class:?}"
        );
    }
}

#[tokio::test]
async fn f179_the_intent_item_a_feature_holds_is_the_intent_case() {
    let db = Db::new().await;
    db.feature(11, "shaped").await;
    let feature = db.feature(12, "shaped").await;
    let item = db.item("intent", "feature #12", GATE).await;
    db.hold("features", "inbox_item_id", "id", feature, item)
        .await;

    db.assert_case(item, Case::Intent, Thing::Feature(feature), GATE)
        .await;
}

#[tokio::test]
async fn f179_the_cut_item_a_feature_holds_is_the_cut_case() {
    let db = Db::new().await;
    let feature = db.feature(12, "cut").await;
    let item = db.item("cut", "feature #12", GATE).await;
    db.hold("features", "inbox_item_id", "id", feature, item)
        .await;

    db.assert_case(item, Case::Cut, Thing::Feature(feature), GATE)
        .await;
}

#[tokio::test]
async fn f179_a_decision_item_is_the_open_question_case_with_its_letters() {
    let db = Db::new().await;
    let item = db.decision(40).await;

    let question = Thing::Question {
        repo: db.repo,
        pr: 40,
        path: "docs/proposals/p.md".into(),
        q_id: "G4.Q6".into(),
    };
    db.assert_case(item, Case::OpenQuestion, question, &["B", "A"])
        .await;
}

#[tokio::test]
async fn f179_the_protected_path_item_of_a_bug_is_a_case() {
    let db = Db::new().await;
    let bug = db.bug(7, "queued").await;
    let (item, entry) = db.protected(70, "bug/7").await;
    db.hold("bugs", "queue_entry_id", "id", bug, entry).await;

    db.assert_case(item, Case::ProtectedPath, Thing::Bug(bug), GATE)
        .await;
}

#[tokio::test]
async fn f179_the_protected_path_item_of_a_story_is_a_case() {
    let db = Db::new().await;
    let feature = db.feature(12, "building").await;
    db.story(feature, "classify", "queued").await;
    let (item, entry) = db.protected(71, "story/12/classify").await;
    db.hold("stories", "queue_entry_id", "feature_id", feature, entry)
        .await;

    let story = Thing::Story {
        feature,
        story: "classify".into(),
    };
    db.assert_case(item, Case::ProtectedPath, story, GATE).await;
}

#[tokio::test]
async fn f179_the_protected_path_item_of_a_design_pull_request_is_a_case() {
    let db = Db::new().await;
    let feature = db.feature(12, "cut-ok").await;
    let (item, entry) = db.protected(72, "feature/12").await;
    db.hold("features", "queue_entry_id", "id", feature, entry)
        .await;

    db.assert_case(item, Case::ProtectedPath, Thing::Feature(feature), GATE)
        .await;
}

#[tokio::test]
async fn f179_a_deploy_offer_is_the_deploy_case() {
    let db = Db::new().await;
    let options = &["approve", "later"];
    let item = db.item("deploy", "demo", options).await;
    sqlx::query("insert into deploy_offers (inbox_item_id, sha) values ($1, 'abc1234')")
        .bind(item)
        .execute(&db.pool)
        .await
        .unwrap();

    db.assert_case(item, Case::Deploy, Thing::Deploy("abc1234".into()), options)
        .await;
}

#[tokio::test]
async fn f179_a_retry_exception_of_a_bug_is_the_retry_case() {
    let db = Db::new().await;
    let bug = db.bug(7, "exception").await;
    let item = db.item("exception", "bug #7", RETRY).await;
    db.hold("bugs", "inbox_item_id", "id", bug, item).await;

    db.assert_case(item, Case::Retry, Thing::Bug(bug), RETRY)
        .await;
}

#[tokio::test]
async fn f179_a_retry_exception_of_a_feature_is_the_retry_case() {
    let db = Db::new().await;
    let feature = db.feature(12, "exception").await;
    let item = db.item("exception", "feature #12", RETRY).await;
    db.hold("features", "inbox_item_id", "id", feature, item)
        .await;

    db.assert_case(item, Case::Retry, Thing::Feature(feature), RETRY)
        .await;
}

#[tokio::test]
async fn f179_a_retry_exception_of_a_features_story_is_the_retry_case() {
    let db = Db::new().await;
    let feature = db.feature(12, "building").await;
    db.story(feature, "classify", "exception").await;
    let item = db
        .item("exception", "feature #12 story classify", RETRY)
        .await;
    db.hold("stories", "inbox_item_id", "feature_id", feature, item)
        .await;

    let story = Thing::Story {
        feature,
        story: "classify".into(),
    };
    db.assert_case(item, Case::Retry, story, RETRY).await;
}

#[tokio::test]
async fn f179_a_retry_exception_of_a_features_acceptance_is_the_retry_case() {
    let db = Db::new().await;
    let feature = db.feature(12, "built").await;
    db.accept(feature, "exception").await;
    let item = db.item("exception", "feature #12 acceptance", RETRY).await;
    db.hold("accepts", "inbox_item_id", "feature_id", feature, item)
        .await;

    db.assert_case(item, Case::Retry, Thing::Acceptance(feature), RETRY)
        .await;
}

#[tokio::test]
async fn f179_a_permission_item_of_a_run_is_the_run_permission_case() {
    let db = Db::new().await;
    let bug = db.bug(7, "fixing").await;
    let run: i64 = sqlx::query_scalar(
        "insert into step_runs (bug_id, step, input_hash, status) \
         values ($1, 'fix', 'h', 'running') returning id",
    )
    .bind(bug)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    // As the runner raises it: the subject names the run.
    let options = &["allow", "deny"];
    let item = db.item("permission", &format!("run {run}"), options).await;

    db.assert_case(item, Case::Permission, Thing::Run(run), options)
        .await;
}

#[tokio::test]
async fn f179_the_case_comes_from_the_record_never_from_the_items_text() {
    let db = Db::new().await;
    let feature = db.feature(12, "shaped").await;
    let bug = db.bug(7, "exception").await;
    let held = db
        .item_with_text(
            "intent",
            "bug #7",
            "Protected paths in demo #9: keep/1",
            "The pull request is on undo/1. drop, stuck, go on without.",
            GATE,
        )
        .await;
    db.hold("features", "inbox_item_id", "id", feature, held)
        .await;
    db.assert_case(held, Case::Intent, Thing::Feature(feature), GATE)
        .await;

    // The text of a held retry exception, on an item that no record holds.
    let real = db.item("exception", "bug #7", RETRY).await;
    db.hold("bugs", "inbox_item_id", "id", bug, real).await;
    db.assert_case(real, Case::Retry, Thing::Bug(bug), RETRY)
        .await;
    let copy = db.item("exception", "bug #7", RETRY).await;
    db.assert_waits(copy, "a copy of a bug's exception").await;
}

#[tokio::test]
async fn f179_an_item_that_no_record_holds_waits() {
    let db = Db::new().await;
    db.feature(12, "shaped").await;
    db.bug(7, "exception").await;
    for (kind, subject, options) in [
        ("intent", "feature #12", GATE),
        ("cut", "feature #12", GATE),
        ("decision", "demo PR 40", &["A", "B"][..]),
        ("deploy", "demo", &["approve", "later"][..]),
        ("exception", "feature #12", RETRY),
        ("exception", "feature #12", GATE),
        ("permission", "demo", &["allow", "deny"][..]),
    ] {
        let item = db.item(kind, subject, options).await;
        db.assert_waits(item, &format!("a hand-added {kind} item {options:?}"))
            .await;
    }
}

#[tokio::test]
async fn f179_the_protected_path_item_of_an_accept_pull_request_waits() {
    let db = Db::new().await;
    let feature = db.feature(12, "built").await;
    db.accept(feature, "queued").await;
    let (item, entry) = db.protected(73, "accept/12").await;
    db.hold("accepts", "queue_entry_id", "feature_id", feature, entry)
        .await;

    db.assert_waits(item, "the protected path of an Accept pull request")
        .await;
}

#[tokio::test]
async fn f179_the_protected_path_item_of_a_pull_request_queued_by_hand_waits() {
    let db = Db::new().await;
    let (item, _) = db.protected(74, "chore/tidy").await;
    db.assert_waits(item, "a pull request queued by hand").await;

    // Also on a lane's branch and pull request: the bug's record holds another entry.
    let bug = db.bug(7, "queued").await;
    let older = db.entry(75, "bug/7", None).await;
    sqlx::query("update queue_entries set state = 'failed' where id = $1")
        .bind(older)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("update bugs set branch = 'bug/7', pr_number = 75 where id = $1")
        .bind(bug)
        .execute(&db.pool)
        .await
        .unwrap();
    db.hold("bugs", "queue_entry_id", "id", bug, older).await;
    let (item, _) = db.protected(75, "bug/7").await;
    db.assert_waits(item, "a bug's pull request queued again by hand")
        .await;
}

#[tokio::test]
async fn f179_the_merge_of_a_decision_pull_request_waits() {
    let db = Db::new().await;
    db.decision(40).await;
    let (item, _) = db.protected(40, "decide/g4").await;

    db.assert_waits(item, "the merge of a decision pull request")
        .await;
}

#[tokio::test]
async fn f179_an_exception_that_only_offers_drop_or_ok_waits() {
    let db = Db::new().await;
    for (issue, options) in [(7, &["drop"][..]), (8, &["ok"][..])] {
        let bug = db.bug(issue, "exception").await;
        let item = db
            .item("exception", &format!("bug #{issue}"), options)
            .await;
        db.hold("bugs", "inbox_item_id", "id", bug, item).await;
        db.assert_waits(item, &format!("an exception offering {options:?}"))
            .await;
    }
}

#[tokio::test]
async fn f179_the_question_how_to_go_on_without_a_story_waits() {
    let db = Db::new().await;
    for (issue, options) in [(12, &["go on without", "drop"][..]), (13, &["drop"][..])] {
        let feature = db.feature(issue, "building").await;
        let item = db
            .item("exception", &format!("feature #{issue}"), options)
            .await;
        db.hold("features", "inbox_item_id", "id", feature, item)
            .await;
        db.assert_waits(item, &format!("an item offering {options:?}"))
            .await;
    }
}

#[tokio::test]
async fn f179_a_stuck_notice_waits() {
    let db = Db::new().await;
    let item = db.item("stuck", "demo#7", &["ok"]).await;
    sqlx::query("insert into stuck_things (key, inbox_item_id) values ('bug 7', $1)")
        .bind(item)
        .execute(&db.pool)
        .await
        .unwrap();

    db.assert_waits(item, "a stuck notice").await;
}

#[tokio::test]
async fn f179_unknown_kinds_wait_also_when_a_record_holds_them() {
    let db = Db::new().await;
    // A kind that a later change adds, as `release` would be.
    sqlx::query("alter table inbox_items drop constraint inbox_items_kind_check")
        .execute(&db.pool)
        .await
        .unwrap();
    for (issue, kind, options) in [
        (12, "release", RETRY),
        (13, "question", &["answer"][..]),
        (14, "refused", &["ok"][..]),
        (15, "later-kind", GATE),
    ] {
        let feature = db.feature(issue, "exception").await;
        let item = db.item(kind, &format!("feature #{issue}"), options).await;
        db.hold("features", "inbox_item_id", "id", feature, item)
            .await;
        db.assert_waits(item, &format!("an item of kind {kind}"))
            .await;
    }
}

#[tokio::test]
async fn f179_every_item_of_a_pull_request_on_an_undo_or_keep_branch_waits() {
    let db = Db::new().await;
    for (pr, issue, branch) in [(80, 7, "undo/3"), (81, 8, "keep/4")] {
        // Also when a record holds the entry, so that only the branch makes it wait.
        let bug = db.bug(issue, "queued").await;
        let (item, entry) = db.protected(pr, branch).await;
        db.hold("bugs", "queue_entry_id", "id", bug, entry).await;
        db.assert_waits(item, &format!("the protected path on {branch}"))
            .await;

        let item = db.decision(pr + 10).await;
        db.entry(pr + 10, &format!("{branch}0"), None).await;
        db.assert_waits(item, &format!("a decision item on {branch}0"))
            .await;
    }
}
