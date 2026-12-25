//! SYS-13: `b42 demo reset` and `b42 demo seed` against a local bare remote,
//! a fake forge and a private Postgres schema.

use b42::Refused;
use b42::demo::{self, CLOSE_COMMENT};
use b42::forge::{FakeForge, Forge};
use b42::git::Remote;
use b42_testdb::TestSchema;
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::path::{Path, PathBuf};
use std::process::Command;

const REPO: &str = "resema/bureau42-demo";

const IDENT: [(&str, &str); 4] = [
    ("GIT_AUTHOR_NAME", "Test"),
    ("GIT_AUTHOR_EMAIL", "test@example.com"),
    ("GIT_COMMITTER_NAME", "Test"),
    ("GIT_COMMITTER_EMAIL", "test@example.com"),
];

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .envs(IDENT)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

/// A bare remote built from the real demo baseline files, with an annotated
/// `baseline` tag (unless `tag` is false), and a work clone to push from.
struct Fixture {
    _tmp: tempfile::TempDir,
    bare: PathBuf,
    work: PathBuf,
    baseline: String,
}

impl Fixture {
    fn new(tag: bool) -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let bare = tmp.path().join("remote.git");
        let work = tmp.path().join("work");
        std::fs::create_dir_all(&bare).unwrap();
        git(
            &bare,
            &["init", "--bare", "--quiet", "--initial-branch=main"],
        );
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/demo-baseline");
        copy_dir(&fixtures, &work);
        git(&work, &["init", "--quiet", "--initial-branch=main"]);
        git(&work, &["add", "-A"]);
        git(&work, &["commit", "--quiet", "-m", "baseline"]);
        let baseline = git(&work, &["rev-parse", "HEAD"]);
        git(&work, &["remote", "add", "origin", bare.to_str().unwrap()]);
        git(&work, &["push", "--quiet", "origin", "main"]);
        if tag {
            git(&work, &["tag", "-a", "baseline", "-m", "baseline"]);
            git(&work, &["push", "--quiet", "origin", "baseline"]);
        }
        Fixture {
            _tmp: tmp,
            bare,
            work,
            baseline,
        }
    }

    fn remote(&self) -> Remote {
        let mut r = Remote::new(format!("file://{}", self.bare.display()));
        r.env = IDENT
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        r
    }

    fn bare(&self, args: &[&str]) -> String {
        git(&self.bare, args)
    }

    /// Commit a file on `branch` in the work clone and push it.
    fn push_commit(&self, branch: &str, file: &str) {
        git(&self.work, &["checkout", "--quiet", "-B", branch, "main"]);
        std::fs::write(self.work.join(file), "x").unwrap();
        git(&self.work, &["add", "-A"]);
        git(&self.work, &["commit", "--quiet", "-m", file]);
        git(
            &self.work,
            &["push", "--quiet", "--force", "origin", branch],
        );
        git(&self.work, &["checkout", "--quiet", "main"]);
    }
}

struct Db {
    pool: PgPool,
    schema: TestSchema,
}

impl Db {
    async fn new() -> Db {
        let schema = TestSchema::create("demo").await;
        let pool = PgPoolOptions::new()
            .max_connections(2)
            .connect(&schema.url)
            .await
            .unwrap();
        b42_store::migrate(&pool).await.unwrap();
        Db { pool, schema }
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

    /// Two repos, each with a bug, a step run, a queue entry and an inbox item.
    async fn populate(&self) {
        for (name, issue) in [(REPO, 1), ("other/repo", 2)] {
            // As registered for real: a short name, the GitHub repo apart.
            sqlx::query("insert into repos (name, github) values ($1, $2)")
                .bind(format!("short-{issue}"))
                .bind(name)
                .execute(&self.pool)
                .await
                .unwrap();
            let repo_id: i64 = sqlx::query_scalar("select id from repos where github = $1")
                .bind(name)
                .fetch_one(&self.pool)
                .await
                .unwrap();
            let bug_id: i64 = sqlx::query_scalar(
                "insert into bugs (repo_id, issue_number, title, state) \
                 values ($1, $2, 't', 'recorded') returning id",
            )
            .bind(repo_id)
            .bind(issue)
            .fetch_one(&self.pool)
            .await
            .unwrap();
            sqlx::query(
                "insert into step_runs (bug_id, step, input_hash, status) \
                 values ($1, 'fix', 'h', 'running')",
            )
            .bind(bug_id)
            .execute(&self.pool)
            .await
            .unwrap();
            sqlx::query(
                "insert into queue_entries (repo_id, pr_number, branch, state) \
                 values ($1, 5, 'b', 'queued')",
            )
            .bind(repo_id)
            .execute(&self.pool)
            .await
            .unwrap();
            sqlx::query(
                "insert into inbox_items (kind, subject, title, options, repo_id) \
                 values ('question', 's', 't', '{ok}', $1)",
            )
            .bind(repo_id)
            .execute(&self.pool)
            .await
            .unwrap();
            // A lane exception: no repo_id, linked from the bug.
            sqlx::query(
                "with i as (insert into inbox_items (kind, subject, title, options) \
                 values ('exception', 's', 't', '{retry,drop}') returning id) \
                 update bugs set inbox_item_id = (select id from i) where id = $1",
            )
            .bind(bug_id)
            .execute(&self.pool)
            .await
            .unwrap();
        }
    }
}

fn is_refusal(e: &anyhow::Error) -> bool {
    e.downcast_ref::<Refused>().is_some()
}

#[tokio::test]
async fn sys13_reset_forces_main_to_baseline() {
    let fx = Fixture::new(true);
    fx.push_commit("main", "extra1.txt");
    fx.push_commit("main", "extra2.txt");
    assert_ne!(fx.bare(&["rev-parse", "main"]), fx.baseline);
    let db = Db::new().await;
    let line = demo::reset(&fx.remote(), &FakeForge::default(), &db.pool, REPO, true)
        .await
        .unwrap();
    assert_eq!(fx.bare(&["rev-parse", "main"]), fx.baseline);
    assert!(
        line.starts_with(&format!("reset {REPO}: main at {}", &fx.baseline[..7])),
        "{line}"
    );
    db.drop().await;
}

#[tokio::test]
async fn sys13_reset_deletes_other_branches_but_keeps_tags() {
    let fx = Fixture::new(true);
    fx.push_commit("feature", "a.txt");
    fx.push_commit("fix/x", "b.txt");
    git(&fx.work, &["tag", "v1"]);
    git(&fx.work, &["push", "--quiet", "origin", "v1"]);
    let db = Db::new().await;
    let line = demo::reset(&fx.remote(), &FakeForge::default(), &db.pool, REPO, true)
        .await
        .unwrap();
    assert_eq!(fx.bare(&["branch", "--format=%(refname:short)"]), "main");
    let tags = fx.bare(&["tag", "--list"]);
    assert_eq!(tags.lines().collect::<Vec<_>>(), ["baseline", "v1"]);
    assert!(line.contains("2 branches deleted"), "{line}");
    db.drop().await;
}

#[tokio::test]
async fn sys13_reset_closes_open_prs_and_bug_issues_only() {
    let fx = Fixture::new(true);
    let forge = FakeForge::default();
    let pr = forge.add_pr();
    let bug = forge.add_issue(&["bug"]);
    let plain = forge.add_issue(&[]);
    let other = forge.add_issue(&["question"]);
    let db = Db::new().await;
    let line = demo::reset(&fx.remote(), &forge, &db.pool, REPO, true)
        .await
        .unwrap();
    assert!(forge.open_prs().is_empty());
    let open: Vec<u64> = forge
        .issues()
        .iter()
        .filter(|i| i.open)
        .map(|i| i.number)
        .collect();
    assert_eq!(open, [plain, other]);
    let mut commented = forge.comments();
    commented.sort();
    assert_eq!(
        commented,
        [
            (pr, CLOSE_COMMENT.to_string()),
            (bug, CLOSE_COMMENT.to_string())
        ]
    );
    assert!(line.ends_with("1 PR and 1 issue closed"), "{line}");
    db.drop().await;
}

#[tokio::test]
async fn sys13_reset_removes_only_that_repos_live_state() {
    let fx = Fixture::new(true);
    let db = Db::new().await;
    db.populate().await;
    demo::reset(&fx.remote(), &FakeForge::default(), &db.pool, REPO, true)
        .await
        .unwrap();
    for t in ["bugs", "step_runs", "queue_entries"] {
        assert_eq!(db.count(t).await, 1, "{t}");
    }
    assert_eq!(
        db.count("inbox_items").await,
        2,
        "the other repo's two items"
    );
    assert_eq!(db.count("repos").await, 2);
    let left: String =
        sqlx::query_scalar("select r.github from bugs b join repos r on r.id = b.repo_id")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(left, "other/repo");
    db.drop().await;
}

#[tokio::test]
async fn sys13_reset_removes_story_feature_accept_and_decision_items_of_the_repo_only() {
    let fx = Fixture::new(true);
    let db = Db::new().await;
    db.populate().await;
    for (name, issue) in [(REPO, 7), ("other/repo", 8)] {
        let feature: i64 = sqlx::query_scalar(
            "insert into features (repo_id, issue_number, title) \
             select id, $2, 't' from repos where github = $1 returning id",
        )
        .bind(name)
        .bind(issue)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        sqlx::query(
            "insert into stories (feature_id, story_id, position, title, paths, spec) \
             values ($1, 'a', 0, 't', '{x}', 's')",
        )
        .bind(feature)
        .execute(&db.pool)
        .await
        .unwrap();
        sqlx::query("insert into accepts (feature_id) values ($1)")
            .bind(feature)
            .execute(&db.pool)
            .await
            .unwrap();
        // Exceptions have no repo_id; they are linked from their row.
        for table in ["features", "stories", "accepts"] {
            let key = if table == "features" {
                "id"
            } else {
                "feature_id"
            };
            sqlx::query(&format!(
                "with i as (insert into inbox_items (kind, subject, title, options) \
                 values ('exception', 's', 't', '{{retry,drop}}') returning id) \
                 update {table} set inbox_item_id = (select id from i) where {key} = $1"
            ))
            .bind(feature)
            .execute(&db.pool)
            .await
            .unwrap();
        }
        sqlx::query(
            "with i as (insert into inbox_items (kind, subject, title, options, repo_id) \
             select 'decision', 's', 't', '{ok}', id from repos where github = $1 \
             returning id, repo_id) \
             insert into decision_items \
             (inbox_item_id, repo_id, pr_number, path, q_id, open_count, total_count) \
             select id, repo_id, 9, 'p', 'Q1', 1, 1 from i",
        )
        .bind(name)
        .execute(&db.pool)
        .await
        .unwrap();
    }
    // Per repo: question, bug, feature, story, accept and decision.
    assert_eq!(db.count("inbox_items").await, 12);
    demo::reset(&fx.remote(), &FakeForge::default(), &db.pool, REPO, true)
        .await
        .unwrap();
    assert_eq!(db.count("inbox_items").await, 6);
    assert_eq!(db.count("decision_items").await, 1);
    db.drop().await;
}

#[tokio::test]
async fn sys13_reset_refuses_without_yes() {
    let fx = Fixture::new(true);
    fx.push_commit("main", "extra.txt");
    let head = fx.bare(&["rev-parse", "main"]);
    let db = Db::new().await;
    let e = demo::reset(&fx.remote(), &FakeForge::default(), &db.pool, REPO, false)
        .await
        .unwrap_err();
    assert!(is_refusal(&e), "{e:#}");
    assert_eq!(fx.bare(&["rev-parse", "main"]), head);
    db.drop().await;
}

#[tokio::test]
async fn sys13_reset_refuses_without_baseline_tag() {
    let fx = Fixture::new(false);
    fx.push_commit("feature", "a.txt");
    let forge = FakeForge::default();
    forge.add_pr();
    let db = Db::new().await;
    let e = demo::reset(&fx.remote(), &forge, &db.pool, REPO, true)
        .await
        .unwrap_err();
    assert!(is_refusal(&e), "{e:#}");
    assert!(e.to_string().contains("baseline"));
    assert_eq!(fx.bare(&["branch", "--list", "feature"]).trim(), "feature");
    assert_eq!(forge.open_prs().len(), 1);
    db.drop().await;
}

#[test]
fn sys13_seed_refuses_when_main_is_not_baseline() {
    let fx = Fixture::new(true);
    fx.push_commit("main", "extra.txt");
    let forge = FakeForge::default();
    let e = demo::seed(&fx.remote(), &forge, REPO, 1, true).unwrap_err();
    assert!(is_refusal(&e), "{e:#}");
    assert!(e.to_string().contains("b42 demo reset"));
    assert!(forge.issues().is_empty());
}

#[test]
fn sys13_seed_refuses_unknown_seed_and_missing_yes() {
    let fx = Fixture::new(true);
    let forge = FakeForge::default();
    assert!(is_refusal(
        &demo::seed(&fx.remote(), &forge, REPO, 4, true).unwrap_err()
    ));
    assert!(is_refusal(
        &demo::seed(&fx.remote(), &forge, REPO, 0, true).unwrap_err()
    ));
    assert!(is_refusal(
        &demo::seed(&fx.remote(), &forge, REPO, 1, false).unwrap_err()
    ));
    assert_eq!(fx.bare(&["rev-parse", "main"]), fx.baseline);
}

#[test]
fn sys13_seed_applies_each_patch_and_commits_demo_start() {
    for n in 1..=3 {
        let fx = Fixture::new(true);
        demo::seed(&fx.remote(), &FakeForge::default(), REPO, n, true)
            .unwrap_or_else(|e| panic!("seed {n}: {e:#}"));
        assert_eq!(
            fx.bare(&["log", "-1", "--format=%s", "main"]),
            "Demo start",
            "seed {n}"
        );
        assert_eq!(fx.bare(&["rev-parse", "main^"]), fx.baseline, "seed {n}");
        assert_eq!(fx.bare(&["rev-list", "--count", "main"]), "2", "seed {n}");
    }
}

#[test]
fn sys13_seed_opens_a_bug_issue_with_the_seed_title() {
    let fx = Fixture::new(true);
    let forge = FakeForge::default();
    let line = demo::seed(&fx.remote(), &forge, REPO, 2, true).unwrap();
    let issues = forge.issues();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].labels, ["bug"]);
    assert_eq!(
        issues[0].title,
        "Fixed discount over three or more VAT rates loses a cent"
    );
    assert!(
        issues[0]
            .body
            .starts_with("I have an invoice with three items")
    );
    assert!(forge.labels().contains(&"bug".to_string()));
    assert!(line.contains(&format!("#{}", issues[0].number)));
    assert!(line.contains(&format!("https://github.com/{REPO}/issues/")));
}

#[test]
fn sys13_seed_commit_does_not_hint_at_the_bug() {
    let fx = Fixture::new(true);
    demo::seed(&fx.remote(), &FakeForge::default(), REPO, 3, true).unwrap();
    assert_eq!(fx.bare(&["log", "-1", "--format=%B", "main"]), "Demo start");
}

#[test]
fn sys13_remote_url_maps_repo_to_github() {
    // Only meaningful when the override is unset, as in CI.
    if std::env::var("B42_DEMO_REMOTE_URL").is_err() {
        assert_eq!(demo::remote_url("a/b"), "https://github.com/a/b.git");
    }
}

#[tokio::test]
async fn sys13_a_bug_and_a_feature_with_the_same_id_keep_their_own_runs_and_reset_removes_both() {
    let fx = Fixture::new(true);
    let db = Db::new().await;
    db.populate().await;
    // One feature per repo: ids 1 and 2, the same numbers as the bugs.
    for issue in [1, 2] {
        sqlx::query(
            "insert into features (repo_id, issue_number, title) \
             select id, 7, 'f' from repos where name = $1",
        )
        .bind(format!("short-{issue}"))
        .execute(&db.pool)
        .await
        .unwrap();
    }
    let ids: Vec<(i64, i64)> = sqlx::query_as(
        "select b.id, f.id from bugs b join features f on f.repo_id = b.repo_id order by b.id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(ids, [(1, 1), (2, 2)]);
    // The same input hash for the same numeric id: each keeps its own run.
    for f in [1, 2] {
        sqlx::query(
            "insert into step_runs (feature_id, step, input_hash, status) \
             values ($1, 'shape', 'h', 'running')",
        )
        .bind(f)
        .execute(&db.pool)
        .await
        .unwrap();
    }
    assert_eq!(db.count("step_runs").await, 4);
    // Exactly one owner, and no second run with the same input per kind.
    let both = "insert into step_runs (bug_id, feature_id, step, input_hash, status) \
                values (1, 1, 'shape', 'x', 'running')";
    assert!(sqlx::query(both).execute(&db.pool).await.is_err());
    let dup = "insert into step_runs (feature_id, step, input_hash, status) \
               values (1, 'shape', 'h', 'running')";
    assert!(sqlx::query(dup).execute(&db.pool).await.is_err());

    demo::reset(&fx.remote(), &FakeForge::default(), &db.pool, REPO, true)
        .await
        .unwrap();
    let left: Vec<(Option<i64>, Option<i64>)> =
        sqlx::query_as("select bug_id, feature_id from step_runs order by id")
            .fetch_all(&db.pool)
            .await
            .unwrap();
    assert_eq!(left, [(Some(2), None), (None, Some(2))]);
    db.drop().await;
}

#[tokio::test]
async fn sys27_reset_closes_feature_issues_and_feature_prs() {
    let fx = Fixture::new(true);
    let forge = FakeForge::default();
    let feature_pr = forge.add_pr();
    let bug = forge.add_issue(&["bug"]);
    let feature = forge.add_issue(&["feature"]);
    let plain = forge.add_issue(&[]);
    let db = Db::new().await;
    let line = demo::reset(&fx.remote(), &forge, &db.pool, REPO, true)
        .await
        .unwrap();
    assert!(forge.open_prs().is_empty());
    assert_eq!(forge.closed_prs(), [feature_pr]);
    let open: Vec<u64> = forge
        .issues()
        .iter()
        .filter(|i| i.open)
        .map(|i| i.number)
        .collect();
    assert_eq!(open, [plain]);
    let mut commented: Vec<u64> = forge.comments().iter().map(|c| c.0).collect();
    commented.sort();
    assert_eq!(commented, [feature_pr, bug, feature]);
    assert!(line.ends_with("1 PR and 2 issues closed"), "{line}");
    db.drop().await;
}

#[tokio::test]
async fn sys27_reset_removes_only_that_repos_feature_rows() {
    let fx = Fixture::new(true);
    let db = Db::new().await;
    db.populate().await;
    for (name, issue) in [(REPO, 7), ("other/repo", 8)] {
        sqlx::query(
            "insert into features (repo_id, issue_number, title) \
             select id, $2, 't' from repos where github = $1",
        )
        .bind(name)
        .bind(issue)
        .execute(&db.pool)
        .await
        .unwrap();
    }
    // Each feature has a loaded story plan (SYS-24): it goes with the feature.
    sqlx::query(
        "insert into stories (feature_id, story_id, position, title, paths, spec) \
         select id, 's1', 0, 't', '{x}', 's' from features",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    // And a reserved ID block (ids_): it goes with the feature too.
    sqlx::query(
        "insert into feature_ids (feature_id, kind, first, count) \
         select id, 'SYS', 1, 10 from features",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    demo::reset(&fx.remote(), &FakeForge::default(), &db.pool, REPO, true)
        .await
        .unwrap();
    assert_eq!(db.count("features").await, 1);
    assert_eq!(db.count("stories").await, 1);
    assert_eq!(db.count("feature_ids").await, 1);
    let left: String =
        sqlx::query_scalar("select r.github from features f join repos r on r.id = f.repo_id")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(left, "other/repo");
    db.drop().await;
}

#[test]
fn sys27_seed_feature_opens_a_feature_issue_with_the_idea_text() {
    let forge = FakeForge::default();
    let line = demo::seed_feature(&forge, REPO, 3).unwrap();
    let issues = forge.issues();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].labels, ["feature"]);
    assert_eq!(
        issues[0].title,
        "Show the percentage on a percent discount line"
    );
    assert!(issues[0].body.contains("**Acceptance demo:**"));
    assert!(forge.labels().contains(&"feature".to_string()));
    assert!(line.contains(&format!("https://github.com/{REPO}/issues/")));
    assert!(is_refusal(
        &demo::seed_feature(&FakeForge::default(), REPO, 9).unwrap_err()
    ));
}

#[test]
fn sys34_seed_feature_refuses_when_an_open_issue_has_the_idea() {
    let idea = b42::seeds::feature_idea(1).unwrap();
    // Same title, no marker (filed by hand).
    let forge = FakeForge::default();
    forge
        .create_issue(REPO, &idea.title, "by hand", "feature")
        .unwrap();
    let err = demo::seed_feature(&forge, REPO, 1).unwrap_err();
    assert!(is_refusal(&err));
    assert!(err.to_string().contains("issue #1"), "{err}");
    assert!(err.to_string().contains("b42 demo reset"), "{err}");
    assert_eq!(forge.issues().len(), 1);
    // Different title, marker in the body (title edited).
    let forge = FakeForge::default();
    forge
        .create_issue(
            REPO,
            "Renamed",
            &format!("x\n{}", demo::seed_marker(1)),
            "feature",
        )
        .unwrap();
    assert!(is_refusal(
        &demo::seed_feature(&forge, REPO, 1).unwrap_err()
    ));
    // Another idea is not a duplicate.
    demo::seed_feature(&forge, REPO, 2).unwrap();
}

#[test]
fn sys34_seed_feature_twice_is_refused_and_files_again_after_the_issue_is_closed() {
    let forge = FakeForge::default();
    demo::seed_feature(&forge, REPO, 1).unwrap();
    assert!(forge.issues()[0].body.contains(&demo::seed_marker(1)));
    assert!(is_refusal(
        &demo::seed_feature(&forge, REPO, 1).unwrap_err()
    ));
    assert_eq!(forge.issues().len(), 1);
    forge.close_issue(REPO, 1, "done").unwrap();
    demo::seed_feature(&forge, REPO, 1).unwrap();
    assert_eq!(forge.issues().len(), 2);
}

#[tokio::test]
async fn sys34_seed_feature_refuses_when_the_database_holds_a_live_feature_for_the_idea() {
    let db = Db::new().await;
    db.populate().await;
    let title = b42::seeds::feature_idea(1).unwrap().title;
    demo::check_no_live_feature(&db.pool, REPO, 1)
        .await
        .unwrap();
    sqlx::query(
        "insert into features (repo_id, issue_number, title, state) \
         select id, 28, $2, 'planned' from repos where github = $1",
    )
    .bind(REPO)
    .bind(&title)
    .execute(&db.pool)
    .await
    .unwrap();
    let err = demo::check_no_live_feature(&db.pool, REPO, 1)
        .await
        .unwrap_err();
    assert!(is_refusal(&err));
    assert!(err.to_string().contains("#28"), "{err}");
    // Another idea, and another repo, are not affected.
    demo::check_no_live_feature(&db.pool, REPO, 2)
        .await
        .unwrap();
    demo::check_no_live_feature(&db.pool, "other/repo", 1)
        .await
        .unwrap();
    // A dropped feature is not a duplicate.
    sqlx::query("update features set state = 'dropped'")
        .execute(&db.pool)
        .await
        .unwrap();
    demo::check_no_live_feature(&db.pool, REPO, 1)
        .await
        .unwrap();
    db.drop().await;
}

#[test]
fn b5_idea_4_is_prepared_with_marker_and_refused_twice() {
    let idea = b42::seeds::feature_idea(4).unwrap();
    assert!(idea.title.starts_with("Payment terms"), "{}", idea.title);
    assert!(idea.body.contains("**Acceptance demo:**"));
    let forge = FakeForge::default();
    demo::seed_feature(&forge, REPO, 4).unwrap();
    assert!(forge.issues()[0].body.contains(&demo::seed_marker(4)));
    assert_eq!(forge.issues()[0].labels, ["feature"]);
    let err = demo::seed_feature(&forge, REPO, 4).unwrap_err();
    assert!(is_refusal(&err));
    assert!(err.to_string().contains("b42 demo reset"), "{err}");
    assert_eq!(forge.issues().len(), 1);
    assert!(is_refusal(
        &demo::seed_feature(&forge, REPO, 6).unwrap_err()
    ));
}

#[tokio::test]
async fn b5_reset_deletes_story_branches_and_closes_story_prs() {
    let fx = Fixture::new(true);
    fx.push_commit("story/7/a", "a.txt");
    fx.push_commit("story/7/b", "b.txt");
    fx.push_commit("story/7/c", "c.txt");
    fx.push_commit("feature/7", "d.txt");
    let forge = FakeForge::default();
    let pr_a = forge.add_pr();
    let pr_b = forge.add_pr();
    let db = Db::new().await;
    let line = demo::reset(&fx.remote(), &forge, &db.pool, REPO, true)
        .await
        .unwrap();
    assert_eq!(fx.bare(&["branch", "--format=%(refname:short)"]), "main");
    assert_eq!(fx.bare(&["rev-parse", "main"]), fx.baseline);
    assert!(line.contains("4 branches deleted"), "{line}");
    assert!(forge.open_prs().is_empty());
    assert_eq!(forge.closed_prs(), [pr_a, pr_b]);
    db.drop().await;
}

#[tokio::test]
async fn b5_reset_without_yes_leaves_story_branches_alone() {
    let fx = Fixture::new(true);
    fx.push_commit("story/7/a", "a.txt");
    let db = Db::new().await;
    let err = demo::reset(&fx.remote(), &FakeForge::default(), &db.pool, REPO, false)
        .await
        .unwrap_err();
    assert!(is_refusal(&err));
    assert!(
        fx.bare(&["branch", "--format=%(refname:short)"])
            .contains("story/7/a")
    );
    db.drop().await;
}

#[tokio::test]
async fn b5_reset_clears_story_rows_of_the_repo_only() {
    let fx = Fixture::new(true);
    let db = Db::new().await;
    db.populate().await;
    for (name, issue) in [(REPO, 7), ("other/repo", 8)] {
        sqlx::query(
            "insert into features (repo_id, issue_number, title) \
             select id, $2, 't' from repos where github = $1",
        )
        .bind(name)
        .bind(issue)
        .execute(&db.pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "insert into stories (feature_id, story_id, position, title, paths, spec) \
         select id, s, p, 't', '{x}', 's' \
         from features, (values ('a', 0), ('b', 1), ('c', 2)) as v(s, p)",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    assert_eq!(db.count("stories").await, 6);
    demo::reset(&fx.remote(), &FakeForge::default(), &db.pool, REPO, true)
        .await
        .unwrap();
    assert_eq!(db.count("stories").await, 3);
    let left: Vec<String> = sqlx::query_scalar(
        "select r.github from stories s join features f on f.id = s.feature_id \
         join repos r on r.id = f.repo_id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert!(left.iter().all(|g| g == "other/repo"));
    db.drop().await;
}

#[test]
fn b7_idea_5_is_prepared_with_three_parts_in_separate_modules() {
    let idea = b42::seeds::feature_idea(5).unwrap();
    assert!(
        idea.title.starts_with("Export an invoice"),
        "{}",
        idea.title
    );
    assert!(idea.body.contains("**Acceptance demo:**"));
    // Three parts that do not depend on each other, so Cut has no reason to chain them.
    for part in ["CSV", "Items: 3", "VAT rate"] {
        assert!(idea.body.contains(part), "{part}");
    }
    let forge = FakeForge::default();
    demo::seed_feature(&forge, REPO, 5).unwrap();
    assert!(forge.issues()[0].body.contains(&demo::seed_marker(5)));
    assert_eq!(forge.issues()[0].labels, ["feature"]);
    assert!(is_refusal(
        &demo::seed_feature(&forge, REPO, 6).unwrap_err()
    ));
}

/// A feature of `repo` with an Accept row, a story, a run and a bug with a run; returns the
/// feature id and the two run ids.
async fn feature_with_runs(db: &Db, repo: &str, issue: i32) -> (i64, i64, i64) {
    let feature: i64 = sqlx::query_scalar(
        "insert into features (repo_id, issue_number, title) \
         select id, $2, 't' from repos where github = $1 returning id",
    )
    .bind(repo)
    .bind(issue)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    // As the red path leaves it (G4 B3).
    sqlx::query(
        "insert into accepts (feature_id, state, red_rounds, bug_issues) \
         values ($1, 'fixing', 1, '{1}')",
    )
    .bind(feature)
    .execute(&db.pool)
    .await
    .unwrap();
    let run: i64 = sqlx::query_scalar(
        "insert into step_runs (feature_id, step, input_hash, status) \
         values ($1, 'accept', 'h', 'succeeded') returning id",
    )
    .bind(feature)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let bug_run: i64 = sqlx::query_scalar(
        "select s.id from step_runs s join bugs b on b.id = s.bug_id \
         join repos r on r.id = b.repo_id where r.github = $1",
    )
    .bind(repo)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    (feature, run, bug_run)
}

async fn answered_item(db: &Db, kind: &str, subject: &str) {
    sqlx::query(
        "insert into inbox_items (kind, subject, title, options, answer, answered_at) \
         values ($1, $2, 't', '{ok}', 'ok', now())",
    )
    .bind(kind)
    .bind(subject)
    .execute(&db.pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn g4_reset_removes_permission_items_and_answered_items_of_the_repo_only() {
    let fx = Fixture::new(true);
    let db = Db::new().await;
    db.populate().await;
    let (_, run, bug_run) = feature_with_runs(&db, REPO, 7).await;
    let (_, other_run, other_bug_run) = feature_with_runs(&db, "other/repo", 8).await;
    // Number 9 is a feature of both repos: its items cannot be told apart, so they stay.
    feature_with_runs_only(&db, 9).await;
    let kept = [
        ("permission", format!("run {other_run}")),
        ("permission", format!("run {other_bug_run}")),
        ("exception", "feature #8".to_string()),
        ("exception", "feature #8 story a".to_string()),
        ("exception", "bug #2".to_string()),
        ("exception", "feature #9".to_string()),
        ("exception", "feature #70".to_string()),
        ("question", "feature #7".to_string()),
    ];
    let gone = [
        ("permission", format!("run {run}")),
        ("permission", format!("run {bug_run}")),
        ("intent", "feature #7".to_string()),
        ("exception", "feature #7".to_string()),
        ("exception", "feature #7 story a".to_string()),
        ("exception", "feature #7 acceptance".to_string()),
        ("exception", "bug #1".to_string()),
    ];
    for (kind, subject) in kept.iter().chain(&gone) {
        answered_item(&db, kind, subject).await;
    }
    demo::reset(&fx.remote(), &FakeForge::default(), &db.pool, REPO, true)
        .await
        .unwrap();
    let mut left: Vec<(String, String)> = sqlx::query_as(
        "select kind, subject from inbox_items where answer is not null order by id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    left.sort();
    let mut want: Vec<(String, String)> = kept
        .iter()
        .map(|(k, s)| (k.to_string(), s.clone()))
        .collect();
    want.sort();
    assert_eq!(left, want);
    assert_eq!(db.count("accepts").await, 1, "the other repo's one");
    db.drop().await;
}

/// Feature `issue` in both repos.
async fn feature_with_runs_only(db: &Db, issue: i32) {
    sqlx::query(
        "insert into features (repo_id, issue_number, title) select id, $1, 't' from repos",
    )
    .bind(issue)
    .execute(&db.pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn g4_reset_removes_the_milestones_of_the_demo_repo_only() {
    let fx = Fixture::new(true);
    fx.push_commit("accept/7", "a.txt");
    fx.push_commit("story/7/a", "b.txt");
    let db = Db::new().await;
    db.populate().await;
    let (demo_a, ..) = feature_with_runs(&db, REPO, 7).await;
    let (other, ..) = feature_with_runs(&db, "other/repo", 8).await;
    let demo_b: i64 = sqlx::query_scalar(
        "insert into features (repo_id, issue_number, title) \
         select id, 10, 't' from repos where github = $1 returning id",
    )
    .bind(REPO)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let demo_c: i64 = sqlx::query_scalar(
        "insert into features (repo_id, issue_number, title) \
         select id, 11, 't' from repos where github = $1 returning id",
    )
    .bind(REPO)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    use b42_feature::milestone::create_with;
    create_with(&db.pool, "demo only", "d", &[demo_a, demo_b])
        .await
        .unwrap();
    create_with(&db.pool, "mixed", "d", &[demo_c, other])
        .await
        .unwrap();
    create_with(&db.pool, "empty", "d", &[]).await.unwrap();
    // What the monitor recorded, for both repos.
    sqlx::query("insert into monitor (repo_id) select id from repos")
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query(
        "insert into monitor_bugs (feature_id, issue_number, test) \
         select id, 90, 't' from features",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    demo::reset(&fx.remote(), &FakeForge::default(), &db.pool, REPO, true)
        .await
        .unwrap();
    let left: Vec<String> = sqlx::query_scalar("select name from milestones order by id")
        .fetch_all(&db.pool)
        .await
        .unwrap();
    assert_eq!(left, ["mixed", "empty"]);
    let in_mixed: Vec<i64> =
        sqlx::query_scalar("select id from features where milestone_id is not null")
            .fetch_all(&db.pool)
            .await
            .unwrap();
    assert_eq!(in_mixed, [other]);
    let monitored: Vec<String> =
        sqlx::query_scalar("select r.github from monitor m join repos r on r.id = m.repo_id")
            .fetch_all(&db.pool)
            .await
            .unwrap();
    assert_eq!(monitored, ["other/repo"]);
    assert_eq!(db.count("monitor_bugs").await, db.count("features").await);
    assert_eq!(fx.bare(&["branch", "--format=%(refname:short)"]), "main");
    db.drop().await;
}

#[tokio::test]
async fn g4_seed_milestone_puts_two_features_in_one_milestone_once() {
    let db = Db::new().await;
    db.populate().await;
    let forge = FakeForge::default();
    let out = demo::seed_milestone(&forge, &db.pool, REPO).await.unwrap();
    assert!(out.contains(demo::MILESTONE_NAME), "{out}");
    assert_eq!(forge.issues().len(), 2);
    let ms = b42_feature::milestone::list(&db.pool).await.unwrap();
    assert_eq!((ms.len(), ms[0].features), (1, 2));
    assert_eq!(db.count("features").await, 2);
    // The daemon's intake would find them known.
    let again = demo::seed_milestone(&forge, &db.pool, REPO)
        .await
        .unwrap_err();
    assert!(is_refusal(&again), "{again:#}");
    assert_eq!(forge.issues().len(), 2);
    assert!(is_refusal(
        &demo::seed_milestone(&forge, &db.pool, "no/repo")
            .await
            .unwrap_err()
    ));
    db.drop().await;
}

#[tokio::test]
async fn g4_break_needs_the_accepted_feature_and_notes_its_time() {
    let fx = Fixture::new(true);
    let db = Db::new().await;
    db.populate().await;
    demo::seed_milestone(&FakeForge::default(), &db.pool, REPO)
        .await
        .unwrap();
    let remote = fx.remote();
    let early = demo::seed_break(&remote, &db.pool, REPO, true)
        .await
        .unwrap_err();
    assert!(is_refusal(&early), "{early:#}");
    assert_eq!(fx.bare(&["rev-parse", "main"]), fx.baseline);
    sqlx::query("update features set state = 'accepted'")
        .execute(&db.pool)
        .await
        .unwrap();
    assert!(is_refusal(
        &demo::seed_break(&remote, &db.pool, REPO, false)
            .await
            .unwrap_err()
    ));
    demo::seed_break(&remote, &db.pool, REPO, true)
        .await
        .unwrap();
    assert_eq!(fx.bare(&["rev-parse", "main^"]), fx.baseline);
    assert_eq!(
        fx.bare(&["diff", "--name-only", "main^", "main"]),
        demo::BREAK_FILE
    );
    let noted: (String, String, String) =
        sqlx::query_as("select branch, state, merged_sha from queue_entries where pr_number = 0")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(
        noted,
        (
            demo::BREAK_BRANCH.into(),
            "merged".into(),
            fx.bare(&["rev-parse", "main"])
        )
    );
    assert!(is_refusal(
        &demo::seed_break(&remote, &db.pool, REPO, true)
            .await
            .unwrap_err()
    ));
    db.drop().await;
}
