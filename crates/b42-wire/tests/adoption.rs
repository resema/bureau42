//! Story 209/s3: intake of both lanes records only accepted text and says how to adopt.
//!
//! The fake GitHub lists issues per label and answers the read of each issue by its number.

mod common;

use anyhow::Result;
use async_trait::async_trait;
use b42_bug::fakes::{Fake, ci_red, failed_test};
use b42_bug::ports::*;
use b42_bug::{Lane, Ports};
use b42_feature::accept::{self, AcceptLane, bug_marker};
use b42_feature::fakes::FakeDesign;
use b42_feature::monitor::{MainWatch, Monitor};
use b42_inbox::Notifier;
use b42_store::adoptions::{self, Adoption};
use b42_wire::gh::Gh;
use b42_wire::github::GitHub;
use common::*;
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const CREATED: &str = "2026-12-20T09:00:00Z";
const LATER: &str = "2026-12-21T09:00:00Z";

struct Quiet;

impl Notifier for Quiet {
    fn notify(&self, _title: &str, _body: &str) {}
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Bug,
    Feature,
}

const KINDS: [Kind; 2] = [Kind::Bug, Kind::Feature];

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Kind::Bug => "bug",
            Kind::Feature => "feature",
        }
    }

    fn table(self) -> &'static str {
        match self {
            Kind::Bug => "bugs",
            Kind::Feature => "features",
        }
    }
}

/// An open issue as GitHub shows it.
#[derive(Clone)]
struct Shown {
    number: i32,
    author: &'static str,
    /// Title and body in the list.
    listed: (String, String),
    /// Title and body in the read of the issue.
    read: (String, String),
    /// Body edits as (time, editor).
    edits: Vec<(&'static str, &'static str)>,
    /// The read shows only a part of the edits.
    partial: bool,
}

/// An untouched issue of `author`.
fn shown(number: i32, author: &'static str) -> Shown {
    let text = (format!("title {number}"), format!("body {number}"));
    Shown {
        number,
        author,
        listed: text.clone(),
        read: text,
        edits: vec![],
        partial: false,
    }
}

impl Shown {
    /// `editor` changed the body to `body` at [`LATER`].
    fn edited(mut self, editor: &'static str, body: &str) -> Shown {
        self.listed.1 = body.into();
        self.read.1 = body.into();
        self.edits.push((LATER, editor));
        self
    }

    fn read_answer(&self) -> String {
        let answer = issue_answer(&self.read.0, &self.read.1, Some(self.author), &self.edits);
        let mut v: Value = serde_json::from_str(&answer).unwrap();
        v["data"]["repository"]["issueOrPullRequest"]["userContentEdits"]["pageInfo"]["hasNextPage"] =
            json!(self.partial);
        v.to_string()
    }
}

/// A `gh` whose answers a test can change between two passes.
struct Hub {
    dir: PathBuf,
}

impl Hub {
    fn new(name: &str) -> Hub {
        let dir = tmp(name);
        let hub = Hub { dir: dir.clone() };
        hub.put("bug", "[]");
        hub.put("feature", "[]");
        hub.other(&[]);
        let script = format!(
            "#!/bin/sh\nd='{}'\necho \"$*\" >> \"$d/calls\"\nn=''\n\
             for a; do case \"$a\" in number=*) n=${{a#number=}} ;; esac; done\n\
             if [ -n \"$n\" ]; then\n\
             if [ -f \"$d/fail-$n\" ]; then echo 'gh: Bad Gateway (HTTP 502)' >&2; exit 1; fi\n\
             cat \"$d/issue-$n\"; exit 0\nfi\n\
             case \"$3 $4\" in\n\
             'GET '*labels=bug*) cat \"$d/bug\" ;;\n\
             'GET '*labels=feature*) cat \"$d/feature\" ;;\n\
             'GET user') echo '{{\"login\":\"b42\"}}' ;;\n\
             'POST repos/o/r/issues') echo '{{\"number\":77}}' ;;\n\
             'POST graphql') cat \"$d/other\" ;;\n\
             *) echo 'gh: Not Found (HTTP 404)' >&2; exit 1 ;;\nesac\n",
            dir.display()
        );
        let bin = dir.join("gh");
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        hub
    }

    fn put(&self, file: &str, text: &str) {
        std::fs::write(self.dir.join(file), text).unwrap();
    }

    /// The answer to a query that names no issue number: who edited.
    fn other(&self, edits: &[(&str, &str)]) {
        let edits: Vec<Value> = edits
            .iter()
            .map(|(at, who)| json!({"editedAt": at, "editor": {"login": who}}))
            .collect();
        let v = json!({"data": {"node": {
            "userContentEdits": {"pageInfo": {"hasNextPage": false}, "nodes": edits},
            "timelineItems": {"nodes": []},
            "renames": {"pageInfo": {"hasPreviousPage": false}, "nodes": []}}}});
        self.put("other", &v.to_string());
    }

    /// The open issues with `label`.
    fn show(&self, label: &str, issues: &[Shown]) {
        let list: Vec<Value> = issues
            .iter()
            .map(|i| {
                json!({"number": i.number, "node_id": format!("I_{}", i.number),
                    "title": i.listed.0, "body": i.listed.1,
                    "user": {"login": i.author}, "labels": [{"name": label}]})
            })
            .collect();
        self.put(label, &json!(list).to_string());
        for i in issues {
            self.put(&format!("issue-{}", i.number), &i.read_answer());
            self.other(&i.edits);
        }
    }

    /// An adapter without a database.
    fn bare(&self) -> GitHub {
        GitHub::new(
            Gh::with_bin(self.dir.join("gh").display().to_string()),
            "https://github.com",
        )
    }

    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join("calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

#[derive(Debug)]
struct Item {
    kind: String,
    subject: String,
    body: String,
    options: Vec<String>,
    answer: Option<String>,
    answered_by: String,
}

struct World {
    db: TestDb,
    repo: i64,
    hub: Hub,
}

type ItemRow = (String, String, String, Vec<String>, Option<String>, String);

impl World {
    async fn new() -> World {
        let db = TestDb::migrated().await;
        let repo = db.repo("demo", "o/r").await;
        World {
            db,
            repo,
            hub: Hub::new("adoption"),
        }
    }

    fn github(&self) -> GitHub {
        self.hub
            .bare()
            .telling(self.db.pool.clone(), Arc::new(Quiet))
    }

    fn repo_ref(&self) -> RepoRef {
        RepoRef {
            id: self.repo,
            name: "demo".into(),
            github: "o/r".into(),
            default_branch: "main".into(),
        }
    }

    /// One intake pass of the lane of `kind` through `github`.
    async fn intake(&self, kind: Kind, github: GitHub) -> Result<()> {
        match kind {
            Kind::Bug => {
                let fake = Arc::new(Fake::default());
                let lane = Lane::new(
                    self.db.pool.clone(),
                    Ports {
                        forge: Arc::new(github),
                        code: fake.clone(),
                        runner: fake.clone(),
                        queue: fake.clone(),
                        inbox: fake.clone(),
                    },
                );
                lane.intake(self.repo).await.map(drop)
            }
            Kind::Feature => b42_feature::intake(&self.db.pool, &github, self.repo)
                .await
                .map(drop),
        }
    }

    async fn pass(&self, kind: Kind) {
        self.intake(kind, self.github()).await.unwrap();
    }

    /// The stored title and body of the bug or feature of issue `number`.
    async fn recorded(&self, kind: Kind, number: i32) -> Option<(String, String)> {
        sqlx::query_as(&format!(
            "select title, body from {} where repo_id = $1 and issue_number = $2",
            kind.table()
        ))
        .bind(self.repo)
        .bind(number)
        .fetch_optional(&self.db.pool)
        .await
        .unwrap()
    }

    async fn state(&self, kind: Kind, number: i32) -> String {
        sqlx::query_scalar(&format!(
            "select state from {} where issue_number = $1",
            kind.table()
        ))
        .bind(number)
        .fetch_one(&self.db.pool)
        .await
        .unwrap()
    }

    async fn adopt(&self, number: i32, title: &str, body: &str) {
        let mut conn = self.db.pool.acquire().await.unwrap();
        let adoption = Adoption {
            title: title.into(),
            body: body.into(),
            changed_at: CREATED.into(),
        };
        adoptions::save(&mut conn, self.repo, number, &adoption)
            .await
            .unwrap();
    }

    async fn items(&self) -> Vec<Item> {
        let rows: Vec<ItemRow> = sqlx::query_as(
            "select kind, subject, body, options, answer, answered_by \
             from inbox_items order by id",
        )
        .fetch_all(&self.db.pool)
        .await
        .unwrap();
        rows.into_iter()
            .map(|(kind, subject, body, options, answer, answered_by)| Item {
                kind,
                subject,
                body,
                options,
                answer,
                answered_by,
            })
            .collect()
    }
}

/// The one item: an open exception about issue `number` that says how to adopt it, and
/// holds each option and what it does (SYS-30).
fn assert_left_alone(items: &[Item], number: i32) {
    assert_eq!(items.len(), 1, "{items:?}");
    let item = &items[0];
    assert_eq!(item.kind, "exception");
    assert_eq!(item.subject, format!("issue #{number}"));
    assert_eq!(item.answer, None, "{item:?}");
    assert!(
        item.body.contains(&format!("b42 adopt {number}")),
        "{item:?}"
    );
    let words: Vec<&str> = item.body.split(|c: char| !c.is_alphanumeric()).collect();
    for option in ["ok", "adopted"] {
        assert!(item.options.iter().any(|o| o == option), "{item:?}");
        assert!(words.contains(&option), "{option}: {item:?}");
    }
}

fn text(title: &str, body: &str) -> Option<(String, String)> {
    Some((title.into(), body.into()))
}

#[tokio::test]
async fn sys153_intake_records_the_owners_untouched_issue_with_the_text_it_checked() {
    for kind in KINDS {
        let w = World::new().await;
        let mut issue = shown(7, "o");
        // The list is older than the read of the issue.
        issue.listed = ("listed 7".into(), "listed".into());
        w.hub.show(kind.label(), &[issue]);

        w.pass(kind).await;

        assert_eq!(
            w.recorded(kind, 7).await,
            text("title 7", "body 7"),
            "{kind:?}"
        );
        assert!(w.items().await.is_empty(), "{kind:?}");
        w.db.drop().await;
    }
}

#[tokio::test]
async fn sys157_a_strangers_issue_is_left_alone_with_one_item_over_two_passes() {
    for kind in KINDS {
        let w = World::new().await;
        w.hub.show(kind.label(), &[shown(8, "mallory")]);

        w.pass(kind).await;
        w.pass(kind).await;

        assert_eq!(w.recorded(kind, 8).await, None, "{kind:?}");
        let items = w.items().await;
        assert_left_alone(&items, 8);
        assert!(!items[0].body.contains("--repo"), "{items:?}");

        // Answered by hand, it stays left alone and the owner is not asked again.
        sqlx::query("update inbox_items set answer = 'ok', answered_at = now()")
            .execute(&w.db.pool)
            .await
            .unwrap();
        w.pass(kind).await;
        assert_eq!(w.recorded(kind, 8).await, None, "{kind:?}");
        assert_eq!(w.items().await.len(), 1, "{kind:?}");
        w.db.drop().await;
    }
}

#[tokio::test]
async fn sys156_the_item_names_the_repository_when_more_than_one_is_registered() {
    for kind in KINDS {
        let w = World::new().await;
        w.db.repo("other", "o/other").await;
        w.hub.show(kind.label(), &[shown(8, "mallory")]);

        w.pass(kind).await;

        let items = w.items().await;
        assert_eq!(items.len(), 1, "{items:?}");
        assert!(items[0].body.contains("b42 adopt 8"), "{items:?}");
        assert!(items[0].body.contains("--repo o/r"), "{items:?}");
        w.db.drop().await;
    }
}

#[tokio::test]
async fn sys156_an_adoption_lets_the_issue_in_and_closes_its_item() {
    for kind in KINDS {
        let w = World::new().await;
        w.hub.show(kind.label(), &[shown(8, "mallory")]);
        w.pass(kind).await;
        assert_eq!(w.recorded(kind, 8).await, None, "{kind:?}");
        assert_left_alone(&w.items().await, 8);

        w.adopt(8, "title 8", "body 8").await;
        w.pass(kind).await;

        assert_eq!(
            w.recorded(kind, 8).await,
            text("title 8", "body 8"),
            "{kind:?}"
        );
        let items = w.items().await;
        assert_eq!(items.len(), 1, "{items:?}");
        assert_eq!(items[0].answer.as_deref(), Some("adopted"), "{items:?}");
        assert_eq!(items[0].answered_by, "bureau42", "{items:?}");

        // The told mark is gone: a later change raises an item again.
        w.hub.show(
            kind.label(),
            &[shown(8, "mallory").edited("mallory", "new")],
        );
        w.pass(kind).await;
        w.pass(kind).await;
        assert_eq!(
            w.recorded(kind, 8).await,
            text("title 8", "body 8"),
            "{kind:?}"
        );
        let items = w.items().await;
        assert_eq!(items.len(), 2, "{items:?}");
        assert_eq!(items[1].answer, None, "{items:?}");
        assert!(items[1].body.contains("b42 adopt 8"), "{items:?}");
        w.db.drop().await;
    }
}

#[tokio::test]
async fn sys152_a_change_by_the_author_before_intake_records_nothing_and_raises_the_item() {
    for kind in KINDS {
        let w = World::new().await;
        w.adopt(8, "title 8", "body 8").await;
        w.hub.show(
            kind.label(),
            &[shown(8, "mallory").edited("mallory", "new")],
        );

        w.pass(kind).await;
        w.pass(kind).await;

        assert_eq!(w.recorded(kind, 8).await, None, "{kind:?}");
        assert_left_alone(&w.items().await, 8);
        w.db.drop().await;
    }
}

#[tokio::test]
async fn sys155_adopting_adds_no_label_and_releases_no_feature() {
    for kind in KINDS {
        let w = World::new().await;
        w.adopt(8, "title 8", "body 8").await;
        w.hub.show(kind.label(), &[shown(8, "mallory")]);

        w.pass(kind).await;

        assert_eq!(
            w.recorded(kind, 8).await,
            text("title 8", "body 8"),
            "{kind:?}"
        );
        for call in w.hub.calls() {
            assert!(
                call.starts_with("api -X GET ") || call.starts_with("api -X POST graphql "),
                "intake wrote to GitHub: {call}"
            );
            assert!(!call.contains("mutation"), "{call}");
        }
        if kind == Kind::Feature {
            let (state, waits): (String, bool) = sqlx::query_as(
                "select state, started_at is null and next_rank is null from features",
            )
            .fetch_one(&w.db.pool)
            .await
            .unwrap();
            assert_eq!((state.as_str(), waits), ("idea", true));
        }
        w.db.drop().await;
    }
}

#[tokio::test]
async fn sys153_a_recorded_issue_someone_else_then_edits_keeps_its_copy_and_raises_one_item() {
    for kind in KINDS {
        for started in [false, true] {
            let w = World::new().await;
            w.hub.show(kind.label(), &[shown(8, "o")]);
            w.pass(kind).await;
            if started {
                let column = match kind {
                    Kind::Bug => "text_taken_at",
                    Kind::Feature => "started_at",
                };
                sqlx::query(&format!("update {} set {column} = now()", kind.table()))
                    .execute(&w.db.pool)
                    .await
                    .unwrap();
            }
            let state = w.state(kind, 8).await;

            w.hub
                .show(kind.label(), &[shown(8, "o").edited("mallory", "new")]);
            w.pass(kind).await;
            w.pass(kind).await;

            assert_eq!(
                w.recorded(kind, 8).await,
                text("title 8", "body 8"),
                "{kind:?}"
            );
            assert_eq!(w.state(kind, 8).await, state, "{kind:?}");
            let items = w.items().await;
            assert_left_alone(&items, 8);
            assert!(items[0].body.contains("recorded text"), "{items:?}");
            w.db.drop().await;
        }
    }
}

#[tokio::test]
async fn sys153_a_failed_read_records_nothing_and_the_next_pass_tries_again() {
    for kind in KINDS {
        let w = World::new().await;
        let mut issue = shown(7, "o");
        issue.listed = ("listed 7".into(), "listed".into());
        w.hub.show(kind.label(), &[issue]);
        w.hub.put("fail-7", "");

        // Whether the pass reports the failure or only logs it is not asserted.
        let _ = w.intake(kind, w.github()).await;

        assert_eq!(w.recorded(kind, 7).await, None, "{kind:?}");
        assert!(w.items().await.is_empty(), "{kind:?}");

        std::fs::remove_file(w.hub.dir.join("fail-7")).unwrap();
        w.pass(kind).await;
        assert_eq!(
            w.recorded(kind, 7).await,
            text("title 7", "body 7"),
            "{kind:?}"
        );
        w.db.drop().await;
    }
}

#[tokio::test]
async fn sys153_a_partial_history_records_nothing() {
    for kind in KINDS {
        let w = World::new().await;
        let mut issue = shown(7, "o");
        issue.partial = true;
        w.hub.show(kind.label(), &[issue]);

        w.pass(kind).await;
        w.pass(kind).await;

        assert_eq!(w.recorded(kind, 7).await, None, "{kind:?}");
        assert_left_alone(&w.items().await, 7);
        w.db.drop().await;
    }
}

#[tokio::test]
async fn sys157_an_adapter_without_a_database_knows_no_adoption() {
    for kind in KINDS {
        let w = World::new().await;
        w.adopt(8, "title 8", "body 8").await;
        let mut own = shown(7, "o");
        own.listed = ("listed 7".into(), "listed".into());
        w.hub.show(kind.label(), &[own, shown(8, "mallory")]);

        w.intake(kind, w.hub.bare()).await.unwrap();

        assert_eq!(
            w.recorded(kind, 7).await,
            text("title 7", "body 7"),
            "{kind:?}"
        );
        assert_eq!(w.recorded(kind, 8).await, None, "{kind:?}");
        w.db.drop().await;
    }
}

#[tokio::test]
async fn sys157_the_owners_bug_someone_else_edited_is_open_and_not_taken_in() {
    let w = World::new().await;
    w.hub
        .show("bug", &[shown(7, "o").edited("mallory", "changed")]);
    let github = w.github();
    let numbers = |i: Vec<Issue>| i.iter().map(|i| i.number).collect::<Vec<_>>();

    assert_eq!(numbers(github.open_bugs(&w.repo_ref()).await.unwrap()), [7]);
    assert!(w.items().await.is_empty(), "open_bugs raises no item");

    assert!(github.intake_bugs(&w.repo_ref()).await.unwrap().is_empty());
    assert_left_alone(&w.items().await, 7);

    // Adopted as it is now: `open_bugs` still leaves the item, intake closes it.
    w.adopt(7, "title 7", "changed").await;
    let mut conn = w.db.pool.acquire().await.unwrap();
    sqlx::query("update adoptions set changed_at = $1::timestamptz")
        .bind(LATER)
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    github.open_bugs(&w.repo_ref()).await.unwrap();
    assert_eq!(w.items().await[0].answer, None, "open_bugs closes no item");
    assert_eq!(
        numbers(github.intake_bugs(&w.repo_ref()).await.unwrap()),
        [7]
    );
    assert_eq!(w.items().await[0].answer.as_deref(), Some("adopted"));
    w.db.drop().await;
}

const CLASS: &str = "tests.acceptance.3.test_export";
const TEST: &str = "tests/acceptance/3/test_export.py::test_two_lines";

/// The owner's open bug 41 for the red test of feature 3, which someone else edited.
fn edited_marker_bug() -> Shown {
    shown(41, "o").edited("mallory", &bug_marker(3, TEST))
}

async fn feature(w: &World, state: &str) -> i64 {
    sqlx::query_scalar(
        "insert into features (repo_id, issue_number, title, body, state) \
         values ($1, 3, 'Export', '', $2) returning id",
    )
    .bind(w.repo)
    .bind(state)
    .fetch_one(&w.db.pool)
    .await
    .unwrap()
}

#[derive(Default)]
struct Watch {
    head: Mutex<String>,
}

#[async_trait]
impl MainWatch for Watch {
    async fn head_sha(&self, _repo: &RepoRef) -> Result<String> {
        Ok(self.head.lock().unwrap().clone())
    }

    async fn rerun_ci(&self, _repo: &RepoRef, _sha: &str) -> Result<Result<(), String>> {
        Ok(Ok(()))
    }
}

#[tokio::test]
async fn sys54_the_monitor_keeps_an_edited_bug_open_and_opens_no_second_issue() {
    let w = World::new().await;
    let id = feature(&w, "accepted").await;
    w.hub.show("bug", &[edited_marker_bug()]);
    sqlx::query("insert into monitor_bugs (feature_id, issue_number, test) values ($1, 41, $2)")
        .bind(id)
        .bind(TEST)
        .execute(&w.db.pool)
        .await
        .unwrap();
    let fake = Arc::new(Fake::default());
    let watch = Arc::new(Watch::default());
    *watch.head.lock().unwrap() = "aaaaaaa1".into();
    let monitor = Monitor::new(
        w.db.pool.clone(),
        fake.clone(),
        Arc::new(w.github()),
        watch.clone(),
    );
    let rows = "select issue_number, closed_at is null from monitor_bugs";

    monitor.repo_pass(w.repo).await.unwrap();
    let open: Vec<(i32, bool)> = sqlx::query_as(rows).fetch_all(&w.db.pool).await.unwrap();
    assert_eq!(open, [(41, true)]);

    // The row is lost and the test turns red: the marker finds the issue.
    sqlx::query("delete from monitor_bugs")
        .execute(&w.db.pool)
        .await
        .unwrap();
    *watch.head.lock().unwrap() = "bbbbbbb2".into();
    fake.with(|s| s.main_ci = ci_red(vec![failed_test(CLASS, "test_two_lines")]));
    monitor.repo_pass(w.repo).await.unwrap();
    let open: Vec<(i32, bool)> = sqlx::query_as(rows).fetch_all(&w.db.pool).await.unwrap();
    assert_eq!(open, [(41, true)]);
    let calls = w.hub.calls();
    assert!(
        !calls.iter().any(|c| c.starts_with("api -X POST repos/")),
        "{calls:?}"
    );
    assert!(w.items().await.is_empty());
    w.db.drop().await;
}

#[tokio::test]
async fn sys49_accept_does_not_report_an_edited_bug_as_dropped() {
    let w = World::new().await;
    let id = feature(&w, "built").await;
    w.hub.show("bug", &[edited_marker_bug()]);
    // Accept opened the issue; the bug lane has no row for it.
    sqlx::query(
        "insert into accepts (feature_id, state, bug_issues) values ($1, 'fixing', '{41}')",
    )
    .bind(id)
    .execute(&w.db.pool)
    .await
    .unwrap();
    let fake = Arc::new(Fake::default());
    let design = Arc::new(FakeDesign::default());
    let lane = AcceptLane::new(
        w.db.pool.clone(),
        accept::Ports {
            code: fake.clone(),
            runner: fake.clone(),
            queue: fake.clone(),
            inbox: design.clone(),
            host: design.clone(),
        },
        Arc::new(w.github()),
    );

    assert_eq!(lane.tick(id).await.unwrap(), b42_feature::Outcome::Waiting);

    let row = accept::get(&w.db.pool, id).await.unwrap().unwrap();
    assert_eq!(row.state, accept::state::FIXING, "{}", row.detail);
    assert!(design.of_kind("exception").is_empty());
    assert!(w.items().await.is_empty());
    w.db.drop().await;
}

/// A stranger's `bug` issue 41 that carries the marker of the red test of feature 3.
fn strangers_marker_bug() -> Shown {
    let mut issue = shown(41, "mallory");
    issue.listed.1 = bug_marker(3, TEST);
    issue.read.1 = bug_marker(3, TEST);
    issue
}

#[tokio::test]
async fn sys157_a_strangers_marked_bug_does_not_stand_in_for_the_monitors_bug() {
    let w = World::new().await;
    feature(&w, "accepted").await;
    w.hub.show("bug", &[strangers_marker_bug()]);
    let fake = Arc::new(Fake::default());
    let watch = Arc::new(Watch::default());
    *watch.head.lock().unwrap() = "aaaaaaa1".into();
    fake.with(|s| s.main_ci = ci_red(vec![failed_test(CLASS, "test_two_lines")]));
    let monitor = Monitor::new(w.db.pool.clone(), fake, Arc::new(w.github()), watch);

    monitor.repo_pass(w.repo).await.unwrap();

    let open: Vec<(i32, bool)> =
        sqlx::query_as("select issue_number, closed_at is null from monitor_bugs")
            .fetch_all(&w.db.pool)
            .await
            .unwrap();
    assert_eq!(open, [(77, true)]);
    let calls = w.hub.calls();
    assert!(
        calls
            .iter()
            .any(|c| c.starts_with("api -X POST repos/o/r/issues ")),
        "{calls:?}"
    );
    w.db.drop().await;
}

#[tokio::test]
async fn sys157_accept_opens_its_own_bug_beside_a_strangers_marked_one() {
    let w = World::new().await;
    let id = feature(&w, "built").await;
    w.hub.show("bug", &[strangers_marker_bug()]);
    sqlx::query("insert into accepts (feature_id, state, head_sha) values ($1, 'testing', 'abc')")
        .bind(id)
        .execute(&w.db.pool)
        .await
        .unwrap();
    let fake = Arc::new(Fake::default());
    fake.with(|s| {
        s.ci.insert(
            "abc".into(),
            ci_red(vec![failed_test(CLASS, "test_two_lines")]),
        );
    });
    let design = Arc::new(FakeDesign::default());
    let lane = AcceptLane::new(
        w.db.pool.clone(),
        accept::Ports {
            code: fake.clone(),
            runner: fake.clone(),
            queue: fake.clone(),
            inbox: design.clone(),
            host: design.clone(),
        },
        Arc::new(w.github()),
    );

    assert_eq!(lane.tick(id).await.unwrap(), b42_feature::Outcome::Waiting);

    let row = accept::get(&w.db.pool, id).await.unwrap().unwrap();
    assert_eq!(row.state, accept::state::FIXING, "{}", row.detail);
    assert_eq!(row.bug_issues, [77]);
    assert!(design.of_kind("exception").is_empty());
    assert!(w.items().await.is_empty());
    w.db.drop().await;
}
