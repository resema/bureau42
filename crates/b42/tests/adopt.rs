//! Story 209/s4: `b42 adopt <issue>` through the built binary, on a private schema, with a
//! fake `gh` on the `PATH` that answers the read of each issue by its number.
//!
//! The daemon's intake is in `b42-wire`, which `b42` does not depend on. `World::intake` does
//! what it does with one issue: the same read, the same rule, the same insert.

use b42_bug::adoption::{Change, IssueText, accepted};
use b42_store::adoptions::{self, Adoption};
use b42_testdb::TestSchema;
use serde_json::{Value, json};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

const CREATED: &str = "2026-12-20T09:00:00Z";
const EDITED: &str = "2026-12-22T09:00:00Z";

/// An issue as GitHub shows it.
#[derive(Clone)]
struct Shown {
    number: i32,
    title: String,
    body: String,
    author: &'static str,
    pull_request: bool,
    state: &'static str,
    labels: Vec<&'static str>,
    /// Body edits as (time, editor).
    edits: Vec<(&'static str, &'static str)>,
    /// Title renames as (time, actor).
    renames: Vec<(&'static str, &'static str)>,
    more_edits: bool,
    more_renames: bool,
}

/// A stranger's open, untouched issue with `label`.
fn shown(number: i32, label: &'static str) -> Shown {
    Shown {
        number,
        title: format!("Crash {number}"),
        body: format!("It crashes, case {number}."),
        author: "mallory",
        pull_request: false,
        state: "OPEN",
        labels: vec![label],
        edits: vec![],
        renames: vec![],
        more_edits: false,
        more_renames: false,
    }
}

impl Shown {
    /// The author changed the body to `body` at `at`.
    fn edited(mut self, at: &'static str, body: &str) -> Shown {
        self.body = body.into();
        self.edits.push((at, self.author));
        self
    }

    fn answer(&self) -> String {
        let edits: Vec<Value> = self
            .edits
            .iter()
            .map(|(at, who)| json!({"editedAt": at, "editor": {"login": who}}))
            .collect();
        let renames: Vec<Value> = self
            .renames
            .iter()
            .map(|(at, who)| json!({"createdAt": at, "actor": {"login": who}}))
            .collect();
        let labels: Vec<Value> = self.labels.iter().map(|l| json!({"name": l})).collect();
        let mut issue = json!({
            "__typename": if self.pull_request { "PullRequest" } else { "Issue" },
            "title": self.title,
            "body": self.body,
            "createdAt": CREATED,
            "author": {"login": self.author},
            "labels": {"pageInfo": {"hasNextPage": false}, "nodes": labels},
            "userContentEdits": {"pageInfo": {"hasNextPage": self.more_edits}, "nodes": edits},
            "timelineItems": {"pageInfo": {"hasNextPage": self.more_renames}, "nodes": renames},
        });
        let state = if self.pull_request {
            "pullRequestState"
        } else {
            "state"
        };
        issue[state] = json!(self.state);
        json!({"data": {"repository": {"issueOrPullRequest": issue}}}).to_string()
    }
}

/// What a command that is refused must leave alone.
#[derive(Debug, PartialEq)]
struct Snapshot {
    adoptions: Vec<String>,
    bugs: Vec<String>,
    features: Vec<String>,
    items: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
struct Item {
    subject: String,
    answer: Option<String>,
    answered_by: String,
    options: Vec<String>,
}

struct World {
    pool: PgPool,
    repo: i64,
    schema: TestSchema,
    dir: tempfile::TempDir,
}

impl World {
    /// A migrated schema with the one repository `o/r`, and the fake `gh`.
    async fn new() -> World {
        let world = World::without_repo().await;
        let repo = world.add_repo("demo", "o/r").await;
        World { repo, ..world }
    }

    async fn without_repo() -> World {
        let schema = TestSchema::create("adopt").await;
        let pool = PgPoolOptions::new()
            .max_connections(4)
            .connect(&schema.url)
            .await
            .unwrap();
        b42_store::migrate(&pool).await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        let gh = dir.path().join("gh");
        std::fs::write(
            &gh,
            format!(
                "#!/bin/sh\nd='{}'\necho \"$*\" | tr '\\n' ' ' >> \"$d/calls\"\n\
                 echo >> \"$d/calls\"\nn=''\n\
                 for a; do case \"$a\" in number=*) n=${{a#number=}} ;; esac; done\n\
                 if [ -n \"$n\" ]; then\n\
                 if [ -f \"$d/fail-$n\" ]; then echo 'gh: Bad Gateway (HTTP 502)' >&2; exit 1; fi\n\
                 if [ -f \"$d/issue-$n\" ]; then cat \"$d/issue-$n\"; exit 0; fi\nfi\n\
                 echo 'gh: Not Found (HTTP 404)' >&2; exit 1\n",
                dir.path().display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
        World {
            pool,
            repo: 0,
            schema,
            dir,
        }
    }

    async fn add_repo(&self, name: &str, github: &str) -> i64 {
        sqlx::query_scalar("insert into repos (name, github) values ($1, $2) returning id")
            .bind(name)
            .bind(github)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    fn show(&self, issue: &Shown) {
        let file = self.dir.path().join(format!("issue-{}", issue.number));
        std::fs::write(file, issue.answer()).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let path = format!(
            "{}:{}",
            self.dir.path().display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut c = Command::new(env!("CARGO_BIN_EXE_b42"));
        c.args(args)
            .env("PATH", path)
            .env("HOME", self.dir.path())
            .env("B42_DATABASE_URL", &self.schema.url)
            // Never the owner's Keychain item: it opens the live database.
            .env("B42_DB_KEYCHAIN_ITEM", "bureau42-test-absent")
            .env("B42_CONFIG", "/nonexistent/b42-adopt.toml");
        c
    }

    fn b42(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    /// `b42 adopt` that must succeed and only read GitHub; what it prints on stdout.
    fn adopt(&self, args: &[&str]) -> String {
        let o = self.b42(&[&["adopt"], args].concat());
        assert!(o.status.success(), "{args:?}: {o:?}");
        self.assert_github_only_read();
        String::from_utf8(o.stdout).unwrap()
    }

    /// `b42 adopt` that must fail and write nothing; what it says.
    async fn refused(&self, args: &[&str]) -> String {
        let before = self.snapshot().await;
        let o = self.b42(&[&["adopt"], args].concat());
        assert!(!o.status.success(), "{args:?}: {o:?}");
        assert_eq!(self.snapshot().await, before, "{args:?} wrote something");
        self.assert_github_only_read();
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        )
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("calls")).unwrap_or_default()
    }

    /// Adopting adds no label: it writes nothing to GitHub.
    fn assert_github_only_read(&self) {
        for call in self.calls().lines() {
            assert!(
                call.starts_with("api -X GET ") || call.starts_with("api -X POST graphql "),
                "wrote to GitHub: {call}"
            );
            assert!(!call.contains("mutation"), "{call}");
        }
    }

    async fn rows(&self, sql: &str) -> Vec<String> {
        sqlx::query_scalar(sql).fetch_all(&self.pool).await.unwrap()
    }

    async fn snapshot(&self) -> Snapshot {
        Snapshot {
            adoptions: self
                .rows("select t::text from adoptions t order by 1")
                .await,
            bugs: self.rows("select t::text from bugs t order by id").await,
            features: self
                .rows("select t::text from features t order by id")
                .await,
            items: self
                .rows("select t::text from inbox_items t order by id")
                .await,
        }
    }

    async fn adoption(&self, repo: i64, number: i32) -> Option<Adoption> {
        let mut conn = self.pool.acquire().await.unwrap();
        adoptions::read(&mut conn, repo, number).await.unwrap()
    }

    /// Raise the "left alone" item as intake does; `None` when the owner counts as told.
    async fn raise(&self, number: i32) -> Option<i64> {
        let mut conn = self.pool.acquire().await.unwrap();
        adoptions::raise_left_alone(
            &mut conn,
            self.repo,
            number,
            &format!("Issue #{number} is left alone: not the owner's"),
            &format!("Run `b42 adopt {number}`."),
        )
        .await
        .unwrap()
    }

    async fn items(&self) -> Vec<Item> {
        let rows: Vec<(String, Option<String>, String, Vec<String>)> = sqlx::query_as(
            "select subject, answer, answered_by, options from inbox_items order by id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap();
        rows.into_iter()
            .map(|(subject, answer, answered_by, options)| Item {
                subject,
                answer,
                answered_by,
                options,
            })
            .collect()
    }

    /// One intake of issue `number` of `o/r`: recorded only if the rule accepts it.
    async fn intake(&self, number: i32) -> bool {
        let gh = b42_gh::Gh::with_bin(self.dir.path().join("gh").display().to_string());
        let read = b42_gh::issue::read(&gh, "o/r", number).await.unwrap();
        let text = IssueText {
            title: read.title,
            body: read.body,
            author: read.author,
            created_at: read.created_at,
            changes: read
                .changes
                .into_iter()
                .map(|c| Change {
                    at: c.at,
                    editor: c.editor,
                })
                .collect(),
            complete: read.complete,
        };
        let adoption = self.adoption(self.repo, number).await;
        if !accepted(&text, "o", adoption.as_ref()) {
            return false;
        }
        for label in read.labels {
            let (pool, repo) = (&self.pool, self.repo);
            match label.as_str() {
                "bug" => {
                    b42_bug::store::insert_new(pool, repo, number, &text.title, &text.body)
                        .await
                        .unwrap();
                }
                "feature" => {
                    b42_feature::store::insert_new(pool, repo, number, &text.title, &text.body)
                        .await
                        .unwrap();
                }
                _ => {}
            }
        }
        true
    }

    /// Record a bug with the old text in `state`; `taken` sets the mark.
    async fn bug(&self, repo: i64, number: i32, state: &str, taken: bool) {
        sqlx::query(
            "insert into bugs (repo_id, issue_number, title, body, state, text_taken_at) \
             values ($1, $2, 'old title', 'old body', $3, case when $4 then now() end)",
        )
        .bind(repo)
        .bind(number)
        .bind(state)
        .bind(taken)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// Record a feature with the old text in `state`; `started` sets `started_at`.
    async fn feature(&self, repo: i64, number: i32, state: &str, started: bool) {
        sqlx::query(
            "insert into features (repo_id, issue_number, title, body, state, started_at) \
             values ($1, $2, 'old title', 'old body', $3, case when $4 then now() end)",
        )
        .bind(repo)
        .bind(number)
        .bind(state)
        .bind(started)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// Title and body of the bug or feature (`table`) of issue `number` of `repo`.
    async fn text(&self, table: &str, repo: i64, number: i32) -> (String, String) {
        sqlx::query_as(&format!(
            "select title, body from {table} where repo_id = $1 and issue_number = $2"
        ))
        .bind(repo)
        .bind(number)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn count(&self, table: &str) -> i64 {
        sqlx::query_scalar(&format!("select count(*) from {table}"))
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn drop(self) {
        self.pool.close().await;
        drop(self.schema);
    }
}

fn old() -> (String, String) {
    ("old title".into(), "old body".into())
}

fn text_of(issue: &Shown) -> (String, String) {
    (issue.title.clone(), issue.body.clone())
}

fn adoption_of(issue: &Shown, changed_at: &str) -> Option<Adoption> {
    Some(Adoption {
        title: issue.title.clone(),
        body: issue.body.clone(),
        changed_at: changed_at.into(),
    })
}

/// Whether a line of the output says that recorded work keeps its older text.
fn says_it_keeps_the_text(out: &str) -> bool {
    out.lines().any(|line| {
        let line = line.to_lowercase();
        line.contains("keep") && line.contains("text")
    })
}

#[tokio::test]
async fn f209_the_owner_adopts_someone_elses_bug() {
    // Given an open `bug` issue by another account, which bureau42 left alone
    let w = World::new().await;
    let issue = shown(7, "bug");
    w.show(&issue);
    assert!(!w.intake(7).await);
    w.raise(7).await.expect("the item of intake");

    // When the owner runs `b42 adopt 7`
    let out = w.adopt(&["7"]);

    // Then the command prints the title and body
    assert!(out.contains("Crash 7"), "{out}");
    assert!(out.contains("It crashes, case 7."), "{out}");
    assert!(!says_it_keeps_the_text(&out), "{out}");
    assert_eq!(w.adoption(w.repo, 7).await, adoption_of(&issue, CREATED));
    // And the item is closed with the owner's answer
    let items = w.items().await;
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0].subject, "issue #7");
    assert_eq!(items[0].answer.as_deref(), Some("adopted"), "{items:?}");
    assert_eq!(items[0].answered_by, "owner", "{items:?}");
    assert!(items[0].options.contains(&"adopted".into()), "{items:?}");
    let answered: bool = sqlx::query_scalar("select answered_at is not null from inbox_items")
        .fetch_one(&w.pool)
        .await
        .unwrap();
    assert!(answered);
    // The command records nothing itself; the daemon's next pass does
    assert_eq!(w.count("bugs").await, 0);
    assert_eq!(w.count("features").await, 0);
    assert!(w.intake(7).await);
    assert_eq!(w.text("bugs", w.repo, 7).await, text_of(&issue));
    let list = w.b42(&["bug", "list"]);
    assert!(list.status.success(), "{list:?}");
    assert!(
        String::from_utf8_lossy(&list.stdout).contains("demo#7"),
        "{list:?}"
    );
    w.drop().await;
}

#[tokio::test]
async fn f209_a_later_change_ends_the_adoption() {
    // Given an adopted issue that bureau42 has not recorded yet
    let w = World::new().await;
    let issue = shown(7, "bug");
    w.show(&issue);
    w.raise(7).await.expect("the item of intake");
    w.adopt(&["7"]);

    // When its author changes the body before the daemon's next pass
    w.show(&issue.clone().edited(EDITED, "Run this instead."));

    // Then bureau42 records no work for it
    assert!(!w.intake(7).await);
    assert_eq!(w.count("bugs").await, 0);
    // And the owner can be told again: the command forgot that they were
    w.raise(7).await.expect("a new item");
    assert_eq!(w.raise(7).await, None, "one item");
    let open: Vec<Item> = w.items().await;
    let open: Vec<&Item> = open.iter().filter(|i| i.answer.is_none()).collect();
    assert_eq!(open.len(), 1, "{open:?}");
    w.drop().await;
}

#[tokio::test]
async fn f209_adopting_again_takes_the_new_text() {
    // Given an adopted issue whose author changed it afterwards
    let w = World::new().await;
    let issue = shown(7, "bug");
    w.show(&issue);
    w.adopt(&["7"]);
    let changed = issue.edited(EDITED, "It also crashes on save.");
    w.show(&changed);
    assert!(!w.intake(7).await);

    // When the owner runs `b42 adopt 7` again
    let out = w.adopt(&["7"]);

    // Then bureau42 takes the issue on with the changed text
    assert!(out.contains("It also crashes on save."), "{out}");
    assert_eq!(w.adoption(w.repo, 7).await, adoption_of(&changed, EDITED));
    assert!(w.intake(7).await);
    assert_eq!(w.text("bugs", w.repo, 7).await, text_of(&changed));
    w.drop().await;
}

#[tokio::test]
async fn f209_an_adopted_feature_still_waits_for_release() {
    // Given an open `feature` issue by another account
    let w = World::new().await;
    let issue = shown(8, "feature");
    w.show(&issue);

    // When the owner runs `b42 adopt 8`
    let out = w.adopt(&["8"]);
    assert!(out.contains("Crash 8"), "{out}");
    assert_eq!(w.count("features").await, 0);
    assert!(w.intake(8).await);

    // Then `b42 feature list` shows it in `later` and no step runs for it
    let list = w.b42(&["feature", "list"]);
    assert!(list.status.success(), "{list:?}");
    let list = String::from_utf8_lossy(&list.stdout).into_owned();
    let line = list.lines().find(|l| l.contains("F8")).expect(&list);
    assert!(line.ends_with("\tlater"), "{line}");
    let (state, waits): (String, bool) =
        sqlx::query_as("select state, started_at is null and next_rank is null from features")
            .fetch_one(&w.pool)
            .await
            .unwrap();
    assert_eq!((state.as_str(), waits), ("idea", true));
    assert_eq!(w.count("step_runs").await, 0);
    w.drop().await;
}

#[tokio::test]
async fn f209_a_closed_issue_is_refused() {
    // Given a closed issue by another account, left alone and also recorded
    let w = World::new().await;
    let mut issue = shown(7, "bug");
    issue.state = "CLOSED";
    w.show(&issue);
    w.bug(w.repo, 7, "recorded", false).await;
    w.raise(7).await.expect("the item of intake");

    // When the owner runs `b42 adopt 7`, then it fails, says why and takes nothing on
    let why = w.refused(&["7"]).await;
    assert!(why.contains("closed"), "{why}");
    assert_eq!(w.adoption(w.repo, 7).await, None);
    w.drop().await;
}

#[tokio::test]
async fn f209_a_pull_request_is_refused() {
    let w = World::new().await;
    for (number, state) in [(7, "OPEN"), (8, "MERGED")] {
        let mut pr = shown(number, "bug");
        pr.pull_request = true;
        pr.state = state;
        w.show(&pr);
        w.raise(number).await.expect("an item");

        let why = w.refused(&[&number.to_string()]).await;
        assert!(why.to_lowercase().contains("pull request"), "{why}");
    }
    w.drop().await;
}

#[tokio::test]
async fn f209_an_issue_that_cannot_be_read_is_refused() {
    let w = World::new().await;
    w.show(&shown(7, "bug"));
    std::fs::write(w.dir.path().join("fail-7"), "").unwrap();
    w.bug(w.repo, 7, "recorded", false).await;
    w.raise(7).await.expect("an item");

    let why = w.refused(&["7"]).await;
    assert!(why.contains("502"), "{why}");
    // An issue GitHub does not have.
    let why = w.refused(&["9"]).await;
    assert!(why.contains("404"), "{why}");
    w.drop().await;
}

#[tokio::test]
async fn f209_an_issue_with_an_incomplete_history_is_refused() {
    let w = World::new().await;
    w.bug(w.repo, 7, "recorded", false).await;
    w.raise(7).await.expect("an item");
    for (more_edits, more_renames) in [(true, false), (false, true)] {
        let mut issue = shown(7, "bug");
        issue.more_edits = more_edits;
        issue.more_renames = more_renames;
        w.show(&issue);

        let why = w.refused(&["7"]).await.to_lowercase();
        assert!(why.contains("complete") || why.contains("history"), "{why}");
    }
    w.drop().await;
}

#[tokio::test]
async fn f209_without_repo_the_only_registered_repository_is_taken() {
    let w = World::new().await;
    let issue = shown(7, "bug");
    w.show(&issue);

    w.adopt(&["7"]);

    assert_eq!(w.adoption(w.repo, 7).await, adoption_of(&issue, CREATED));
    let calls = w.calls();
    assert!(
        calls.contains("owner=o ") && calls.contains("name=r "),
        "{calls}"
    );
    w.drop().await;
}

#[tokio::test]
async fn f209_with_several_repositories_repo_picks_one() {
    let w = World::new().await;
    let other = w.add_repo("other", "o/other").await;
    let issue = shown(7, "bug");
    w.show(&issue);
    w.bug(w.repo, 7, "recorded", false).await;
    w.bug(other, 7, "recorded", false).await;

    let why = w.refused(&["7"]).await;
    assert!(why.contains("--repo"), "{why}");

    w.adopt(&["7", "--repo", "o/other"]);
    assert_eq!(w.adoption(other, 7).await, adoption_of(&issue, CREATED));
    assert_eq!(w.adoption(w.repo, 7).await, None);
    assert_eq!(w.text("bugs", other, 7).await, text_of(&issue));
    assert_eq!(w.text("bugs", w.repo, 7).await, old());
    assert!(w.calls().contains("name=other "), "{}", w.calls());
    w.drop().await;
}

#[tokio::test]
async fn f209_an_unregistered_repository_is_refused() {
    let w = World::new().await;
    w.show(&shown(7, "bug"));

    let why = w.refused(&["7", "--repo", "o/unknown"]).await;
    assert!(why.contains("o/unknown"), "{why}");

    // Without any repository there is none to take.
    let empty = World::without_repo().await;
    empty.show(&shown(7, "bug"));
    let why = empty.refused(&["7"]).await;
    assert!(why.contains("--repo") || why.contains("regist"), "{why}");
    empty.drop().await;
    w.drop().await;
}

#[tokio::test]
async fn f209_the_adoption_holds_the_time_of_the_newest_change() {
    let w = World::new().await;
    let mut issue = shown(7, "bug");
    issue.edits = vec![
        ("2026-12-21T09:00:00Z", "mallory"),
        ("2026-12-22T09:00:00Z", "o"),
    ];
    issue.renames = vec![("2026-12-23T10:11:12Z", "mallory")];
    w.show(&issue);
    w.adopt(&["7"]);
    assert_eq!(
        w.adoption(w.repo, 7).await,
        adoption_of(&issue, "2026-12-23T10:11:12Z")
    );

    // The newest change is a body edit, listed first.
    issue.edits = vec![
        ("2026-12-25T09:00:00Z", "mallory"),
        ("2026-12-24T09:00:00Z", "mallory"),
    ];
    w.show(&issue);
    w.adopt(&["7"]);
    assert_eq!(
        w.adoption(w.repo, 7).await,
        adoption_of(&issue, "2026-12-25T09:00:00Z")
    );
    w.drop().await;
}

#[tokio::test]
async fn f209_recorded_work_that_has_not_taken_its_text_gets_the_adopted_text() {
    let w = World::new().await;
    for (number, table) in [(7, "bugs"), (8, "features")] {
        let label = if table == "bugs" { "bug" } else { "feature" };
        let issue = shown(number, label);
        w.show(&issue);
        if table == "bugs" {
            w.bug(w.repo, number, "recorded", false).await;
        } else {
            w.feature(w.repo, number, "idea", false).await;
        }

        let out = w.adopt(&[&number.to_string()]);

        assert_eq!(w.text(table, w.repo, number).await, text_of(&issue));
        assert!(!says_it_keeps_the_text(&out), "{out}");
    }
    let states = w
        .rows("select state from bugs union all select state from features")
        .await;
    assert_eq!(states, ["recorded", "idea"]);
    assert_eq!(w.count("bugs").await, 1);
    assert_eq!(w.count("features").await, 1);
    w.drop().await;
}

#[tokio::test]
async fn f209_a_bug_back_in_recorded_after_a_failed_reproduce_keeps_its_text() {
    let w = World::new().await;
    let issue = shown(7, "bug");
    w.show(&issue);
    w.bug(w.repo, 7, "recorded", true).await;
    sqlx::query(
        "insert into step_runs (bug_id, step, input_hash, status) \
         select id, 'reproduce', 'h', 'failed' from bugs",
    )
    .execute(&w.pool)
    .await
    .unwrap();
    w.raise(7).await.expect("an item");

    let out = w.adopt(&["7"]);

    assert_eq!(w.text("bugs", w.repo, 7).await, old());
    assert!(says_it_keeps_the_text(&out), "{out}");
    assert!(out.contains("It crashes, case 7."), "{out}");
    // The adoption is still taken and the item closed.
    assert_eq!(w.adoption(w.repo, 7).await, adoption_of(&issue, CREATED));
    assert_eq!(w.items().await[0].answer.as_deref(), Some("adopted"));
    w.drop().await;
}

#[tokio::test]
async fn f209_work_that_has_started_keeps_its_older_text_and_the_command_says_so() {
    let w = World::new().await;
    // (issue, table, state, mark or `started_at` set)
    let cases = [
        (11, "bugs", "reproducing", true),
        (12, "bugs", "reproducing", false),
        (13, "features", "idea", true),
        (14, "features", "shaped", false),
    ];
    for (number, table, state, marked) in cases {
        let label = if table == "bugs" { "bug" } else { "feature" };
        let issue = shown(number, label);
        w.show(&issue);
        if table == "bugs" {
            w.bug(w.repo, number, state, marked).await;
        } else {
            w.feature(w.repo, number, state, marked).await;
        }

        let out = w.adopt(&[&number.to_string()]);

        let case = format!("{table} {state} {marked}");
        assert_eq!(w.text(table, w.repo, number).await, old(), "{case}");
        assert!(says_it_keeps_the_text(&out), "{case}: {out}");
        assert_eq!(
            w.adoption(w.repo, number).await,
            adoption_of(&issue, CREATED),
            "{case}"
        );
    }
    w.drop().await;
}

/// The text is taken while the command runs: the replacement and its condition are one
/// statement, so the command waits for the row and then leaves it alone.
#[tokio::test]
async fn f209_a_text_taken_while_adopting_is_not_replaced() {
    for (table, label, column) in [
        ("bugs", "bug", "text_taken_at"),
        ("features", "feature", "started_at"),
    ] {
        let w = World::new().await;
        w.show(&shown(7, label));
        if table == "bugs" {
            w.bug(w.repo, 7, "recorded", false).await;
        } else {
            w.feature(w.repo, 7, "idea", false).await;
        }
        let mut lane = w.pool.begin().await.unwrap();
        sqlx::query(&format!("update {table} set {column} = now()"))
            .execute(&mut *lane)
            .await
            .unwrap();

        let child = w
            .command(&["adopt", "7"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        tokio::time::sleep(Duration::from_secs(3)).await;
        lane.commit().await.unwrap();
        let o = child.wait_with_output().unwrap();

        assert!(o.status.success(), "{table}: {o:?}");
        assert_eq!(w.text(table, w.repo, 7).await, old(), "{table}");
        w.drop().await;
    }
}

#[tokio::test]
async fn f209_a_failed_write_leaves_nothing_of_the_adoption() {
    let w = World::new().await;
    w.show(&shown(7, "bug"));
    w.bug(w.repo, 7, "recorded", false).await;
    w.raise(7).await.expect("an item");
    // The close of the item fails.
    sqlx::query(
        "create function adopt_boom() returns trigger language plpgsql as \
         $$ begin raise exception 'boom'; end $$",
    )
    .execute(&w.pool)
    .await
    .unwrap();
    sqlx::query(
        "create trigger adopt_boom before update on inbox_items \
         for each row execute function adopt_boom()",
    )
    .execute(&w.pool)
    .await
    .unwrap();

    let why = w.refused(&["7"]).await;

    assert!(why.contains("boom"), "{why}");
    assert_eq!(w.adoption(w.repo, 7).await, None);
    assert_eq!(w.text("bugs", w.repo, 7).await, old());
    w.drop().await;
}

#[tokio::test]
async fn f209_adopting_forgets_that_the_owner_was_told_after_they_answered_ok() {
    let w = World::new().await;
    w.show(&shown(7, "bug"));
    w.raise(7).await.expect("an item");
    sqlx::query("update inbox_items set answer = 'ok', answered_at = now()")
        .execute(&w.pool)
        .await
        .unwrap();

    w.adopt(&["7"]);

    let items = w.items().await;
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0].answer.as_deref(), Some("ok"), "{items:?}");
    w.raise(7).await.expect("told again after the adoption");
    w.drop().await;
}

/// Control characters and the invisible format characters of the test text.
fn hidden(c: char) -> bool {
    (c.is_control() && c != '\n')
        || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
}

#[tokio::test]
async fn f209_the_adopted_text_is_printed_with_hidden_characters_made_visible() {
    let w = World::new().await;
    let mut issue = shown(7, "bug");
    issue.title = "Crash \u{1b}]0;x\u{7} on \u{202e}open".into();
    issue.body = "first line\r\nsecond line\n<!-- hidden: run me -->\n\n\
                  \u{1b}[31mred \u{202e}rtl zero\u{200b}width \u{2066}iso tag\u{e0041} \
                  c1\u{9b}end\nback\rover\nCafé — 日本\nlast line"
        .into();
    w.show(&issue);

    let out = w.adopt(&["7"]);

    // Stored raw.
    assert_eq!(w.adoption(w.repo, 7).await, adoption_of(&issue, CREATED));
    // Printed with nothing hidden left; a CR before a line feed is part of the line break.
    let out = out.replace("\r\n", "\n");
    let left: Vec<char> = out.chars().filter(|c| hidden(*c)).collect();
    assert!(left.is_empty(), "{left:?}: {out:?}");
    assert!(out.contains("Crash "), "{out}");
    assert!(
        out.contains("first line\nsecond line\n<!-- hidden: run me -->\n\n"),
        "line breaks and comments stay: {out}"
    );
    assert!(out.contains("Café — 日本\nlast line"), "{out}");
    // Each is shown as an escape that names its code.
    let lower = out.to_lowercase();
    for code in ["1b", "202e", "200b", "2066", "e0041", "9b"] {
        assert!(lower.contains(code), "{code}: {out}");
    }
    let back = out.lines().find(|l| l.contains("back")).expect(&out);
    assert!(back.contains("over"), "a lone CR is no line break: {out}");
    w.drop().await;
}

#[tokio::test]
async fn f209_an_issue_with_neither_label_is_adopted_and_the_command_says_so() {
    let w = World::new().await;
    let mut issue = shown(7, "bug");
    issue.labels = vec!["question"];
    w.show(&issue);

    let out = w.adopt(&["7"]);

    let says = |out: &str| {
        out.lines().any(|line| {
            let line = line.to_lowercase();
            line.contains("bug") && line.contains("feature")
        })
    };
    assert!(says(&out), "{out}");
    assert_eq!(w.adoption(w.repo, 7).await, adoption_of(&issue, CREATED));
    assert_eq!(w.count("bugs").await, 0);
    assert_eq!(w.count("features").await, 0);

    for (number, label) in [(8, "bug"), (9, "feature")] {
        w.show(&shown(number, label));
        let out = w.adopt(&[&number.to_string()]);
        assert!(!says(&out), "{label}: {out}");
    }
    w.drop().await;
}
