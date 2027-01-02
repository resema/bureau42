//! Story `undo-story` of F179 (ADR-0034): the story and Accept lanes carry out an open undo
//! of a story's protected path, `send back` and `retry`, and of an Accept `retry`, each with
//! nothing merged and with merged work. No story after an open undo starts or merges.

mod common;

use async_trait::async_trait;
use b42_auto::review;
use b42_auto::undo::{MergedPull, Revert};
use b42_bug::fakes::{Fake, StepScript, ci_green, ci_red, commit, failed_test, passing};
use b42_bug::ports::*;
use b42_feature::Outcome;
use b42_feature::accept::{self, AcceptLane, AcceptRow};
use b42_feature::cut::{Story, load_stories};
use b42_feature::fakes::FakeDesign;
use b42_feature::ports::{Answer, FeatureInbox, UndoHost};
use b42_feature::sched::{Scheduler, StoryStepper};
use b42_feature::store;
use b42_feature::story::{Ports, StoryLane, StoryRow, get, state};
use common::TestDb;
use sqlx::PgPool;
use std::path::Path;
use std::sync::{Arc, Mutex};

const REVERT_PR: i32 = 900;
const HEAD: &str = "1111111111111111111111111111111111111111";
const BRANCH: &str = "story/3/writer";
const TEST_FILE: &str = "tests/test_export.py";
const CODE_FILE: &str = "src/export/csv.py";
const ACCEPT_FILE: &str = "tests/acceptance/3/test_export.py";
const ASK: [&str; 3] = ["approve", "send back", "drop"];
const RETRY: [&str; 2] = ["retry", "drop"];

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
    /// The files a re-apply leaves in conflict; none: it applies.
    conflicts: Mutex<Option<String>>,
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
        if let Some(files) = self.conflicts.lock().unwrap().as_deref() {
            anyhow::bail!("Conflict in: {files}");
        }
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
    design: Arc<FakeDesign>,
    ports: Ports,
    lane: StoryLane,
    accept: AcceptLane,
    repo: i64,
    feature: i64,
}

/// Feature #3 in `state`, with its acceptance demo on the default branch and no story yet.
async fn world(feature_state: &str) -> World {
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
    sqlx::query("update features set state = $2, started_at = now() where id = $1")
        .bind(feature)
        .bind(feature_state)
        .execute(&db.pool)
        .await
        .unwrap();

    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.main_suite = vec![passing("tests.test_old", "test_was_green")];
        s.ci_cases = Some(vec![TestCase {
            classname: "tests.acceptance.3.test_export".into(),
            name: "test_two_lines".into(),
            outcome: TestOutcome::Passed,
        }]);
        s.files.insert(
            "docs/features/3/feature.md".into(),
            "# Export as CSV\n## Acceptance demo\nGiven a\nWhen b\nThen c\n".into(),
        );
    });
    let design = Arc::new(FakeDesign::default());
    let undo = Arc::new(FakeUndo::default());
    let inbox = Arc::new(DbInbox {
        pool: db.pool.clone(),
        repo,
    });
    let ports = Ports {
        code: Arc::new(Host {
            fake: fake.clone(),
            pool: db.pool.clone(),
        }),
        runner: fake.clone(),
        queue: Arc::new(DbQueue {
            pool: db.pool.clone(),
        }),
        inbox: inbox.clone(),
        host: design.clone(),
    };
    let lane = StoryLane::new(db.pool.clone(), ports.clone()).with_undo(undo.clone());
    let accept =
        AcceptLane::new(db.pool.clone(), ports.clone(), fake.clone()).with_undo(undo.clone());
    World {
        db,
        fake,
        undo,
        inbox,
        design,
        ports,
        lane,
        accept,
        repo,
        feature,
    }
}

impl World {
    /// The plan: each story with the stories it comes after.
    async fn plan(&self, stories: &[(&str, &[&str])]) {
        let plan: Vec<Story> = stories
            .iter()
            .enumerate()
            .map(|(i, (id, after))| Story {
                id: (*id).into(),
                n: Some(i as i32 + 1),
                builds: vec![],
                title: (*id).into(),
                after: after.iter().map(|a| (*a).to_owned()).collect(),
                paths: vec!["src/export/**".into(), TEST_FILE.into()],
                spec: "Build it.".into(),
                changes_tests: vec![],
            })
            .collect();
        load_stories(&self.db.pool, self.feature, &plan)
            .await
            .unwrap();
    }

    async fn story(&self, id: &str) -> StoryRow {
        get(&self.db.pool, self.feature, id).await.unwrap().unwrap()
    }

    async fn set_story_state(&self, id: &str, state: &str) {
        sqlx::query("update stories set state = $3 where feature_id = $1 and story_id = $2")
            .bind(self.feature)
            .bind(id)
            .bind(state)
            .execute(&self.db.pool)
            .await
            .unwrap();
    }

    async fn feature_state(&self) -> String {
        store::get(&self.db.pool, self.feature)
            .await
            .unwrap()
            .unwrap()
            .state
    }

    /// A story with its branch pushed and pull request `pr` open, in `state`.
    async fn with_pr(&self, id: &str, pr: i32, state: &str) {
        sqlx::query(
            "update stories set state = $3, branch = $4, pr_number = $5, red_sha = $6,
                 green_sha = $6, test_files = array[$7], started_at = now()
             where feature_id = $1 and story_id = $2",
        )
        .bind(self.feature)
        .bind(id)
        .bind(state)
        .bind(format!("story/3/{id}"))
        .bind(pr)
        .bind(HEAD)
        .bind(TEST_FILE)
        .execute(&self.db.pool)
        .await
        .unwrap();
    }

    /// A queue entry of story `id`'s pull request, held by the story.
    async fn story_entry(&self, id: &str, pr: i32, state: &str) -> i64 {
        let entry: i64 = sqlx::query_scalar(
            "insert into queue_entries (repo_id, pr_number, branch, state)
             values ($1, $2, $3, $4) returning id",
        )
        .bind(self.repo)
        .bind(pr)
        .bind(format!("story/3/{id}"))
        .bind(state)
        .fetch_one(&self.db.pool)
        .await
        .unwrap();
        sqlx::query(
            "update stories set queue_entry_id = $3 where feature_id = $1 and story_id = $2",
        )
        .bind(self.feature)
        .bind(id)
        .bind(entry)
        .execute(&self.db.pool)
        .await
        .unwrap();
        entry
    }

    /// The queue merged story `id`'s entry `minutes` ago.
    async fn ship(&self, id: &str, entry: i64, minutes: i32) {
        let pr = self.story(id).await.pr_number.unwrap();
        sqlx::query(
            "update queue_entries set state = 'merged', merged_sha = $2,
                 updated_at = now() - make_interval(mins => $3) where id = $1",
        )
        .bind(entry)
        .bind(merge_sha(pr))
        .bind(minutes)
        .execute(&self.db.pool)
        .await
        .unwrap();
        sqlx::query(
            "update stories set state = 'shipped', merge_sha = $3,
                 shipped_at = now() - make_interval(mins => $4)
             where feature_id = $1 and story_id = $2",
        )
        .bind(self.feature)
        .bind(id)
        .bind(merge_sha(pr))
        .bind(minutes)
        .execute(&self.db.pool)
        .await
        .unwrap();
    }

    async fn item(&self, subject: &str) -> i64 {
        self.inbox
            .raise("exception", subject, "An item", "What it asks.", &ASK)
            .await
            .unwrap()
    }

    /// bureau42 answers the open item `item`, and the record of it is written.
    async fn decided(
        &self,
        case: &str,
        thing: String,
        item: i64,
        answer: &str,
        head: Option<&str>,
    ) -> i64 {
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
        .bind(thing)
        .bind(answer)
        .bind(note)
        .bind(head)
        .fetch_one(&self.db.pool)
        .await
        .unwrap()
    }

    fn writer(&self) -> String {
        format!("story {}/writer", self.feature)
    }

    /// bureau42 answered the protected-path item of `writer`'s queue entry, before anything
    /// that `ship` merges less than 150 minutes ago.
    async fn protected_path(&self, entry: i64, answer: &str) -> i64 {
        let item = self.item("feature #3 story writer").await;
        sqlx::query("update queue_entries set ask_item_id = $2 where id = $1")
            .bind(entry)
            .bind(item)
            .execute(&self.db.pool)
            .await
            .unwrap();
        let decision = self
            .decided("protected-path", self.writer(), item, answer, Some(HEAD))
            .await;
        sqlx::query(
            "update auto_decisions set decided_at = now() - interval '150 minutes'
             where number = $1",
        )
        .bind(decision)
        .execute(&self.db.pool)
        .await
        .unwrap();
        decision
    }

    async fn request_undo(&self, decision: i64) {
        review::undo(&self.db.pool, decision).await.unwrap();
    }

    async fn tick(&self) -> Outcome {
        self.lane.tick(self.feature, "writer").await.unwrap()
    }

    /// Tick `writer` until well after the lane has come to rest.
    async fn settle(&self) {
        for _ in 0..10 {
            self.tick().await;
        }
    }

    async fn accept_row(&self) -> AcceptRow {
        accept::get(&self.db.pool, self.feature)
            .await
            .unwrap()
            .unwrap()
    }

    async fn accept_tick(&self) -> Outcome {
        self.accept.tick(self.feature).await.unwrap()
    }

    async fn accept_settle(&self) {
        for _ in 0..10 {
            self.accept_tick().await;
        }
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

    /// The one open item is a new `retry` exception.
    async fn retry_asked_again(&self, before: i64) -> Item {
        let mut items = self.open_items().await;
        assert_eq!(items.len(), 1, "one item is raised again");
        let item = items.remove(0);
        assert_eq!(item.kind, "exception");
        assert_eq!(item.options, RETRY);
        assert!(item.id > before, "a new item");
        item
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

    /// The entries of `branch` that may still merge: (id, pull request, asked item).
    async fn live_entries(&self, branch: &str) -> Vec<(i64, i32, Option<i64>)> {
        sqlx::query_as(
            "select id, pr_number, ask_item_id from queue_entries
             where branch = $1 and state in ('queued', 'updating', 'checking')",
        )
        .bind(branch)
        .fetch_all(&self.db.pool)
        .await
        .unwrap()
    }

    /// `writer` waits in the queue again, in a new entry that the queue has not asked about,
    /// so that it asks about the protected paths again.
    async fn queued_again(&self, pr: i32, before: i64) {
        let open = self.live_entries(BRANCH).await;
        assert_eq!(open.len(), 1, "{open:?}");
        let (id, number, asked) = open[0];
        assert_eq!(number, pr);
        assert!(id > before, "a new entry");
        assert_eq!(asked, None, "the queue asks again");
        let s = self.story("writer").await;
        assert_eq!(s.state, state::QUEUED);
        assert_eq!(s.queue_entry_id, Some(id));
        assert_eq!(s.pr_number, Some(pr));
    }

    fn runs(&self) -> usize {
        self.fake
            .with(|s| s.runs.iter().filter(|r| r.step != Step::Check).count())
    }

    /// Nothing was merged: no revert, and the branch is back at the judged head.
    async fn assert_restored(&self, decision: i64, head: &str) {
        {
            let calls = self.undo.calls.lock().unwrap();
            assert!(calls.reverts.is_empty(), "nothing was merged");
            assert_eq!(calls.restored, [(BRANCH.to_owned(), head.to_owned())]);
            assert!(calls.reapplied.is_empty());
        }
        assert_eq!(self.undo_state(decision).await, "done");
    }

    /// One revert of `numbers`, oldest first, is in the queue; until it merges, nothing is
    /// asked and no step runs. Then it is merged.
    async fn merge_revert(&self, decision: i64, numbers: &[i32], accept: bool) {
        let runs = self.runs();
        if accept {
            self.accept_settle().await;
        } else {
            self.settle().await;
        }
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
        assert!(self.open_items().await.is_empty());
        assert_eq!(self.runs(), runs, "no step runs while the undo is open");
        sqlx::query("update queue_entries set state = 'merged', merged_sha = $2 where branch = $1")
            .bind(branch)
            .bind(merge_sha(REVERT_PR))
            .execute(&self.db.pool)
            .await
            .unwrap();
        if accept {
            self.accept_settle().await;
        } else {
            self.settle().await;
        }
        assert_eq!(self.undo_state(decision).await, "done");
        assert_eq!(self.runs(), runs);
    }

    /// The judged change of `writer` is on a fresh branch with a new pull request.
    async fn assert_reapplied(&self, old_pr: i32) -> i32 {
        {
            let calls = self.undo.calls.lock().unwrap();
            assert_eq!(calls.reverts.len(), 1);
            assert_eq!(calls.reapplied, [(BRANCH.to_owned(), HEAD.to_owned())]);
            assert!(calls.restored.is_empty());
        }
        assert_eq!(self.fake.with(|s| s.prs.len()), 1, "one new pull request");
        let s = self.story("writer").await;
        assert_eq!(s.merge_sha, None, "its merge is reverted");
        let pr = s.pr_number.unwrap();
        assert_ne!(pr, old_pr, "the merged pull request is not used again");
        pr
    }

    /// `writer` fails in Build over budget, bureau42 answers `retry` and records `head`
    /// (`true`: the head before the rerun), and Build runs again to a queued pull request.
    /// Returns the decision, the first item and the recorded head.
    async fn retried_build(&self, record_head: bool) -> (i64, i64, Option<String>) {
        self.plan(&[("writer", &[])]).await;
        self.set_story_state("writer", state::READY).await;
        self.fake.with(|s| {
            s.test.push_back(StepScript::ok(vec![commit(
                "Test 3/writer",
                &[(TEST_FILE, &["def test_writes_rows():", "    assert False"])],
            )]));
            s.build
                .push_back(StepScript::failed(FailReason::Budget, "over budget"));
            s.build.push_back(StepScript::ok(vec![commit(
                "Build 3/writer",
                &[(CODE_FILE, &["def write(rows): ..."])],
            )]));
            s.ci_for_pushes.extend([
                ci_red(vec![failed_test("tests.test_export", "test_writes_rows")]),
                ci_green(),
            ]);
        });
        for _ in 0..3 {
            self.tick().await;
        }
        let s = self.story("writer").await;
        assert_eq!(s.state, state::EXCEPTION);
        let first = s.inbox_item_id.unwrap();
        let head = record_head.then(|| s.red_sha.clone().unwrap());
        let decision = self
            .decided("retry", self.writer(), first, "retry", head.as_deref())
            .await;
        for _ in 0..10 {
            if self.tick().await == Outcome::Waiting {
                break;
            }
        }
        assert_eq!(self.story("writer").await.state, state::QUEUED);
        (decision, first, head)
    }

    /// The Build exception of `writer` is asked again.
    async fn build_asked_again(&self, before: i64) -> Item {
        let s = self.story("writer").await;
        assert_eq!(s.state, state::EXCEPTION);
        assert_eq!(s.resume_state.as_deref(), Some(state::BUILDING));
        let item = self.retry_asked_again(before).await;
        assert_eq!(s.inbox_item_id, Some(item.id));
        assert!(item.title.contains("Build"), "{}", item.title);
        item
    }

    /// The Accept run fails over budget, bureau42 answers `retry`, and Accept runs again.
    /// Returns the decision and the first item; the rerun rests in the queue.
    async fn retried_accept(&self) -> (i64, i64) {
        self.fake.with(|s| {
            s.accept
                .push_back(StepScript::failed(FailReason::Budget, "over budget"));
            s.accept.push_back(StepScript::ok(vec![commit(
                "Accept 3: Export as CSV",
                &[(ACCEPT_FILE, &["def test_two_lines():", "    assert True"])],
            )]));
            s.ci_for_pushes.push_back(ci_green());
        });
        self.accept_tick().await;
        let a = self.accept_row().await;
        assert_eq!(a.state, accept::state::EXCEPTION);
        let first = a.inbox_item_id.unwrap();
        let thing = format!("acceptance {}", self.feature);
        let decision = self.decided("retry", thing, first, "retry", None).await;
        for _ in 0..10 {
            if self.accept_tick().await == Outcome::Waiting {
                break;
            }
        }
        assert_eq!(self.accept_row().await.state, accept::state::QUEUED);
        (decision, first)
    }

    /// The Accept exception is asked again, and the feature is `built`.
    async fn accept_asked_again(&self, before: i64) {
        let a = self.accept_row().await;
        assert_eq!(a.state, accept::state::EXCEPTION);
        assert_eq!(a.resume_state.as_deref(), Some(accept::state::READY));
        let item = self.retry_asked_again(before).await;
        assert_eq!(a.inbox_item_id, Some(item.id));
        assert_eq!(self.feature_state().await, "built");
    }
}

#[tokio::test]
async fn f179_undo_of_a_story_protected_path_approval_not_merged_queues_the_judged_head_again() {
    let w = world("building").await;
    w.plan(&[("writer", &[])]).await;
    w.with_pr("writer", 62, state::QUEUED).await;
    let entry = w.story_entry("writer", 62, "queued").await;
    let decision = w.protected_path(entry, "approve").await;
    w.request_undo(decision).await;

    w.settle().await;

    w.assert_restored(decision, HEAD).await;
    assert_eq!(w.entry_state(entry).await, "cancelled");
    w.queued_again(62, entry).await;
    assert_eq!(w.runs(), 0, "no step runs");
    w.db.drop().await;
}

#[tokio::test]
async fn f179_undo_of_a_story_protected_path_merged_reverts_it_and_the_shipped_ones_after_it() {
    let w = world("building").await;
    w.plan(&[
        ("base", &[]),
        ("writer", &[]),
        ("button", &["writer"]),
        ("help", &["button"]),
    ])
    .await;
    w.with_pr("base", 61, state::QUEUED).await;
    let base = w.story_entry("base", 61, "queued").await;
    w.ship("base", base, 180).await;
    w.with_pr("writer", 62, state::QUEUED).await;
    let writer = w.story_entry("writer", 62, "queued").await;
    let decision = w.protected_path(writer, "approve").await;
    w.ship("writer", writer, 120).await;
    w.with_pr("button", 63, state::QUEUED).await;
    let button = w.story_entry("button", 63, "queued").await;
    w.ship("button", button, 60).await;
    w.request_undo(decision).await;

    w.merge_revert(decision, &[62, 63], false).await;

    let pr = w.assert_reapplied(62).await;
    w.queued_again(pr, writer).await;
    assert_eq!(w.story("base").await.state, state::SHIPPED);
    let later = w.story("button").await.state;
    assert!(
        later != state::SHIPPED && later != state::SATISFIED,
        "a reverted story is not shipped: {later}"
    );
    assert_eq!(w.story("help").await.state, state::WAITING);
    w.db.drop().await;
}

#[tokio::test]
async fn f179_undo_of_a_story_send_back_not_merged_queues_the_judged_head_again() {
    let w = world("building").await;
    w.plan(&[("writer", &[])]).await;
    w.with_pr("writer", 62, state::QUEUED).await;
    let entry = w.story_entry("writer", 62, "failed").await;
    let decision = w.protected_path(entry, "send back").await;
    // The send back let Build run again: it has not run yet.
    sqlx::query(
        "update stories set state = 'building', green_sha = null, queue_entry_id = null,
             input = 'Quote every field.' where feature_id = $1",
    )
    .bind(w.feature)
    .execute(&w.db.pool)
    .await
    .unwrap();
    w.request_undo(decision).await;

    w.settle().await;

    w.assert_restored(decision, HEAD).await;
    w.queued_again(62, entry).await;
    assert_eq!(w.runs(), 0, "the work the send back let through is stopped");
    w.db.drop().await;
}

#[tokio::test]
async fn f179_undo_of_a_story_send_back_merged_reverts_what_the_rerun_merged() {
    let w = world("building").await;
    w.plan(&[("writer", &[]), ("other", &[])]).await;
    w.with_pr("writer", 62, state::QUEUED).await;
    let judged = w.story_entry("writer", 62, "failed").await;
    let decision = w.protected_path(judged, "send back").await;
    // The rerun merged, and so did a story the send back started nothing of.
    let rerun = w.story_entry("writer", 62, "queued").await;
    w.ship("writer", rerun, 120).await;
    w.with_pr("other", 63, state::QUEUED).await;
    let other = w.story_entry("other", 63, "queued").await;
    w.ship("other", other, 60).await;
    w.request_undo(decision).await;

    w.merge_revert(decision, &[62], false).await;

    let pr = w.assert_reapplied(62).await;
    w.queued_again(pr, rerun).await;
    assert_eq!(w.story("other").await.state, state::SHIPPED);
    w.db.drop().await;
}

#[tokio::test]
async fn f179_undo_of_a_story_retry_not_merged_goes_back_to_the_head_before_it_and_asks_again() {
    let w = world("building").await;
    let (decision, first, head) = w.retried_build(true).await;
    let entry = w.story("writer").await.queue_entry_id.unwrap();
    let runs = w.runs();
    w.request_undo(decision).await;

    w.settle().await;

    w.assert_restored(decision, &head.unwrap()).await;
    assert_eq!(w.entry_state(entry).await, "cancelled");
    assert!(w.live_entries(BRANCH).await.is_empty());
    assert_eq!(w.runs(), runs, "the undone retry is not run again");
    w.build_asked_again(first).await;
    w.db.drop().await;
}

#[tokio::test]
async fn f179_undo_of_a_story_retry_without_a_recorded_head_keeps_the_branch_and_says_so() {
    let w = world("building").await;
    let (decision, first, _) = w.retried_build(false).await;
    w.request_undo(decision).await;

    w.settle().await;

    {
        let calls = w.undo.calls.lock().unwrap();
        assert!(calls.reverts.is_empty() && calls.restored.is_empty());
        assert!(calls.reapplied.is_empty());
    }
    assert_eq!(w.undo_state(decision).await, "done");
    let item = w.build_asked_again(first).await;
    let body = item.body.to_lowercase();
    assert!(
        body.contains("head") && body.contains("branch"),
        "{}",
        item.body
    );
    w.db.drop().await;
}

#[tokio::test]
async fn f179_undo_of_a_story_retry_merged_reverts_what_the_rerun_merged_and_asks_again() {
    let w = world("building").await;
    let (decision, first, _) = w.retried_build(true).await;
    let s = w.story("writer").await;
    let (entry, pr) = (s.queue_entry_id.unwrap(), s.pr_number.unwrap());
    sqlx::query("update queue_entries set state = 'merged', merged_sha = $2 where id = $1")
        .bind(entry)
        .bind(merge_sha(pr))
        .execute(&w.db.pool)
        .await
        .unwrap();
    w.tick().await;
    assert_eq!(w.story("writer").await.state, state::SHIPPED);
    w.request_undo(decision).await;

    w.merge_revert(decision, &[pr], false).await;

    w.build_asked_again(first).await;
    assert_eq!(w.story("writer").await.merge_sha, None);
    w.db.drop().await;
}

#[tokio::test]
async fn bug461_a_conflicting_reapply_is_asked_once_and_not_retried() {
    let w = world("building").await;
    let decision = open_undo_before_button(&w).await;
    *w.undo.conflicts.lock().unwrap() = Some(CODE_FILE.into());
    // The revert is published, then merged.
    w.settle().await;
    assert_eq!(w.undo_state(decision).await, "reverting");
    sqlx::query("update queue_entries set state = 'merged', merged_sha = $2 where branch = $1")
        .bind(format!("undo/{decision}"))
        .bind(merge_sha(REVERT_PR))
        .execute(&w.db.pool)
        .await
        .unwrap();

    // A tick that fails is tried again on the next pass, as the daemon does.
    for _ in 0..10 {
        let _ = w.lane.tick(w.feature, "writer").await;
    }

    assert_eq!(
        w.undo.calls.lock().unwrap().reapplied.len(),
        1,
        "the re-apply is not tried again while the question is open"
    );
    let items = w.open_items().await;
    assert_eq!(items.len(), 1, "one item is raised");
    let item = &items[0];
    assert_eq!(item.kind, "exception");
    let text = format!("{}\n{}", item.title, item.body);
    for named in ["writer", BRANCH, CODE_FILE] {
        assert!(text.contains(named), "{named} is not named: {text}");
    }
    w.db.drop().await;
}

/// `writer` is shipped and its protected-path approval is to be undone; `button` comes after
/// it.
async fn open_undo_before_button(w: &World) -> i64 {
    w.plan(&[("writer", &[]), ("button", &["writer"])]).await;
    w.with_pr("writer", 62, state::QUEUED).await;
    let writer = w.story_entry("writer", 62, "queued").await;
    let decision = w.protected_path(writer, "approve").await;
    w.ship("writer", writer, 120).await;
    w.request_undo(decision).await;
    decision
}

#[tokio::test]
async fn f179_no_story_after_an_open_undo_starts() {
    for before in [state::WAITING, state::READY] {
        let w = world("building").await;
        open_undo_before_button(&w).await;
        w.set_story_state("button", before).await;
        let stepper: Arc<dyn StoryStepper> =
            Arc::new(StoryLane::new(w.db.pool.clone(), w.ports.clone()).with_undo(w.undo.clone()));
        let sched = Scheduler::new(
            w.db.pool.clone(),
            w.fake.clone(),
            w.design.clone(),
            stepper,
            2.0,
        );

        for _ in 0..3 {
            sched.run_repo(w.repo).await.unwrap();
            sched.idle().await;
        }

        let started: bool = sqlx::query_scalar(
            "select started_at is not null from stories where story_id = 'button'",
        )
        .fetch_one(&w.db.pool)
        .await
        .unwrap();
        assert!(!started, "{before}: button did not start");
        assert_eq!(w.runs(), 0, "{before}: no step runs");
        w.db.drop().await;
    }
}

#[tokio::test]
async fn f179_a_green_story_after_an_open_undo_is_not_queued() {
    let w = world("building").await;
    open_undo_before_button(&w).await;
    w.with_pr("button", 63, state::GREEN).await;

    for _ in 0..3 {
        w.lane.tick(w.feature, "button").await.unwrap();
    }

    assert!(w.live_entries("story/3/button").await.is_empty());
    assert_eq!(w.runs(), 0);
    w.db.drop().await;
}

#[tokio::test]
async fn f179_a_queued_story_after_an_undone_one_does_not_merge() {
    let w = world("building").await;
    let decision = open_undo_before_button(&w).await;
    w.with_pr("button", 63, state::QUEUED).await;
    let button = w.story_entry("button", 63, "queued").await;

    w.settle().await;

    assert_eq!(w.undo_state(decision).await, "reverting");
    assert!(
        w.live_entries("story/3/button").await.is_empty(),
        "entry {button} is {}",
        w.entry_state(button).await
    );
    assert_eq!(w.runs(), 0);
    w.db.drop().await;
}

#[tokio::test]
async fn f179_undo_of_an_accept_retry_not_merged_stops_the_work_and_asks_again() {
    let w = world("built").await;
    let (decision, first) = w.retried_accept().await;
    let entry = w.accept_row().await.queue_entry_id.unwrap();
    let runs = w.runs();
    w.request_undo(decision).await;

    w.accept_settle().await;

    assert!(w.undo.calls.lock().unwrap().reverts.is_empty());
    assert_eq!(w.undo_state(decision).await, "done");
    assert_eq!(w.entry_state(entry).await, "cancelled");
    assert!(w.live_entries("accept/3").await.is_empty());
    assert_eq!(w.runs(), runs, "the undone retry is not run again");
    w.accept_asked_again(first).await;
    w.db.drop().await;
}

#[tokio::test]
async fn f179_undo_of_an_accept_retry_merged_reverts_what_the_rerun_merged_and_asks_again() {
    let w = world("built").await;
    let (decision, first) = w.retried_accept().await;
    let a = w.accept_row().await;
    let (entry, pr) = (a.queue_entry_id.unwrap(), a.pr_number.unwrap());
    sqlx::query("update queue_entries set state = 'merged', merged_sha = $2 where id = $1")
        .bind(entry)
        .bind(merge_sha(pr))
        .execute(&w.db.pool)
        .await
        .unwrap();
    w.accept_tick().await;
    assert_eq!(w.feature_state().await, "accepted");
    w.request_undo(decision).await;

    w.merge_revert(decision, &[pr], true).await;

    w.accept_asked_again(first).await;
    w.db.drop().await;
}
