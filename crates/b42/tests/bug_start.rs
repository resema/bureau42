//! Feature #188, story command (SYS-110, SYS-111, SYS-113): `b42 bug start
//! <issue> [--repo]` through the built binary, one private schema per test.

use b42_store::first::{self, First};
use b42_store::usage::{self, RawLimit, Reading};
use b42_testdb::TestSchema;
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::process::{Command, Output};

/// A migrated schema with the repositories `demo` and `other`; `demo` has the
/// recorded bugs #1 and #2. #2 is recorded first, so no row id of `b42 bug
/// show` equals the issue number.
struct Db {
    pool: PgPool,
    schema: TestSchema,
}

impl Db {
    async fn new() -> Db {
        let schema = TestSchema::create("bug_start").await;
        let pool = PgPoolOptions::new()
            .max_connections(2)
            .connect(&schema.url)
            .await
            .unwrap();
        b42_store::migrate(&pool).await.unwrap();
        sqlx::query(
            "insert into repos (name, github) values ('demo', 'o/demo'), ('other', 'o/other')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let db = Db { pool, schema };
        db.bug("demo", 2).await;
        db.bug("demo", 1).await;
        db
    }

    /// Record a `recorded` bug.
    async fn bug(&self, repo: &str, issue: i32) {
        sqlx::query(
            "insert into bugs (repo_id, issue_number, title, state) \
             select id, $2, 't', 'recorded' from repos where name = $1",
        )
        .bind(repo)
        .bind(issue)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// Record a current reading of `pct` percent of the plan window.
    async fn reading(&self, pct: f64) {
        let now: i64 = sqlx::query_scalar("select extract(epoch from now())::bigint")
            .fetch_one(&self.pool)
            .await
            .unwrap();
        let r = Reading {
            at: now,
            five_hour: Some(RawLimit {
                pct,
                resets_at: now + 3600,
            }),
            seven_day: None,
        };
        usage::record_reading(&self.pool, None, &r).await.unwrap();
    }

    /// The chosen bug as repository name and issue number.
    async fn choice(&self) -> Option<(String, i32)> {
        first::read(&self.pool)
            .await
            .unwrap()
            .map(|First { repo, issue, .. }| (repo, issue))
    }

    /// What a refused command must leave alone: the choice and the bugs.
    async fn snapshot(&self) -> (Vec<String>, Vec<String>) {
        let choice = sqlx::query_scalar("select f::text from bug_first f")
            .fetch_all(&self.pool)
            .await
            .unwrap();
        let bugs = sqlx::query_scalar("select b::text from bugs b order by id")
            .fetch_all(&self.pool)
            .await
            .unwrap();
        (choice, bugs)
    }

    fn b42(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_b42"))
            .args(args)
            .env("B42_DATABASE_URL", &self.schema.url)
            // Never the owner's Keychain item: it opens the live database.
            .env("B42_DB_KEYCHAIN_ITEM", "bureau42-test-absent")
            // Never the owner's settings or window size.
            .env("B42_CONFIG", "/nonexistent/b42-bug-start.toml")
            .env_remove("B42_PLAN_WINDOW_PU")
            .output()
            .unwrap()
    }

    /// `b42 bug start` that must succeed; what it prints.
    fn start(&self, args: &[&str]) -> String {
        let o = self.b42(&[&["bug", "start"], args].concat());
        assert!(o.status.success(), "{args:?}: {o:?}");
        String::from_utf8_lossy(&o.stdout).into_owned()
    }

    /// `b42 bug start` that must be refused and change nothing; what it prints.
    async fn refused(&self, args: &[&str]) -> String {
        let before = self.snapshot().await;
        let o = self.b42(&[&["bug", "start"], args].concat());
        assert!(!o.status.success(), "{args:?}: {o:?}");
        assert_eq!(self.snapshot().await, before, "{args:?}");
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        )
    }

    async fn drop(self) {
        self.pool.close().await;
        drop(self.schema);
    }
}

fn demo(issue: i32) -> Option<(String, i32)> {
    Some(("demo".to_owned(), issue))
}

#[tokio::test]
async fn f188_bug_start_chooses_the_bug_by_its_issue_number() {
    let db = Db::new().await;
    db.reading(10.0).await;
    let out = db.start(&["2"]);
    assert!(out.contains("#2") && out.contains("first"), "{out}");
    assert_eq!(db.choice().await, demo(2));
    db.drop().await;
}

#[tokio::test]
async fn f188_with_nothing_to_wait_for_it_starts_on_the_next_pass() {
    let db = Db::new().await;
    db.reading(10.0).await;
    let out = db.start(&["2"]);
    assert!(out.contains("next pass"), "{out}");
    db.drop().await;
}

/// The command's part of the feature's demo "the plan window still holds".
#[tokio::test]
async fn f188_at_90_percent_the_answer_names_the_plan_window_and_its_reset() {
    let db = Db::new().await;
    db.reading(90.0).await;
    let frees_at = usage::plan_window(&db.pool, usage::DEFAULT_WINDOW_PU)
        .await
        .unwrap()
        .frees_at
        .unwrap();
    let out = db.start(&["2"]);
    assert!(out.contains("#2") && out.contains("first"), "{out}");
    assert!(out.contains("plan window"), "{out}");
    assert!(out.contains(&frees_at), "{frees_at}: {out}");
    assert!(!out.contains("next pass"), "{out}");
    assert_eq!(db.choice().await, demo(2));
    db.drop().await;
}

#[tokio::test]
async fn f188_without_a_reading_it_says_the_usage_is_not_known_yet() {
    let db = Db::new().await;
    let out = db.start(&["2"]);
    assert!(out.contains("#2") && out.contains("first"), "{out}");
    assert!(out.contains("the plan usage is not known yet"), "{out}");
    assert!(!out.contains("next pass"), "no start is promised: {out}");
    assert_eq!(db.choice().await, demo(2));
    db.drop().await;
}

#[tokio::test]
async fn f188_a_usage_that_cannot_be_read_is_said_and_no_start_promised() {
    let db = Db::new().await;
    let mut conn = db.pool.acquire().await.unwrap();
    usage::record_read_failure(&mut conn, "no claude")
        .await
        .unwrap();
    drop(conn);
    let out = db.start(&["2"]);
    assert!(out.contains("#2") && out.contains("first"), "{out}");
    assert!(
        out.contains("the plan usage cannot be read: no claude"),
        "{out}"
    );
    assert!(!out.contains("next pass"), "no start is promised: {out}");
    assert_eq!(db.choice().await, demo(2));
    db.drop().await;
}

/// The feature's demo "a finished bug is refused".
#[tokio::test]
async fn f188_a_finished_bug_is_refused() {
    let db = Db::new().await;
    sqlx::query("update bugs set state = 'done' where issue_number = 1")
        .execute(&db.pool)
        .await
        .unwrap();
    let why = db.refused(&["1"]).await;
    assert!(why.contains("#1") && why.contains("done"), "{why}");
    assert_eq!(db.choice().await, None);
    db.drop().await;
}

/// #456: `bug start` is the owner's way out of `dropped`; the bug is back in the
/// lane and keeps its branch and red commit.
#[tokio::test]
async fn bug456_bug_start_puts_a_dropped_bug_back_into_the_lane() {
    let db = Db::new().await;
    db.reading(10.0).await;
    sqlx::query(
        "update bugs set state = 'exception', detail = 'dropped', \
         branch = 'bug/1', red_sha = 'redsha' where issue_number = 1",
    )
    .execute(&db.pool)
    .await
    .unwrap();

    db.start(&["1"]);

    let (state, detail, branch, red): (String, String, Option<String>, Option<String>) =
        sqlx::query_as("select state, detail, branch, red_sha from bugs where issue_number = 1")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert!(
        state != "exception" && state != "done",
        "not back in the lane: {state} {detail}"
    );
    assert_eq!(branch.as_deref(), Some("bug/1"));
    assert_eq!(red.as_deref(), Some("redsha"));
    db.drop().await;
}

/// #456: the next tick would drop a bug with a closed issue again, so `bug
/// start` asks for the issue to be reopened first.
#[tokio::test]
async fn bug456_bug_start_refuses_a_dropped_bug_whose_issue_is_closed() {
    use std::os::unix::fs::PermissionsExt;

    let db = Db::new().await;
    db.reading(10.0).await;
    sqlx::query("update bugs set state = 'exception', detail = 'dropped' where issue_number = 1")
        .execute(&db.pool)
        .await
        .unwrap();
    // A fake `gh`: issue #1 of `o/demo` is closed.
    let gh = tempfile::tempdir().unwrap();
    let bin = gh.path().join("gh");
    std::fs::write(
        &bin,
        "#!/bin/sh\ncase \"$*\" in *repos/o/demo/issues/1*) echo '{\"state\":\"closed\"}';; esac\n",
    )
    .unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        gh.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let before = db.snapshot().await;

    let o = Command::new(env!("CARGO_BIN_EXE_b42"))
        .args(["bug", "start", "1"])
        .env("PATH", path)
        .env("B42_DATABASE_URL", &db.schema.url)
        .env("B42_DB_KEYCHAIN_ITEM", "bureau42-test-absent")
        .env("B42_CONFIG", "/nonexistent/b42-bug-start.toml")
        .env_remove("B42_PLAN_WINDOW_PU")
        .output()
        .unwrap();

    assert!(!o.status.success(), "{o:?}");
    let why = String::from_utf8_lossy(&o.stderr);
    assert!(why.contains("reopen issue #1 first"), "{why}");
    assert_eq!(db.snapshot().await, before);
    db.drop().await;
}

#[tokio::test]
async fn f188_an_unknown_number_is_refused() {
    let db = Db::new().await;
    db.reading(10.0).await;
    db.start(&["2"]);
    let why = db.refused(&["77"]).await;
    assert!(why.contains("#77"), "{why}");
    assert_eq!(db.choice().await, demo(2));
    db.drop().await;
}

#[tokio::test]
async fn f188_a_number_in_two_repositories_is_refused_and_repo_chooses() {
    let db = Db::new().await;
    db.bug("other", 1).await;
    let why = db.refused(&["1"]).await;
    assert!(why.contains("demo") && why.contains("other"), "{why}");
    assert_eq!(db.choice().await, None);

    let out = db.start(&["1", "--repo", "other"]);
    assert!(out.contains("#1") && out.contains("first"), "{out}");
    assert_eq!(db.choice().await, Some(("other".to_owned(), 1)));
    db.drop().await;
}
