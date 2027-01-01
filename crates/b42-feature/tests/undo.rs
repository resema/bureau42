//! Story `undo-feature` of F179 (ADR-0034): the feature lane carries out an open undo of
//! `intent`, `cut`, a protected path of the design pull request, and `retry` or `send back`
//! of its steps, each with nothing merged and with merged work.

mod common;

use async_trait::async_trait;
use b42_auto::classify::Thing;
use b42_auto::decide::{Decider, Diff, GitHub, Outcome, Pull, Request, RunningBuild, pass};
use b42_auto::rules::Changes;
use b42_auto::undo::{MergedPull, Revert};
use b42_auto::{review, switch};
use b42_bug::fakes::{Fake, StepScript, commit};
use b42_bug::ports::*;
use b42_feature::cut::{Story, load_stories};
use b42_feature::fakes::FakeDesign;
use b42_feature::ports::{Answer, FeatureInbox, UndoHost};
use b42_feature::store::{self, Feature};
use b42_feature::{FeatureLane, Ports};
use common::TestDb;
use sqlx::PgPool;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The number of the design pull request; the fake forge opens new ones from 101 on.
const DESIGN_PR: i32 = 50;
const REVERT_PR: i32 = 900;
const HEAD: &str = "1111111111111111111111111111111111111111";
const BRANCH: &str = "feature/3";
const DRAFT: &str = "Export the visible rows as CSV.";

fn merge_sha(pr: i32) -> String {
    format!("{pr:040x}")
}

/// The fake code host, except that only a pull request with a merged queue entry has a merge
/// commit.
struct Host {
    fake: Arc<Fake>,
    pool: PgPool,
}

#[async_trait]
impl CodeHost for Host {
    async fn read_file(
        &self,
        r: &RepoRef,
        git_ref: &str,
        path: &str,
    ) -> anyhow::Result<Option<String>> {
        self.fake.read_file(r, git_ref, path).await
    }

    async fn list_dir(&self, r: &RepoRef, git_ref: &str, dir: &str) -> anyhow::Result<Vec<String>> {
        self.fake.list_dir(r, git_ref, dir).await
    }

    async fn push_branch(
        &self,
        r: &RepoRef,
        dir: &Path,
        branch: &str,
        force: bool,
    ) -> anyhow::Result<String> {
        self.fake.push_branch(r, dir, branch, force).await
    }

    async fn pr_files(&self, r: &RepoRef, pr: i32) -> anyhow::Result<Vec<String>> {
        self.fake.pr_files(r, pr).await
    }

    async fn pr_head_sha(&self, r: &RepoRef, pr: i32) -> anyhow::Result<String> {
        self.fake.pr_head_sha(r, pr).await
    }

    async fn main_head(&self, r: &RepoRef) -> anyhow::Result<String> {
        self.fake.main_head(r).await
    }

    async fn ci_status(&self, r: &RepoRef, sha: &str) -> anyhow::Result<CiStatus> {
        self.fake.ci_status(r, sha).await
    }

    async fn ci_tests(
        &self,
        r: &RepoRef,
        sha: &str,
    ) -> anyhow::Result<Result<Vec<TestCase>, String>> {
        self.fake.ci_tests(r, sha).await
    }

    async fn test_report(&self, r: &RepoRef, sha: &str) -> anyhow::Result<Report> {
        self.fake.test_report(r, sha).await
    }

    async fn parent_sha(&self, r: &RepoRef, sha: &str) -> anyhow::Result<String> {
        self.fake.parent_sha(r, sha).await
    }

    async fn open_pr(
        &self,
        r: &RepoRef,
        branch: &str,
        title: &str,
        body: &str,
    ) -> anyhow::Result<i32> {
        self.fake.open_pr(r, branch, title, body).await
    }

    async fn edit_pr_body(&self, r: &RepoRef, pr: i32, body: &str) -> anyhow::Result<()> {
        self.fake.edit_pr_body(r, pr, body).await
    }

    async fn branch_commits(&self, r: &RepoRef, branch: &str) -> anyhow::Result<Vec<BranchCommit>> {
        self.fake.branch_commits(r, branch).await
    }

    async fn pr_merge_sha(&self, _r: &RepoRef, pr: i32) -> anyhow::Result<Option<String>> {
        Ok(sqlx::query_scalar(
            "select merged_sha from queue_entries where pr_number = $1 and state = 'merged' limit 1",
        )
        .bind(pr)
        .fetch_optional(&self.pool)
        .await?
        .flatten())
    }

    async fn main_ci_status(&self, r: &RepoRef, sha: &str) -> anyhow::Result<CiStatus> {
        self.fake.main_ci_status(r, sha).await
    }
}

/// The merge queue on its table: a test decides how an entry ends.
struct DbQueue {
    pool: PgPool,
}

#[async_trait]
impl Queue for DbQueue {
    async fn enqueue(&self, repo: &RepoRef, pr: i32, branch: &str) -> anyhow::Result<i64> {
        Ok(sqlx::query_scalar(
            "insert into queue_entries (repo_id, pr_number, branch, state)
             values ($1, $2, $3, 'queued') returning id",
        )
        .bind(repo.id)
        .bind(pr)
        .bind(branch)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn entry(&self, id: i64) -> anyhow::Result<QueueEntryState> {
        let (state, detail): (String, String) =
            sqlx::query_as("select state, detail from queue_entries where id = $1")
                .bind(id)
                .fetch_one(&self.pool)
                .await?;
        let state = match state.as_str() {
            "queued" => QueueState::Queued,
            "updating" => QueueState::Updating,
            "checking" => QueueState::Checking,
            "merged" => QueueState::Merged,
            "failed" => QueueState::Failed,
            "cancelled" => QueueState::Cancelled,
            other => anyhow::bail!("unexpected queue state {other}"),
        };
        Ok(QueueEntryState { state, detail })
    }
}

/// The Inbox on its table, where an undo closes items.
struct DbInbox {
    pool: PgPool,
    repo: i64,
}

#[async_trait]
impl FeatureInbox for DbInbox {
    async fn raise(
        &self,
        kind: &str,
        subject: &str,
        title: &str,
        body: &str,
        options: &[&str],
    ) -> anyhow::Result<i64> {
        Ok(sqlx::query_scalar(
            "insert into inbox_items (repo_id, kind, subject, title, body, options)
             values ($1, $2, $3, $4, $5, $6) returning id",
        )
        .bind(self.repo)
        .bind(kind)
        .bind(subject)
        .bind(title)
        .bind(body)
        .bind(options)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn answer(&self, item: i64) -> anyhow::Result<Option<Answer>> {
        let (option, note): (Option<String>, Option<String>) =
            sqlx::query_as("select answer, note from inbox_items where id = $1")
                .bind(item)
                .fetch_one(&self.pool)
                .await?;
        Ok(option.map(|option| Answer { option, note }))
    }
}

#[derive(Default)]
struct Calls {
    /// (decision, numbers of the reverted pull requests)
    reverts: Vec<(i64, Vec<i32>)>,
    /// (branch, head)
    restored: Vec<(String, String)>,
    /// (branch, head)
    reapplied: Vec<(String, String)>,
}

#[derive(Default)]
struct FakeUndo {
    calls: Mutex<Calls>,
}

#[async_trait]
impl UndoHost for FakeUndo {
    async fn revert(
        &self,
        _repo: &RepoRef,
        decision: i64,
        merged: &[MergedPull],
    ) -> anyhow::Result<Revert> {
        self.calls
            .lock()
            .unwrap()
            .reverts
            .push((decision, merged.iter().map(|p| p.number).collect()));
        Ok(Revert::Opened(REVERT_PR))
    }

    async fn remove_container(&self, _container: &str) -> anyhow::Result<()> {
        Ok(())
    }

    async fn restore_branch(
        &self,
        _repo: &RepoRef,
        branch: &str,
        head: &str,
    ) -> anyhow::Result<()> {
        self.calls
            .lock()
            .unwrap()
            .restored
            .push((branch.into(), head.into()));
        Ok(())
    }

    async fn reapply_branch(
        &self,
        _repo: &RepoRef,
        branch: &str,
        head: &str,
    ) -> anyhow::Result<()> {
        self.calls
            .lock()
            .unwrap()
            .reapplied
            .push((branch.into(), head.into()));
        Ok(())
    }
}

struct Item {
    id: i64,
    kind: String,
    title: String,
    body: String,
    options: Vec<String>,
}

struct World {
    db: TestDb,
    fake: Arc<Fake>,
    undo: Arc<FakeUndo>,
    inbox: Arc<DbInbox>,
    lane: FeatureLane,
    repo: i64,
    feature: i64,
}

/// Feature #3 in `state`, with its design pull request and the documents on its branch.
async fn world(state: &str) -> World {
    let db = TestDb::migrated().await;
    let repo: i64 = sqlx::query_scalar(
        "insert into repos (name, github) values ('demo', 'o/demo') returning id",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    store::insert_new(&db.pool, repo, 3, "Export as CSV", "Users want a CSV.")
        .await
        .unwrap();
    let feature = store::list(&db.pool).await.unwrap()[0].id;
    sqlx::query(
        "update features set state = $2, pr_number = $3, detail = $4, started_at = now()
         where id = $1",
    )
    .bind(feature)
    .bind(state)
    .bind(DESIGN_PR)
    .bind(DRAFT)
    .execute(&db.pool)
    .await
    .unwrap();

    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        // An ADR in the pull request, so T2 asks the owner.
        s.pr_files = vec!["docs/arc42/09-decisions/ADR-0009-csv.md".into()];
        for (path, text) in [
            (
                "docs/features/3/feature.md",
                format!(
                    "# Export as CSV\n\nServes: StR-1\n\n{DRAFT}\n\n## Acceptance demo\n\n\
                     - Given a list\n- When I export\n- Then I get a CSV\n"
                ),
            ),
            (
                "docs/features/3/stories.toml",
                "[[story]]\nid = \"writer\"\nn = 1\nbuilds = [\"SYS-1\"]\ntitle = \"CSV writer\"\n\
                 paths = [\"src/export/**\"]\nspec = \"Write rows.\"\n"
                    .into(),
            ),
            ("docs/requirements/system.md", "### SYS-1 Export\n".into()),
            (
                "docs/requirements/stakeholder.md",
                "### StR-1 Export\n".into(),
            ),
            (
                "docs/arc42/09-decisions/ADR-0009-csv.md",
                "# ADR-0009: CSV\n".into(),
            ),
        ] {
            s.files.insert(path.into(), text);
        }
    });
    let design = Arc::new(FakeDesign::default());
    let undo = Arc::new(FakeUndo::default());
    let inbox = Arc::new(DbInbox {
        pool: db.pool.clone(),
        repo,
    });
    let lane = FeatureLane::new(
        db.pool.clone(),
        Ports {
            forge: fake.clone(),
            code: Arc::new(Host {
                fake: fake.clone(),
                pool: db.pool.clone(),
            }),
            runner: fake.clone(),
            inbox: inbox.clone(),
            host: design,
            queue: Arc::new(DbQueue {
                pool: db.pool.clone(),
            }),
        },
    )
    .with_undo(undo.clone());
    World {
        db,
        fake,
        undo,
        inbox,
        lane,
        repo,
        feature,
    }
}

impl World {
    async fn row(&self) -> Feature {
        store::get(&self.db.pool, self.feature)
            .await
            .unwrap()
            .unwrap()
    }

    /// Tick until well after the lane has come to rest.
    async fn settle(&self) {
        for _ in 0..10 {
            self.lane.tick(self.feature).await.unwrap();
        }
    }

    async fn item(&self, kind: &str, options: &[&str]) -> i64 {
        self.inbox
            .raise(
                kind,
                "feature #3",
                "An item of F3",
                "What it asks.",
                options,
            )
            .await
            .unwrap()
    }

    /// Give the feature the open item `item`.
    async fn holds(&self, item: i64) {
        sqlx::query("update features set inbox_item_id = $2 where id = $1")
            .bind(self.feature)
            .bind(item)
            .execute(&self.db.pool)
            .await
            .unwrap();
    }

    async fn set_state(&self, state: &str) {
        sqlx::query(
            "update features set state = $2, inbox_item_id = null, resume_state = null
             where id = $1",
        )
        .bind(self.feature)
        .bind(state)
        .execute(&self.db.pool)
        .await
        .unwrap();
    }

    async fn entry(&self, pr: i32, branch: &str, state: &str) -> i64 {
        sqlx::query_scalar(
            "insert into queue_entries (repo_id, pr_number, branch, state, merged_sha)
             values ($1, $2, $3, $4, $5) returning id",
        )
        .bind(self.repo)
        .bind(pr)
        .bind(branch)
        .bind(state)
        .bind((state == "merged").then(|| merge_sha(pr)))
        .fetch_one(&self.db.pool)
        .await
        .unwrap()
    }

    /// The design pull request's queue entry, held by the feature.
    async fn design_entry(&self, state: &str) -> i64 {
        let entry = self.entry(DESIGN_PR, BRANCH, state).await;
        sqlx::query("update features set queue_entry_id = $2 where id = $1")
            .bind(self.feature)
            .bind(entry)
            .execute(&self.db.pool)
            .await
            .unwrap();
        entry
    }

    /// Two shipped stories, in landing order, and one that waits.
    async fn shipped_stories(&self) {
        let story = |id: &str, n| Story {
            id: id.into(),
            n: Some(n),
            builds: vec![],
            title: id.into(),
            after: vec![],
            paths: vec![format!("src/{id}/**")],
            spec: "Build it.".into(),
            changes_tests: vec![],
        };
        let plan = [story("writer", 1), story("button", 2), story("help", 3)];
        load_stories(&self.db.pool, self.feature, &plan)
            .await
            .unwrap();
        for (id, pr) in [("writer", 61), ("button", 62)] {
            let branch = format!("story/3/{id}");
            let entry = self.entry(pr, &branch, "merged").await;
            sqlx::query(
                "update stories set state = 'shipped', branch = $3, pr_number = $4,
                     queue_entry_id = $5, merge_sha = $6
                 where feature_id = $1 and story_id = $2",
            )
            .bind(self.feature)
            .bind(id)
            .bind(branch)
            .bind(pr)
            .bind(entry)
            .bind(merge_sha(pr))
            .execute(&self.db.pool)
            .await
            .unwrap();
        }
    }

    /// bureau42 answers the open item `item`, and the record of it is written.
    async fn decided(&self, case: &str, item: i64, answer: &str, head: Option<&str>) -> i64 {
        let note = (answer == "send back").then_some("Quote every field.");
        let mut conn = self.db.pool.acquire().await.unwrap();
        b42_inbox::store::answer_as_bureau42(&mut conn, item, answer, note)
            .await
            .unwrap();
        drop(conn);
        sqlx::query_scalar(
            "insert into auto_decisions (period, item_id, item_case, thing, asked, answer, note,
                 why, undo, critical, head)
             select 1, id, $2, $3, title || E'\\n\\n' || body, $4, $5, 'It fits', 'Revert', true, $6
             from inbox_items where id = $1 returning number",
        )
        .bind(item)
        .bind(case)
        .bind(format!("feature {}", self.feature))
        .bind(answer)
        .bind(note)
        .bind(head)
        .fetch_one(&self.db.pool)
        .await
        .unwrap()
    }

    async fn request_undo(&self, decision: i64) {
        review::undo(&self.db.pool, decision).await.unwrap();
    }

    async fn open_items(&self) -> Vec<Item> {
        let rows: Vec<(i64, String, String, String, Vec<String>)> = sqlx::query_as(
            "select id, kind, title, body, options from inbox_items where answer is null
             order by id",
        )
        .fetch_all(&self.db.pool)
        .await
        .unwrap();
        rows.into_iter()
            .map(|(id, kind, title, body, options)| Item {
                id,
                kind,
                title,
                body,
                options,
            })
            .collect()
    }

    /// The one open item: of `kind`, offering `options`, and held by the feature.
    async fn raised_again(&self, kind: &str, options: &[&str], before: i64) -> Item {
        let mut items = self.open_items().await;
        assert_eq!(items.len(), 1, "one item is raised again");
        let item = items.remove(0);
        assert_eq!(item.kind, kind);
        assert_eq!(item.options, options);
        assert!(item.id > before, "a new item");
        assert_eq!(self.row().await.inbox_item_id, Some(item.id));
        item
    }

    async fn assert_closed(&self, item: i64) {
        let answer: Option<String> =
            sqlx::query_scalar("select answer from inbox_items where id = $1")
                .bind(item)
                .fetch_one(&self.db.pool)
                .await
                .unwrap();
        assert!(answer.is_some(), "item {item} is closed");
    }

    async fn undo_state(&self, decision: i64) -> String {
        sqlx::query_scalar("select state from auto_undos where decision = $1")
            .bind(decision)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    async fn entry_state(&self, entry: i64) -> String {
        sqlx::query_scalar("select state from queue_entries where id = $1")
            .bind(entry)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    /// The design branch waits in the queue again, in a new entry that the feature holds, so
    /// the queue asks about its protected paths again.
    async fn queued_again(&self, pr: i32, before: i64) {
        let open: Vec<(i64, i32)> = sqlx::query_as(
            "select id, pr_number from queue_entries
             where branch = $1 and state in ('queued', 'updating', 'checking')",
        )
        .bind(BRANCH)
        .fetch_all(&self.db.pool)
        .await
        .unwrap();
        assert_eq!(open.len(), 1, "{open:?}");
        assert_eq!(open[0].1, pr);
        assert!(open[0].0 > before, "a new entry");
        assert_eq!(self.row().await.queue_entry_id, Some(open[0].0));
    }

    fn runs(&self) -> usize {
        self.fake
            .with(|s| s.runs.iter().filter(|r| r.step != Step::Check).count())
    }

    /// Nothing was merged: no revert, the branch is back at the judged head and the design
    /// pull request stays.
    async fn assert_restored(&self, decision: i64) {
        {
            let calls = self.undo.calls.lock().unwrap();
            assert!(calls.reverts.is_empty(), "nothing was merged");
            assert_eq!(calls.restored, [(BRANCH.to_owned(), HEAD.to_owned())]);
            assert!(calls.reapplied.is_empty());
        }
        assert_eq!(self.undo_state(decision).await, "done");
        assert_eq!(self.row().await.pr_number, Some(DESIGN_PR));
        assert_eq!(self.runs(), 0, "no step runs");
    }

    /// The revert of `numbers` is queued; until it is merged the feature does not move and
    /// nothing is asked. Then it is merged.
    async fn merge_revert(&self, decision: i64, numbers: &[i32]) {
        let before = self.row().await.state;
        let runs = self.runs();
        self.settle().await;
        assert_eq!(
            self.undo.calls.lock().unwrap().reverts,
            [(decision, numbers.to_vec())],
            "one revert of all of it, oldest first"
        );
        let branch = format!("undo/{decision}");
        let queued: Vec<(i32, String)> =
            sqlx::query_as("select pr_number, state from queue_entries where branch = $1")
                .bind(&branch)
                .fetch_all(&self.db.pool)
                .await
                .unwrap();
        assert_eq!(queued, [(REVERT_PR, "queued".to_owned())]);
        assert_eq!(self.undo_state(decision).await, "reverting");
        assert_eq!(self.row().await.state, before);
        assert!(self.open_items().await.is_empty());
        assert_eq!(self.runs(), runs, "no step runs while the undo is open");
        {
            let calls = self.undo.calls.lock().unwrap();
            assert!(calls.restored.is_empty() && calls.reapplied.is_empty());
        }
        sqlx::query("update queue_entries set state = 'merged', merged_sha = $2 where branch = $1")
            .bind(branch)
            .bind(merge_sha(REVERT_PR))
            .execute(&self.db.pool)
            .await
            .unwrap();
        self.settle().await;
        assert_eq!(self.undo_state(decision).await, "done");
        assert_eq!(self.runs(), runs);
    }

    /// The judged change is on a fresh branch with a new pull request.
    async fn assert_reapplied(&self) -> i32 {
        {
            let calls = self.undo.calls.lock().unwrap();
            assert_eq!(calls.reverts.len(), 1);
            assert_eq!(calls.reapplied, [(BRANCH.to_owned(), HEAD.to_owned())]);
            assert!(calls.restored.is_empty());
        }
        assert_eq!(self.fake.with(|s| s.prs.len()), 1, "one new pull request");
        let pr = self.row().await.pr_number.unwrap();
        assert_ne!(pr, DESIGN_PR, "the merged pull request is not used again");
        pr
    }
}

const ANSWERS: [&str; 3] = ["approve", "send back", "drop"];
const RETRY: [&str; 2] = ["retry", "drop"];

#[tokio::test]
async fn f179_undo_of_intent_not_merged_goes_back_to_the_judged_head_and_asks_again() {
    let w = world("shaped").await;
    let judged = w.item("intent", &ANSWERS).await;
    let decision = w.decided("intent", judged, "approve", Some(HEAD)).await;
    // The approval let Design and Cut run: T2 is open.
    w.set_state("cut").await;
    let t2 = w.item("cut", &ANSWERS).await;
    w.holds(t2).await;
    w.request_undo(decision).await;

    w.settle().await;

    w.assert_restored(decision).await;
    w.assert_closed(t2).await;
    assert_eq!(w.row().await.state, "shaped");
    let item = w.raised_again("intent", &ANSWERS, t2).await;
    assert!(item.body.contains(DRAFT), "{}", item.body);
    w.db.drop().await;
}

#[tokio::test]
async fn f179_undo_of_intent_merged_reverts_every_merged_pull_request_and_asks_again() {
    let w = world("shaped").await;
    let judged = w.item("intent", &ANSWERS).await;
    let decision = w.decided("intent", judged, "approve", Some(HEAD)).await;
    w.set_state("building").await;
    w.design_entry("merged").await;
    w.shipped_stories().await;
    w.request_undo(decision).await;

    w.merge_revert(decision, &[DESIGN_PR, 61, 62]).await;

    w.assert_reapplied().await;
    assert_eq!(w.row().await.state, "shaped");
    let item = w.raised_again("intent", &ANSWERS, judged).await;
    assert!(item.body.contains(DRAFT), "{}", item.body);
    w.db.drop().await;
}

#[tokio::test]
async fn f179_undo_of_cut_not_merged_stops_the_queued_plan_and_asks_again() {
    let w = world("cut").await;
    let judged = w.item("cut", &ANSWERS).await;
    let decision = w.decided("cut", judged, "approve", Some(HEAD)).await;
    w.set_state("cut-ok").await;
    let entry = w.design_entry("queued").await;
    w.request_undo(decision).await;

    w.settle().await;

    w.assert_restored(decision).await;
    assert_eq!(w.entry_state(entry).await, "cancelled");
    assert_eq!(w.row().await.state, "cut");
    let item = w.raised_again("cut", &ANSWERS, judged).await;
    assert!(item.body.contains("CSV writer"), "{}", item.body);
    w.db.drop().await;
}

#[tokio::test]
async fn f179_undo_of_cut_merged_reverts_every_merged_pull_request_and_asks_again() {
    let w = world("cut").await;
    let judged = w.item("cut", &ANSWERS).await;
    let decision = w.decided("cut", judged, "approve", Some(HEAD)).await;
    w.set_state("building").await;
    w.design_entry("merged").await;
    w.shipped_stories().await;
    w.request_undo(decision).await;

    w.merge_revert(decision, &[DESIGN_PR, 61, 62]).await;

    w.assert_reapplied().await;
    assert_eq!(w.row().await.state, "cut");
    w.raised_again("cut", &ANSWERS, judged).await;
    w.db.drop().await;
}

/// #438: the issue of a reverted Accept is reopened (Inbox 663).
#[tokio::test]
async fn bug438_undo_that_takes_a_feature_out_of_accepted_reopens_its_issue() {
    const ACCEPT_PR: i32 = 63;
    let w = world("cut").await;
    let judged = w.item("cut", &ANSWERS).await;
    let decision = w.decided("cut", judged, "approve", Some(HEAD)).await;
    w.set_state("accepted").await;
    w.design_entry("merged").await;
    w.shipped_stories().await;
    // The Accept pull request is merged and the feature's issue is closed (#319).
    sqlx::query(
        "insert into accepts (feature_id, state, pr_number, merge_sha, accepted_at, issue_closed)
         values ($1, 'accepted', $2, $3, now(), true)",
    )
    .bind(w.feature)
    .bind(ACCEPT_PR)
    .bind(merge_sha(ACCEPT_PR))
    .execute(&w.db.pool)
    .await
    .unwrap();
    let issue = w.row().await.issue_number;
    let repo = RepoRef {
        id: w.repo,
        name: "demo".into(),
        github: "o/demo".into(),
        default_branch: "main".into(),
    };
    w.fake.close(&repo, issue, "Accepted.").await.unwrap();
    w.request_undo(decision).await;

    w.merge_revert(decision, &[DESIGN_PR, 61, 62, ACCEPT_PR])
        .await;

    assert_eq!(w.row().await.state, "cut", "no longer accepted");
    assert_eq!(
        w.fake.closed_as(&repo, issue).await.unwrap(),
        None,
        "the feature's issue is open again"
    );
    w.db.drop().await;
}

/// bureau42 answered the protected-path item of the queued design pull request.
async fn protected_path(w: &World, answer: &str) -> (i64, i64) {
    let entry = w.design_entry("queued").await;
    let item = w.item("exception", &["approve", "send back", "drop"]).await;
    sqlx::query("update queue_entries set ask_item_id = $2 where id = $1")
        .bind(entry)
        .bind(item)
        .execute(&w.db.pool)
        .await
        .unwrap();
    let decision = w.decided("protected-path", item, answer, Some(HEAD)).await;
    (entry, decision)
}

#[tokio::test]
async fn f179_undo_of_a_protected_path_approval_not_merged_queues_the_judged_head_again() {
    let w = world("cut-ok").await;
    let (entry, decision) = protected_path(&w, "approve").await;
    w.request_undo(decision).await;

    w.settle().await;

    w.assert_restored(decision).await;
    assert_eq!(w.entry_state(entry).await, "cancelled");
    assert_eq!(w.row().await.state, "cut-ok");
    w.queued_again(DESIGN_PR, entry).await;
    w.db.drop().await;
}

#[tokio::test]
async fn f179_undo_of_a_protected_path_approval_merged_reverts_it_and_queues_it_again() {
    let w = world("cut-ok").await;
    let (entry, decision) = protected_path(&w, "approve").await;
    sqlx::query("update queue_entries set state = 'merged', merged_sha = $2 where id = $1")
        .bind(entry)
        .bind(merge_sha(DESIGN_PR))
        .execute(&w.db.pool)
        .await
        .unwrap();
    w.set_state("planned").await;
    w.request_undo(decision).await;

    w.merge_revert(decision, &[DESIGN_PR]).await;

    let pr = w.assert_reapplied().await;
    assert_eq!(w.row().await.state, "cut-ok");
    w.queued_again(pr, entry).await;
    w.db.drop().await;
}

#[tokio::test]
async fn f179_undo_of_a_protected_path_send_back_not_merged_queues_the_judged_head_again() {
    let w = world("cut-ok").await;
    let (entry, decision) = protected_path(&w, "send back").await;
    sqlx::query("update queue_entries set state = 'failed' where id = $1")
        .bind(entry)
        .execute(&w.db.pool)
        .await
        .unwrap();
    // The send back let Cut run again: T2 is open.
    w.set_state("cut").await;
    sqlx::query("update features set queue_entry_id = null where id = $1")
        .bind(w.feature)
        .execute(&w.db.pool)
        .await
        .unwrap();
    let t2 = w.item("cut", &ANSWERS).await;
    w.holds(t2).await;
    w.request_undo(decision).await;

    w.settle().await;

    w.assert_restored(decision).await;
    w.assert_closed(t2).await;
    assert_eq!(w.row().await.state, "cut-ok");
    w.queued_again(DESIGN_PR, entry).await;
    w.db.drop().await;
}

#[tokio::test]
async fn f179_undo_of_a_send_back_not_merged_goes_back_to_the_judged_head_and_asks_again() {
    let w = world("shaped").await;
    let judged = w.item("intent", &ANSWERS).await;
    let decision = w.decided("intent", judged, "send back", Some(HEAD)).await;
    // Shape ran again: its new draft is at T1.
    let second = w.item("intent", &ANSWERS).await;
    w.holds(second).await;
    sqlx::query("update features set detail = 'The draft of the rerun.' where id = $1")
        .bind(w.feature)
        .execute(&w.db.pool)
        .await
        .unwrap();
    w.request_undo(decision).await;

    w.settle().await;

    w.assert_restored(decision).await;
    w.assert_closed(second).await;
    assert_eq!(w.row().await.state, "shaped");
    let item = w.raised_again("intent", &ANSWERS, second).await;
    assert!(item.body.contains(DRAFT), "{}", item.body);
    assert!(
        !item.body.contains("The draft of the rerun."),
        "{}",
        item.body
    );
    w.db.drop().await;
}

#[tokio::test]
async fn f179_undo_of_a_send_back_merged_reverts_what_the_rerun_merged_and_asks_again() {
    let w = world("shaped").await;
    let judged = w.item("intent", &ANSWERS).await;
    let decision = w.decided("intent", judged, "send back", Some(HEAD)).await;
    w.set_state("planned").await;
    w.design_entry("merged").await;
    sqlx::query("update features set detail = '' where id = $1")
        .bind(w.feature)
        .execute(&w.db.pool)
        .await
        .unwrap();
    w.request_undo(decision).await;

    w.merge_revert(decision, &[DESIGN_PR]).await;

    w.assert_reapplied().await;
    assert_eq!(w.row().await.state, "shaped");
    w.raised_again("intent", &ANSWERS, judged).await;
    w.db.drop().await;
}

/// Design failed, bureau42 answered `retry`, and Design ran again. Returns the decision and
/// the first exception item. Cut, the next step, then fails.
async fn retried_design(w: &World) -> (i64, i64) {
    w.fake.with(|s| {
        s.design
            .push_back(StepScript::failed(FailReason::Budget, "over budget"));
        s.design.push_back(StepScript::ok(vec![commit(
            "Design #3: Export as CSV",
            &[("docs/arc42/08-crosscutting-concepts.md", &["CSV"])],
        )]));
        s.cut
            .push_back(StepScript::failed(FailReason::Budget, "over budget"));
    });
    w.lane.tick(w.feature).await.unwrap();
    assert_eq!(w.row().await.state, "exception");
    let first = w.row().await.inbox_item_id.unwrap();
    let decision = w.decided("retry", first, "retry", None).await;
    w.lane.tick(w.feature).await.unwrap();
    assert_eq!(w.row().await.state, "intent-ok");
    w.lane.tick(w.feature).await.unwrap();
    assert_eq!(w.row().await.state, "designed");
    (decision, first)
}

/// The exception of Design is asked again.
async fn design_asked_again(w: &World, before: i64) {
    let row = w.row().await;
    assert_eq!(row.state, "exception");
    assert_eq!(row.resume_state.as_deref(), Some("intent-ok"));
    let item = w.raised_again("exception", &RETRY, before).await;
    assert!(item.title.contains("Design"), "{}", item.title);
}

#[tokio::test]
async fn f179_undo_of_a_retry_not_merged_stops_the_work_and_asks_again() {
    let w = world("intent-ok").await;
    let (decision, _) = retried_design(&w).await;
    w.lane.tick(w.feature).await.unwrap();
    let second = w.row().await.inbox_item_id.expect("Cut failed");
    let runs = w.runs();
    w.request_undo(decision).await;

    w.settle().await;

    assert!(w.undo.calls.lock().unwrap().reverts.is_empty());
    assert_eq!(w.undo_state(decision).await, "done");
    assert_eq!(w.runs(), runs, "the undone retry is not run again");
    w.assert_closed(second).await;
    design_asked_again(&w, second).await;
    w.db.drop().await;
}

/// A deciding run that retries, on a branch whose head is `HEAD`.
struct RetryPass;

impl Decider for RetryPass {
    async fn decide(&self, _: &Request) -> anyhow::Result<Outcome> {
        Ok(Outcome::Proposal {
            text: r#"{"answer": "retry", "why": "The budget ran out", "undo": "Stop it",
                "unsure": "no", "not_undoable": "no"}"#
                .into(),
            run: None,
        })
    }
}

impl GitHub for RetryPass {
    async fn pull(&self, _: i64, _: &Thing) -> anyhow::Result<Pull> {
        Ok(Pull {
            head: HEAD.into(),
            own_repository: true,
            diff: Diff {
                changes: Changes {
                    files: vec![],
                    complete: true,
                },
                text: String::new(),
                blobs: vec![],
            },
        })
    }

    async fn head(&self, _: i64, _: &Thing) -> anyhow::Result<String> {
        Ok(HEAD.into())
    }

    async fn compare(&self, _: &str, _: &str) -> anyhow::Result<Diff> {
        anyhow::bail!("no deploy here")
    }
}

impl RunningBuild for RetryPass {
    fn running(&self) -> Option<String> {
        None
    }
}

/// Bug #418: the pass records the head at its `retry`, so the undo puts the branch back.
#[tokio::test]
async fn f179_undo_of_a_retry_by_the_pass_puts_the_branch_back() {
    let w = world("intent-ok").await;
    w.fake.with(|s| {
        s.design
            .push_back(StepScript::failed(FailReason::Budget, "over budget"));
    });
    w.lane.tick(w.feature).await.unwrap();
    assert_eq!(w.row().await.state, "exception");
    let first = w.row().await.inbox_item_id.unwrap();

    switch::on(&w.db.pool, Some(Duration::from_secs(3600)))
        .await
        .unwrap();
    pass(&w.db.pool, &RetryPass, &RetryPass, &RetryPass)
        .await
        .unwrap();
    let decision: i64 = sqlx::query_scalar(
        "select number::bigint from auto_decisions where item_id = $1 and answer = 'retry'",
    )
    .bind(first)
    .fetch_one(&w.db.pool)
    .await
    .unwrap();
    // The answer is read; the rerun has not started.
    w.lane.tick(w.feature).await.unwrap();
    assert_eq!(w.row().await.state, "intent-ok");
    w.request_undo(decision).await;

    w.settle().await;

    assert_eq!(
        w.undo.calls.lock().unwrap().restored,
        [(BRANCH.to_owned(), HEAD.to_owned())]
    );
    assert_eq!(w.undo_state(decision).await, "done");
    design_asked_again(&w, first).await;
    w.db.drop().await;
}

#[tokio::test]
async fn f179_undo_of_a_retry_merged_reverts_what_the_rerun_merged_and_asks_again() {
    let w = world("intent-ok").await;
    let (decision, first) = retried_design(&w).await;
    w.set_state("planned").await;
    w.design_entry("merged").await;
    w.request_undo(decision).await;

    w.merge_revert(decision, &[DESIGN_PR]).await;

    design_asked_again(&w, first).await;
    w.db.drop().await;
}
