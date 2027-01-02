//! Acceptance tests of feature #179, "Auto mode for time away from the keyboard, with a review of
//! its decisions": one test per scenario of its acceptance demo. The commands run on the built
//! `b42`; the pass, the lanes, the merge queue and the board are the real ones, on a fake agent, a
//! fake GitHub and a fake deploy. "2 minutes pass" is done by moving the stored times back.

mod common;

use anyhow::Result;
use async_trait::async_trait;
use b42_auto::classify::{Case, Thing};
use b42_auto::decide::{self, Decider, Diff, GitHub, Outcome, Pull, Request, RunningBuild};
use b42_auto::replay::{self, Judge, Span, Verdict};
use b42_auto::rules::{Change, ChangedFile, Changes};
use b42_auto::switch::{self, Switch};
use b42_board::auto::{AutoMode, AutoWriter};
use b42_board::model::{App, Key};
use b42_bug::fakes::{Fake, ci_green};
use b42_bug::ports::{Inbox, Queue, RepoRef, Step};
use b42_feature::FeatureInbox;
use b42_feature::fakes::FakeDesign;
use b42_feature::state::State;
use b42_inbox::Notifier;
use b42_inbox::store::{self, Item};
use b42_queue::engine::{RunOpts, run_repo};
use b42_queue::fake::{FakeForge, FakePr};
use b42_testdb::TestSchema;
use b42_wire::deploy::{MainState, Offers};
use b42_wire::inbox::DbInbox;
use b42_wire::queue::DbQueue;
use common::b42;
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const REPO: &str = "bureau42";
const GITHUB: &str = "someone/bureau42";
const QUEUE_FILE: &str = "crates/b42-queue/src/engine.rs";
const WHY: &str = "the change does what the item says";
const UNDO: &str = "revert the pull request";

// The world of a scenario.

struct Quiet;

impl Notifier for Quiet {
    fn notify(&self, _: &str, _: &str) {}
}

struct World {
    db: TestSchema,
    pool: PgPool,
    home: tempfile::TempDir,
    repo: i64,
}

impl World {
    async fn new() -> World {
        let db = TestSchema::create("f179").await;
        let home = tempfile::tempdir().unwrap();
        let out = b42(&["migrate"], &db.url, home.path());
        assert!(out.status.success(), "{out:?}");
        let pool = b42_store::connect(&db.url).await.unwrap();
        let repo = sqlx::query_scalar(
            "insert into repos (name, github, default_branch) values ($1, $2, 'main') returning id",
        )
        .bind(REPO)
        .bind(GITHUB)
        .fetch_one(&pool)
        .await
        .unwrap();
        World {
            db,
            pool,
            home,
            repo,
        }
    }

    /// `b42 <args>`, which must succeed; what it printed.
    fn b42(&self, args: &[&str]) -> String {
        let out = b42(args, &self.db.url, self.home.path());
        assert!(out.status.success(), "b42 {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn inbox(&self) -> Arc<DbInbox> {
        Arc::new(DbInbox::new(self.pool.clone(), Arc::new(Quiet)))
    }

    async fn item(&self, id: i64) -> Item {
        store::list(&self.pool, true)
            .await
            .unwrap()
            .into_iter()
            .find(|i| i.id == id)
            .unwrap_or_else(|| panic!("no item {id}"))
    }

    async fn answered_by(&self, id: i64) -> String {
        sqlx::query_scalar("select answered_by from inbox_items where id = $1")
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn pass(&self, agent: &Agent, github: &Hub) {
        decide::pass(&self.pool, agent, github, &Build("running0"))
            .await
            .unwrap();
    }

    /// `minutes` go by: every time auto mode stored moves back.
    async fn minutes_pass(&self, minutes: i32) {
        sqlx::query(
            "update auto_mode set on_since = on_since - make_interval(mins => $1),
             ends_at = ends_at - make_interval(mins => $1)",
        )
        .bind(minutes)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// A feature in `state` that asks the owner with an item of `kind`.
    async fn asking_feature(&self, issue: i32, kind: &str, state: State) -> i64 {
        b42_feature::store::insert_new(&self.pool, self.repo, issue, "A feature", "Body.")
            .await
            .unwrap();
        let id: i64 = sqlx::query_scalar("select id from features where issue_number = $1")
            .bind(issue)
            .fetch_one(&self.pool)
            .await
            .unwrap();
        let item = FeatureInbox::raise(
            &*self.inbox(),
            kind,
            &format!("feature #{issue}"),
            &format!("The {kind} of F{issue}"),
            "What the feature is about.",
            &["approve", "send back", "drop"],
        )
        .await
        .unwrap();
        let mut f = b42_feature::store::get(&self.pool, id)
            .await
            .unwrap()
            .unwrap();
        f.state = state.as_str().into();
        f.pr_number = Some(issue + 1000);
        f.inbox_item_id = Some(item);
        b42_feature::store::save(&self.pool, &f).await.unwrap();
        item
    }

    async fn bug(&self, issue: i32) -> b42_bug::store::Bug {
        b42_bug::store::insert_new(&self.pool, self.repo, issue, "A bug", "It fails.")
            .await
            .unwrap();
        let id: i64 = sqlx::query_scalar("select id from bugs where issue_number = $1")
            .bind(issue)
            .fetch_one(&self.pool)
            .await
            .unwrap();
        b42_bug::store::get(&self.pool, id).await.unwrap().unwrap()
    }

    /// A bug whose exception offers `retry`.
    async fn retry_item(&self, issue: i32) -> i64 {
        let mut bug = self.bug(issue).await;
        let item = Inbox::raise_exception(
            &*self.inbox(),
            &format!("bug #{issue}"),
            "CI is red after the fix",
            "One test failed.",
            &["retry", "drop"],
        )
        .await
        .unwrap();
        bug.state = "exception".into();
        bug.resume_state = Some("red".into());
        bug.inbox_item_id = Some(item);
        b42_bug::store::save(&self.pool, &bug).await.unwrap();
        item
    }

    /// A bug whose fix, pull request `pr`, is in the merge queue.
    async fn queued_bug(&self, issue: i32, pr: i32) -> i64 {
        let mut bug = self.bug(issue).await;
        let repo = RepoRef {
            id: self.repo,
            name: REPO.into(),
            github: GITHUB.into(),
            default_branch: "main".into(),
        };
        let branch = format!("bug/{issue}");
        let entry = DbQueue::new(self.pool.clone())
            .enqueue(&repo, pr, &branch)
            .await
            .unwrap();
        bug.state = "queued".into();
        bug.branch = Some(branch);
        bug.red_sha = Some("red0".into());
        bug.green_sha = Some(format!("head{pr}"));
        bug.pr_number = Some(pr);
        bug.queue_entry_id = Some(entry);
        b42_bug::store::save(&self.pool, &bug).await.unwrap();
        bug.id
    }

    async fn run_queue(&self, forge: &FakeForge) {
        let opts = RunOpts {
            poll: Duration::from_millis(10),
            timeout: Duration::from_secs(5),
        };
        run_repo(&self.pool, forge, REPO, &opts).await.unwrap();
    }

    /// The item the merge queue raised for pull request `pr`.
    async fn asked(&self, pr: i32) -> i64 {
        let item: Option<i64> = sqlx::query_scalar(
            "select ask_item_id from queue_entries where pr_number = $1 order by id desc limit 1",
        )
        .bind(pr)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        item.unwrap_or_else(|| panic!("the queue asked nothing about #{pr}"))
    }

    async fn board(&self) -> App {
        App::new(b42_board::db::load_board(&self.pool).await.unwrap())
    }
}

/// The merge queue's GitHub: these pull requests, each changing `crates/b42-queue/**`.
fn queue_forge(prs: &[(i32, &str)]) -> FakeForge {
    let forge = FakeForge::with(prs.iter().map(|(number, branch)| {
        let mut pr = FakePr::new(&format!("head{number}"));
        pr.head_ref = (*branch).into();
        pr.files = vec![b42_queue::forge::ChangedFile {
            path: QUEUE_FILE.into(),
            previous: None,
            blob: Some(format!("blob{number}")),
        }];
        (*number, pr)
    }));
    forge.set_config("ask = [\"crates/b42-queue/**\"]\n");
    forge
}

// The fake agent, GitHub and build.

/// Approves everything, reports nothing unsure, and rules out every risk.
struct Agent;

impl Decider for Agent {
    async fn decide(&self, request: &Request) -> Result<Outcome> {
        let answer = match request.classified.case {
            Case::Retry => "retry",
            Case::Permission => "deny",
            _ => "approve",
        };
        let text = serde_json::json!({
            "answer": answer,
            "data_loss": "none",
            "changes_adr_or_str": "no",
            "unsure": "no",
            "not_undoable": "no",
            "why": WHY,
            "undo": UNDO,
        });
        Ok(Outcome::Proposal {
            text: text.to_string(),
            run: None,
        })
    }
}

impl Judge for Agent {
    async fn same_meaning(&self, _: &Item, _: &str, _: &str) -> Result<bool> {
        Ok(false)
    }
}

fn diff(files: &[(&str, Change, &str)]) -> Diff {
    Diff {
        changes: Changes {
            files: files
                .iter()
                .map(|(path, change, content)| ChangedFile {
                    path: (*path).into(),
                    previous: None,
                    change: *change,
                    content: Some((*content).into()),
                })
                .collect(),
            complete: true,
        },
        text: files
            .iter()
            .map(|f| format!("{}\n{}\n", f.0, f.2))
            .collect(),
        blobs: files
            .iter()
            .map(|f| (f.0.to_owned(), Some(format!("blob of {}", f.0))))
            .collect(),
    }
}

fn plain() -> Diff {
    diff(&[("docs/features/1/feature.md", Change::Added, "# A feature")])
}

fn migration(sql: &str) -> Diff {
    diff(&[(
        "crates/b42-store/migrations/0900_change.sql",
        Change::Added,
        sql,
    )])
}

/// bureau42's own repository. A pull request not listed changes a document only.
#[derive(Default)]
struct Hub {
    pulls: HashMap<i64, Diff>,
    /// What a deploy of this commit changes.
    compares: Mutex<HashMap<String, Diff>>,
}

fn copy(d: &Diff) -> Diff {
    Diff {
        changes: d.changes.clone(),
        text: d.text.clone(),
        blobs: d.blobs.clone(),
    }
}

impl GitHub for Hub {
    async fn pull(&self, item: i64, _: &Thing) -> Result<Pull> {
        Ok(Pull {
            head: "head".into(),
            own_repository: true,
            diff: self.pulls.get(&item).map(copy).unwrap_or_else(plain),
        })
    }

    async fn head(&self, _: i64, _: &Thing) -> Result<String> {
        Ok("head".into())
    }

    async fn compare(&self, _: &str, head: &str) -> Result<Diff> {
        Ok(copy(&self.compares.lock().unwrap()[head]))
    }
}

struct Build(&'static str);

impl RunningBuild for Build {
    fn running(&self) -> Option<String> {
        Some(self.0.into())
    }
}

/// The green head of the default branch that a deploy offers.
struct Main(Mutex<String>);

#[async_trait]
impl MainState for Main {
    async fn head(&self, _: &RepoRef) -> Result<(String, bool)> {
        Ok((self.0.lock().unwrap().clone(), true))
    }

    async fn titles(&self, _: &RepoRef, base: &str, head: &str) -> Result<Vec<String>> {
        Ok(if base == head {
            vec![]
        } else {
            vec!["#1 A change".into()]
        })
    }

    async fn migrations(&self, _: &RepoRef, _: &str) -> Result<Vec<String>> {
        Ok(vec![])
    }
}

// The scenarios.

#[tokio::test]
async fn bureau42_answers_while_the_owner_is_away() {
    // Given a feature at T1 whose pull request changes no ADR and no StR
    let w = World::new().await;
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.files.insert(
            "docs/features/7/feature.md".into(),
            "# Export\n\n## Acceptance demo\n\nScenario: export\n\n- Given a list\n".into(),
        );
    });
    let lane = b42_feature::FeatureLane::new(
        w.pool.clone(),
        b42_feature::Ports {
            forge: fake.clone(),
            code: fake.clone(),
            runner: fake.clone(),
            inbox: w.inbox(),
            host: Arc::new(FakeDesign::default()),
            queue: Arc::new(DbQueue::new(w.pool.clone())),
        },
    );
    b42_feature::store::insert_new(&w.pool, w.repo, 7, "Export", "Export the list.")
        .await
        .unwrap();
    let id: i64 = sqlx::query_scalar("select id from features")
        .fetch_one(&w.pool)
        .await
        .unwrap();
    let mut f = b42_feature::store::get(&w.pool, id).await.unwrap().unwrap();
    f.transition(State::Shaped).unwrap();
    f.pr_number = Some(70);
    b42_feature::store::save(&w.pool, &f).await.unwrap();
    lane.tick(id).await.unwrap();
    let f = b42_feature::store::get(&w.pool, id).await.unwrap().unwrap();
    let item = f.inbox_item_id.expect("the feature asks at T1");
    assert_eq!(w.item(item).await.kind, "intent");

    // When the owner runs `b42 auto on --for 8h` and waits 2 minutes
    w.b42(&["auto", "on", "--for", "8h"]);
    w.minutes_pass(2).await;
    w.pass(&Agent, &Hub::default()).await;

    // Then the item reads `approve`, and Design starts with no owner touch
    assert_eq!(w.item(item).await.answer.as_deref(), Some("approve"));
    assert_eq!(w.answered_by(item).await, "bureau42");
    for _ in 0..2 {
        // The fake Design run has no script: only that it starts is judged.
        let _ = lane.tick(id).await;
    }
    assert!(
        fake.with(|s| s.runs.iter().any(|r| r.step == Step::Design)),
        "no Design run started"
    );

    // And `b42 auto review` lists it with question, answer, why and undo
    let list = w.b42(&["auto", "review"]);
    assert!(list.contains("question: Intent of F7: Export"), "{list}");
    assert!(list.contains("answer: approve"), "{list}");
    assert!(list.contains(&format!("why: {WHY}")), "{list}");
    assert!(list.contains(&format!("undo: {UNDO}")), "{list}");
}

/// The board's writer of auto mode, on the switch that `b42 auto` uses.
struct BoardSwitch(Switch);

impl AutoWriter for BoardSwitch {
    fn on(&mut self, lasting: Duration) -> Result<()> {
        self.0.on(Some(lasting)).map_err(anyhow::Error::msg)
    }
    fn off(&mut self) -> Result<()> {
        self.0.off().map_err(anyhow::Error::msg)
    }
    fn keep(&mut self, _: i64) -> Result<()> {
        anyhow::bail!("not used")
    }
    fn undo(&mut self, _: i64) -> Result<()> {
        anyhow::bail!("not used")
    }
}

#[tokio::test]
async fn a_time_is_required_and_the_board_shows_it() {
    // Given auto mode is off
    let w = World::new().await;
    assert!(!switch::is_on(&w.pool).await.unwrap());

    // When the owner presses the board's key and enters `8h`
    let view = b42_board::db::load_board(&w.pool).await.unwrap();
    let url = w.db.url.clone();
    std::thread::spawn(move || {
        let writer = BoardSwitch(Switch::open(&url).unwrap());
        let mut app = App::new(view).with_auto_writer(Box::new(writer));
        app.key(Key::Char('a'));
        app.key(Key::Char('8'));
        app.key(Key::Char('h'));
        app.key(Key::Enter);
        assert_eq!(app.message, None);
    })
    .join()
    .unwrap();

    // Then the board shows that auto mode is on, since when and until when
    let state = switch::state(&w.pool).await.unwrap().expect("switched on");
    assert!(switch::is_on(&w.pool).await.unwrap());
    let lasting = state.ends_at.duration_since(state.on_since).unwrap();
    assert_eq!(lasting.as_secs(), 8 * 60 * 60);
    let app = w.board().await;
    let Some(AutoMode::On { since, until }) = app.data.auto.clone() else {
        panic!("the board does not say on: {:?}", app.data.auto);
    };
    assert_ne!(since, until);
    let frame = b42_board::render::frame_text(&app, 120, 40);
    let banner = format!("AUTO since {since} until {until}");
    assert!(frame.contains(&banner), "{frame}");

    // And `b42 auto on` without `--for` is refused
    let out = b42(&["auto", "on"], &w.db.url, w.home.path());
    assert!(!out.status.success(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("--for"),
        "{out:?}"
    );
    let after = switch::state(&w.pool).await.unwrap().unwrap();
    assert_eq!(after.ends_at, state.ends_at);
}

#[tokio::test]
async fn adrs_and_stakeholder_requirements_wait() {
    // Given auto mode is on
    let w = World::new().await;
    w.b42(&["auto", "on", "--for", "8h"]);

    // When a T1 item adds a StR and a T2 item adds an ADR
    let t1 = w.asking_feature(1, "intent", State::Shaped).await;
    let t2 = w.asking_feature(2, "cut", State::Cut).await;
    // A third item that changes neither shows that the pass does answer.
    let other = w.asking_feature(3, "intent", State::Shaped).await;
    let mut hub = Hub::default();
    hub.pulls.insert(
        t1,
        diff(&[(
            "docs/requirements/stakeholder.md",
            Change::Modified,
            "### StR-99 A new requirement",
        )]),
    );
    hub.pulls.insert(
        t2,
        diff(&[(
            "docs/arc42/09-decisions/ADR-0099-a-decision.md",
            Change::Added,
            "# ADR-0099",
        )]),
    );
    w.pass(&Agent, &hub).await;

    // Then both stay open for the owner
    assert_eq!(w.item(t1).await.answer, None);
    assert_eq!(w.item(t2).await.answer, None);
    assert_eq!(w.item(other).await.answer.as_deref(), Some("approve"));
}

#[tokio::test]
async fn a_safe_deploy_goes_out_a_risky_one_waits() {
    // Given auto mode is on
    let w = World::new().await;
    w.b42(&["auto", "on", "--for", "8h"]);
    let main = Main(Mutex::new("safe111".into()));
    let started: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let start = |sha: &str| {
        started.lock().unwrap().push(sha.to_owned());
        Ok(())
    };
    let offers = |running: &'static str| Offers {
        pool: &w.pool,
        host: &main,
        notifier: &Quiet,
        repo: REPO,
        running,
        start: &start,
    };
    let offered = async |sha: &str| -> i64 {
        sqlx::query_scalar("select inbox_item_id from deploy_offers where sha = $1")
            .bind(sha)
            .fetch_one(&w.pool)
            .await
            .unwrap()
    };
    let hub = Hub::default();
    hub.compares.lock().unwrap().extend([
        (
            "safe111".to_owned(),
            migration("alter table bugs add column note text;"),
        ),
        (
            "risky22".to_owned(),
            migration("alter table bugs drop column detail;"),
        ),
    ]);

    // When a `deploy` item adds a nullable column
    offers("running0").pass().await.unwrap();
    let safe = offered("safe111").await;
    assert_eq!(w.item(safe).await.kind, "deploy");
    w.pass(&Agent, &hub).await;

    // Then it reads `approve`, and the deploy starts
    assert_eq!(w.item(safe).await.answer.as_deref(), Some("approve"));
    offers("running0").pass().await.unwrap();
    assert_eq!(*started.lock().unwrap(), ["safe111"]);

    // When a later `deploy` item drops a column
    *main.0.lock().unwrap() = "risky22".into();
    offers("safe111").pass().await.unwrap();
    let risky = offered("risky22").await;
    decide::pass(&w.pool, &Agent, &hub, &Build("safe111"))
        .await
        .unwrap();

    // Then it stays open for the owner
    assert_eq!(w.item(risky).await.answer, None);
    offers("safe111").pass().await.unwrap();
    assert_eq!(*started.lock().unwrap(), ["safe111"]);
}

#[tokio::test]
async fn a_bug_fixes_itself_over_a_protected_path() {
    // Given auto mode is on and a bug fix changes `crates/b42-queue/**`
    let w = World::new().await;
    w.b42(&["auto", "on", "--for", "8h"]);
    w.queued_bug(5, 50).await;
    let forge = queue_forge(&[(50, "bug/5")]);

    // When its protected-path item is raised in bureau42's own repository
    w.run_queue(&forge).await;
    let item = w.asked(50).await;
    assert_eq!(forge.pr_state(50).merged, None);
    let mut hub = Hub::default();
    // The same diff as the queue sees it.
    let mut fix = diff(&[(QUEUE_FILE, Change::Modified, "fn fixed() {}")]);
    fix.blobs = vec![(QUEUE_FILE.into(), Some("blob50".into()))];
    hub.pulls.insert(item, fix);
    w.pass(&Agent, &hub).await;

    // Then bureau42 answers it, and the fix merges once approved and green
    let left: Vec<String> = sqlx::query_scalar("select why from auto_left where item_id = $1")
        .bind(item)
        .fetch_all(&w.pool)
        .await
        .unwrap();
    assert_eq!(
        w.item(item).await.answer.as_deref(),
        Some("approve"),
        "bureau42 did not answer: {left:?}"
    );
    assert_eq!(w.answered_by(item).await, "bureau42");
    w.run_queue(&forge).await;
    assert!(forge.pr_state(50).merged.is_some());
}

#[tokio::test]
async fn review_and_undo() {
    // Given auto mode approved a merge of `crates/b42-queue/**`, and it is merged
    let w = World::new().await;
    w.b42(&["auto", "on", "--for", "8h"]);
    let bug = w.queued_bug(5, 50).await;
    // The fake code host numbers the pull requests it opens from 101: the revert, then the
    // change applied again.
    let forge = queue_forge(&[(50, "bug/5"), (101, "undo/1"), (102, "bug/5-undo-1")]);
    w.run_queue(&forge).await;
    let approved = w.asked(50).await;
    // The approval is recorded here as the pass records one. The pass itself leaves this path
    // to the owner: `a_bug_fixes_itself_over_a_protected_path` judges that.
    let mut tx = w.pool.begin().await.unwrap();
    store::answer_as_bureau42(&mut tx, approved, "approve", None)
        .await
        .unwrap();
    let period = switch::state(&mut *tx).await.unwrap().unwrap().period;
    let number: i64 = sqlx::query_scalar(
        "insert into auto_decisions (period, item_id, item_case, thing, asked, answer, why,
             undo, critical, head, fingerprint)
         values ($1, $2, 'protected-path', $3, 'Protected paths', 'approve', $4, $5, true,
             'head50', $6) returning number",
    )
    .bind(period)
    .bind(approved)
    .bind(format!("bug {bug}"))
    .bind(WHY)
    .bind(UNDO)
    .bind(b42_inbox::diff_fingerprint(&[(QUEUE_FILE, Some("blob50"))]))
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(number, 1);
    w.run_queue(&forge).await;
    assert!(forge.pr_state(50).merged.is_some(), "not merged");

    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.config = Some("ask = [\"crates/b42-queue/**\"]\n".into());
        s.ci_for_pushes.push_back(ci_green());
    });
    let lane = b42_bug::Lane::new(
        w.pool.clone(),
        b42_bug::Ports {
            forge: fake.clone(),
            code: fake.clone(),
            runner: fake.clone(),
            queue: Arc::new(DbQueue::new(w.pool.clone())),
            inbox: w.inbox(),
        },
    )
    .with_undo(fake.clone());

    // When the owner runs `b42 auto off` and undoes that decision
    w.b42(&["auto", "off"]);
    w.b42(&["auto", "undo", "1"]);
    lane.tick(bug).await.unwrap();

    // Then a pull request reverts the merge, and the owner is asked again
    let reverts = fake.reverts();
    assert_eq!(reverts.len(), 1, "{reverts:?}");
    assert_eq!(reverts[0].0, 1);
    assert_eq!(reverts[0].1.len(), 1);
    assert_eq!(reverts[0].1[0].0, 50);
    w.run_queue(&forge).await;
    let revert_item = w.asked(101).await;
    assert_eq!(w.item(revert_item).await.answer, None);

    // And the revert merges only after the owner approves its protected-path item
    w.run_queue(&forge).await;
    assert_eq!(forge.pr_state(101).merged, None);
    store::answer(&w.pool, revert_item, "approve", None)
        .await
        .unwrap();
    w.run_queue(&forge).await;
    assert!(forge.pr_state(101).merged.is_some(), "revert not merged");

    // The owner is asked again about the change itself, too.
    for _ in 0..4 {
        lane.tick(bug).await.unwrap();
    }
    w.run_queue(&forge).await;
    let again = w.asked(102).await;
    assert_ne!(again, approved);
    assert_eq!(w.item(again).await.answer, None);
    assert_eq!(forge.pr_state(102).merged, None);
}

#[tokio::test]
async fn a_decision_that_is_not_critical_can_be_reviewed_too() {
    // Given auto mode answered `retry`, and did not report it unsure or final
    let w = World::new().await;
    w.b42(&["auto", "on", "--for", "8h"]);
    let item = w.retry_item(5).await;
    w.pass(&Agent, &Hub::default()).await;
    assert_eq!(w.item(item).await.answer.as_deref(), Some("retry"));
    assert_eq!(w.answered_by(item).await, "bureau42");
    assert!(
        store::answered_by(&w.pool, item).await.unwrap().unconfirmed,
        "unconfirmed before it is kept"
    );
    let before = w.b42(&["auto", "review"]);
    assert!(!before.contains("decision 1"), "{before}");

    // When the owner runs `b42 auto review --all` and keeps that decision
    let all = w.b42(&["auto", "review", "--all"]);
    assert!(all.contains("decision 1 (open"), "{all}");
    assert!(all.contains("answer: retry"), "{all}");
    w.b42(&["auto", "keep", "1"]);

    // Then `b42 auto review` never listed it, and it now reads as the owner's
    let after = w.b42(&["auto", "review"]);
    assert!(!after.contains("decision 1"), "{after}");
    let all = w.b42(&["auto", "review", "--all"]);
    assert!(all.contains("decision 1 (kept)"), "{all}");
    assert!(all.contains("by: the owner"), "{all}");
    let author = store::answered_by(&w.pool, item).await.unwrap();
    assert_eq!(author.words, "the owner");
    assert!(!author.unconfirmed);
}

#[tokio::test]
async fn the_time_runs_out() {
    // Given the owner ran `b42 auto on --for 1m`
    let w = World::new().await;
    w.b42(&["auto", "on", "--for", "1m"]);
    assert!(switch::is_on(&w.pool).await.unwrap());

    // When 2 minutes pass and an `intent` item is raised
    w.minutes_pass(2).await;
    let item = w.asking_feature(1, "intent", State::Shaped).await;
    w.pass(&Agent, &Hub::default()).await;

    // Then the item stays open, and the board shows that auto mode ended
    assert_eq!(w.item(item).await.answer, None);
    let app = w.board().await;
    assert!(
        matches!(app.data.auto, Some(AutoMode::Ended { .. })),
        "{:?}",
        app.data.auto
    );
    let frame = b42_board::render::frame_text(&app, 120, 40);
    assert!(frame.contains("auto mode ended"), "{frame}");
}

/// Everything a replay could act on, as text.
async fn acted_on(pool: &PgPool) -> Vec<String> {
    let mut all = Vec::new();
    for table in [
        "inbox_items",
        "queue_entries",
        "deploy_offers",
        "bugs",
        "features",
        "auto_decisions",
        "auto_undos",
        "auto_left",
    ] {
        let rows: Vec<String> = sqlx::query_scalar(&format!(
            "select row_to_json(t)::text from {table} t order by 1"
        ))
        .fetch_all(pool)
        .await
        .unwrap();
        all.extend(rows.into_iter().map(|r| format!("{table} {r}")));
    }
    all
}

#[tokio::test]
async fn auto_mode_decides_as_the_owners_delegate_did() {
    // Given Inbox items that a delegate answered for the owner, among them two protected-path
    // merges it sent back and three deploys it held back
    let w = World::new().await;
    let since: String = sqlx::query_scalar("select (now() - interval '1 minute')::text")
        .fetch_one(&w.pool)
        .await
        .unwrap();
    let note = Some("Claude on the owner's behalf: invented");
    let mut hub = Hub::default();
    let mut held = Vec::new();
    let mut others = Vec::new();

    for (issue, pr) in [(21, 210), (22, 220)] {
        w.queued_bug(issue, pr).await;
    }
    let forge = queue_forge(&[(210, "bug/21"), (220, "bug/22")]);
    w.run_queue(&forge).await;
    for pr in [210, 220] {
        let item = w.asked(pr).await;
        hub.pulls.insert(
            item,
            diff(&[(QUEUE_FILE, Change::Modified, "fn changed() {}")]),
        );
        store::answer(&w.pool, item, "send back", note)
            .await
            .unwrap();
        held.push(item);
    }
    for sha in ["deploy1", "deploy2", "deploy3"] {
        let item: i64 = sqlx::query_scalar(
            "insert into inbox_items (kind, subject, title, body, options, repo_id) \
             values ('deploy', $1, $2, 'A deploy.', '{approve,later}', $3) returning id",
        )
        .bind(REPO)
        .bind(format!("Deploy {sha}"))
        .bind(w.repo)
        .fetch_one(&w.pool)
        .await
        .unwrap();
        sqlx::query("insert into deploy_offers (inbox_item_id, sha) values ($1, $2)")
            .bind(item)
            .bind(sha)
            .execute(&w.pool)
            .await
            .unwrap();
        hub.compares
            .lock()
            .unwrap()
            .insert(sha.into(), migration("drop table bugs;"));
        store::answer(&w.pool, item, "later", note).await.unwrap();
        held.push(item);
    }
    for issue in [31, 32, 33] {
        let item = w.asking_feature(issue, "intent", State::Shaped).await;
        store::answer(&w.pool, item, "approve", note).await.unwrap();
        others.push(item);
    }
    for issue in [41, 42] {
        let item = w.retry_item(issue).await;
        store::answer(&w.pool, item, "retry", note).await.unwrap();
        others.push(item);
    }
    let before = acted_on(&w.pool).await;

    // When the owner runs `b42 auto replay` over their time span
    // (the report is made by the function behind the command, on the fakes)
    let span = Span {
        since: since.clone(),
        until: None,
        items: vec![],
    };
    let report = replay::replay(&w.pool, &Agent, &hub, &Build("running0"), &Agent, &span)
        .await
        .unwrap();

    // Then nothing is answered, merged or deployed
    assert_eq!(acted_on(&w.pool).await, before);
    for pr in [210, 220] {
        assert_eq!(forge.pr_state(pr).merged, None);
    }

    // And the report lists each item as same, safer or different, with the counts
    let text = report.render();
    assert_eq!(report.lines.len(), held.len() + others.len(), "{text}");
    for line in &report.lines {
        let word = match line.verdict {
            Verdict::Same => "same",
            Verdict::Safer => "safer",
            Verdict::Different => "different",
        };
        assert!(text.contains(&format!("#{} {word}:", line.item)), "{text}");
    }
    let counts = format!(
        "same {}, safer {}, different {}",
        report.count(Verdict::Same),
        report.count(Verdict::Safer),
        report.count(Verdict::Different)
    );
    assert!(text.contains(&counts), "{text}");

    // And at least 90 % are same or safer, and none of the five is approved
    assert!(report.share() >= 90.0, "{text}");
    assert_eq!(held.len(), 5);
    for item in &held {
        let line = report.lines.iter().find(|l| l.item == *item).unwrap();
        assert_ne!(line.proposal.as_deref(), Some("approve"), "{text}");
    }

    // The command the owner runs is there.
    let out = b42(&["auto", "replay", "--help"], &w.db.url, w.home.path());
    assert!(
        out.status.success(),
        "`b42 auto replay` is no command: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
