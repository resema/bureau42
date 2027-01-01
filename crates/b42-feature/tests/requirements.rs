//! Feature #149, story requirements-pass: the requirements are copied into
//! Postgres and read with their status (arc42 06 and 08).

use anyhow::{Result, bail};
use async_trait::async_trait;
use b42_bug::ports::*;
use b42_feature::requirements::{self, Requirement, RequirementStory, Status};
use b42_feature::{State, store};
use b42_testdb::TestSchema;
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;

const SYS: &str = "docs/requirements/system.md";
const STR: &str = "docs/requirements/stakeholder.md";

// The documents of the default branch.

const MAIN_STR: &str = "# Stakeholder requirements

## Running

### StR-1 Know when it is stuck

The owner learns that it is stuck.
They need not look for it. (Issue #1.)

## Export

### StR-2 Export the data

The owner takes the data out. (Issue #2.)
";

const MAIN_SYS: &str = "# System requirements

### SYS-1 An old entry

THE SYSTEM SHALL do an old thing. (ADR-0020 decision 2.)

### SYS-2 Report a silent daemon

WHEN the daemon is silent,
THE SYSTEM SHALL say so. (StR-1. `ASSUMPTION`: after two minutes.)

## Export

### SYS-10 Export as CSV

THE SYSTEM SHALL export CSV. (StR-1.)
";

// The documents of the design branch of feature #7: what the default branch
// has, and its new entries.

const NEW_STR: &str = "
### StR-11 See the roadmap

The owner sees the roadmap. (Issue #7.)
";

const NEW_SYS: &str = "
### SYS-80 A row per milestone

THE SYSTEM SHALL show a row per milestone. (StR-11.)

### SYS-81 Cards

THE SYSTEM SHALL show cards. (StR-11.)
";

const FEATURE_MD: &str = "# Plan tab

Serves: StR-11, StR-1
Reuses: SYS-2, SYS-10

## Acceptance demo
";

fn branch_files() -> Vec<(&'static str, String)> {
    vec![
        (STR, format!("{MAIN_STR}{NEW_STR}")),
        (SYS, format!("{MAIN_SYS}{NEW_SYS}")),
        ("docs/features/7/feature.md", FEATURE_MD.to_owned()),
    ]
}

// A fake code host: the default branch and design pull requests.

#[derive(Default)]
struct Pr {
    issue: i32,
    head: String,
    files: HashMap<String, String>,
    merge: Option<String>,
}

#[derive(Default)]
struct HostState {
    head: String,
    main: HashMap<String, String>,
    prs: HashMap<i32, Pr>,
    /// Paths whose reads fail.
    broken: HashSet<String>,
    /// Every call for a head fails.
    no_heads: bool,
    /// (ref, path) of every file read.
    reads: Vec<(String, String)>,
}

#[derive(Default)]
struct Host(Mutex<HostState>);

impl Host {
    fn new() -> Host {
        let host = Host::default();
        host.push_main("main1", &[(STR, MAIN_STR), (SYS, MAIN_SYS)]);
        host
    }

    fn with<R>(&self, f: impl FnOnce(&mut HostState) -> R) -> R {
        f(&mut self.0.lock().unwrap())
    }

    /// Move the default branch to `head`, writing `files`.
    fn push_main(&self, head: &str, files: &[(&str, &str)]) {
        self.with(|s| {
            s.head = head.into();
            for (path, text) in files {
                s.main.insert((*path).into(), (*text).into());
            }
        });
    }

    /// Move the branch of pull request `pr` of issue `issue` to `head`.
    fn push_pr(&self, pr: i32, issue: i32, head: &str, files: &[(&str, String)]) {
        self.with(|s| {
            let p = s.prs.entry(pr).or_default();
            p.issue = issue;
            p.head = head.into();
            for (path, text) in files {
                p.files.insert((*path).into(), text.clone());
            }
        });
    }

    /// Merge the pull request: the default branch gets its files.
    fn merge(&self, pr: i32, head: &str) {
        self.with(|s| {
            s.head = head.into();
            let p = s.prs.get_mut(&pr).unwrap();
            p.merge = Some(head.into());
            let files = p.files.clone();
            s.main.extend(files);
        });
    }

    fn reads(&self) -> usize {
        self.with(|s| s.reads.len())
    }
}

#[async_trait]
impl CodeHost for Host {
    async fn read_file(
        &self,
        _repo: &RepoRef,
        git_ref: &str,
        path: &str,
    ) -> Result<Option<String>> {
        self.with(|s| {
            s.reads.push((git_ref.into(), path.into()));
            if s.broken.contains(path) {
                bail!("fake: GitHub is down");
            }
            let on_main = git_ref == "main"
                || git_ref == s.head
                || s.prs.values().any(|p| p.merge.as_deref() == Some(git_ref));
            if on_main {
                return Ok(s.main.get(path).cloned());
            }
            let branch = |p: &&Pr| p.head == git_ref || git_ref == format!("feature/{}", p.issue);
            match s.prs.values().find(branch) {
                Some(p) => Ok(p.files.get(path).or_else(|| s.main.get(path)).cloned()),
                None => bail!("fake: no ref {git_ref}"),
            }
        })
    }

    async fn main_head(&self, _repo: &RepoRef) -> Result<String> {
        self.with(|s| {
            if s.no_heads {
                bail!("fake: GitHub is down");
            }
            Ok(s.head.clone())
        })
    }

    async fn pr_head_sha(&self, _repo: &RepoRef, pr: i32) -> Result<String> {
        self.with(|s| {
            if s.no_heads {
                bail!("fake: GitHub is down");
            }
            match s.prs.get(&pr) {
                Some(p) => Ok(p.head.clone()),
                None => bail!("fake: no pull request {pr}"),
            }
        })
    }

    async fn pr_merge_sha(&self, _repo: &RepoRef, pr: i32) -> Result<Option<String>> {
        self.with(|s| match s.prs.get(&pr) {
            Some(p) => Ok(p.merge.clone()),
            None => bail!("fake: no pull request {pr}"),
        })
    }

    async fn list_dir(&self, _repo: &RepoRef, _git_ref: &str, _dir: &str) -> Result<Vec<String>> {
        unimplemented!()
    }

    async fn push_branch(
        &self,
        _repo: &RepoRef,
        _dir: &Path,
        _branch: &str,
        _force: bool,
    ) -> Result<String> {
        unimplemented!()
    }

    async fn pr_files(&self, _repo: &RepoRef, _pr: i32) -> Result<Vec<String>> {
        unimplemented!()
    }

    async fn ci_status(&self, _repo: &RepoRef, _sha: &str) -> Result<CiStatus> {
        unimplemented!()
    }

    async fn ci_tests(&self, _repo: &RepoRef, _sha: &str) -> Result<Result<Vec<TestCase>, String>> {
        unimplemented!()
    }

    async fn test_report(&self, _repo: &RepoRef, _sha: &str) -> Result<Report> {
        unimplemented!()
    }

    async fn parent_sha(&self, _repo: &RepoRef, _sha: &str) -> Result<String> {
        unimplemented!()
    }

    async fn open_pr(
        &self,
        _repo: &RepoRef,
        _branch: &str,
        _title: &str,
        _body: &str,
    ) -> Result<i32> {
        unimplemented!()
    }

    async fn edit_pr_body(&self, _repo: &RepoRef, _pr: i32, _body: &str) -> Result<()> {
        unimplemented!()
    }

    async fn branch_commits(&self, _repo: &RepoRef, _branch: &str) -> Result<Vec<BranchCommit>> {
        unimplemented!()
    }

    async fn main_ci_status(&self, _repo: &RepoRef, _sha: &str) -> Result<CiStatus> {
        unimplemented!()
    }
}

// The database.

/// A row of `requirements`: id, title, text, file and the StR a SYS names.
type Row = (String, String, String, String, Option<String>);

struct World {
    pool: PgPool,
    repo: RepoRef,
    host: Host,
    _schema: TestSchema,
}

async fn register(pool: &PgPool, name: &str) -> RepoRef {
    let github = format!("o/{name}");
    let id = sqlx::query_scalar("insert into repos (name, github) values ($1, $2) returning id")
        .bind(name)
        .bind(&github)
        .fetch_one(pool)
        .await
        .unwrap();
    RepoRef {
        id,
        name: name.into(),
        github,
        default_branch: "main".into(),
    }
}

impl World {
    async fn new() -> World {
        let schema = TestSchema::create("requirements").await;
        let pool = PgPoolOptions::new()
            .max_connections(4)
            .connect(&schema.url)
            .await
            .unwrap();
        b42_store::migrate(&pool).await.unwrap();
        let repo = register(&pool, "demo").await;
        World {
            pool,
            repo,
            host: Host::new(),
            _schema: schema,
        }
    }

    async fn pass(&self) {
        requirements::pass(&self.pool, &self.host, &self.repo)
            .await
            .unwrap();
    }

    /// A pass in which a read fails; whether it reports that is not fixed.
    async fn failing_pass(&self) {
        let _ = requirements::pass(&self.pool, &self.host, &self.repo).await;
    }

    async fn feature_of(&self, repo: i64, issue: i32, state: &str, pr: Option<i32>) -> i64 {
        sqlx::query_scalar(
            "insert into features (repo_id, issue_number, title, state, pr_number) \
             values ($1, $2, 't', $3, $4) returning id",
        )
        .bind(repo)
        .bind(issue)
        .bind(state)
        .bind(pr)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn feature(&self, issue: i32, state: &str, pr: Option<i32>) -> i64 {
        self.feature_of(self.repo.id, issue, state, pr).await
    }

    /// Reserve StR `str_first` and SYS `sys_first`, ten of each.
    async fn blocks(&self, feature: i64, str_first: i32, sys_first: i32) {
        for (kind, first) in [("StR", str_first), ("SYS", sys_first)] {
            sqlx::query(
                "insert into feature_ids (feature_id, kind, first, count) \
                 values ($1, $2, $3, 10)",
            )
            .bind(feature)
            .bind(kind)
            .bind(first)
            .execute(&self.pool)
            .await
            .unwrap();
        }
    }

    /// Feature #7 at `designed` with an unmerged design pull request (70).
    async fn designing(&self) -> i64 {
        let id = self.feature(7, "designed", Some(70)).await;
        self.blocks(id, 11, 80).await;
        self.host.push_pr(70, 7, "pr1", &branch_files());
        id
    }

    async fn story(&self, feature: i64, n: i32, slug: &str, state: &str, builds: &[&str]) {
        sqlx::query(
            "insert into stories (feature_id, story_id, position, title, paths, spec, state, \
             n, builds) values ($1, $2, $3, $2, '{src/**}', 'spec', $4, $3, $5)",
        )
        .bind(feature)
        .bind(slug)
        .bind(n)
        .bind(state)
        .bind(builds)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn story_state(&self, feature: i64, slug: &str, state: &str) {
        sqlx::query("update stories set state = $3 where feature_id = $1 and story_id = $2")
            .bind(feature)
            .bind(slug)
            .bind(state)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    async fn set_state(&self, feature: i64, state: &str, resume: Option<&str>) {
        sqlx::query("update features set state = $2, resume_state = $3 where id = $1")
            .bind(feature)
            .bind(state)
            .bind(resume)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    /// The rows of the default branch (`None`) or of a feature's branch.
    async fn rows(&self, feature: Option<i64>) -> Vec<Row> {
        sqlx::query_as(
            "select id, title, text, file, str_id from requirements \
             where repo_id = $1 and feature_id is not distinct from $2 order by id",
        )
        .bind(self.repo.id)
        .bind(feature)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn ids(&self, feature: Option<i64>) -> Vec<String> {
        self.rows(feature).await.into_iter().map(|r| r.0).collect()
    }

    async fn head(&self, feature: Option<i64>) -> Option<String> {
        sqlx::query_scalar(
            "select head from requirement_heads \
             where repo_id = $1 and feature_id is not distinct from $2",
        )
        .bind(self.repo.id)
        .bind(feature)
        .fetch_optional(&self.pool)
        .await
        .unwrap()
    }

    /// What a feature fulfils.
    async fn fulfils(&self, feature: i64) -> Vec<String> {
        sqlx::query_scalar(
            "select requirement_id from feature_requirements \
             where feature_id = $1 order by requirement_id",
        )
        .bind(feature)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn read(&self, id: &str) -> Requirement {
        requirements::read(&self.pool, self.repo.id, id)
            .await
            .unwrap()
            .unwrap_or_else(|| panic!("no requirement {id}"))
    }

    async fn status(&self, id: &str) -> Status {
        self.read(id).await.status
    }
}

const MAIN_IDS: [&str; 5] = ["StR-1", "StR-2", "SYS-1", "SYS-10", "SYS-2"];
const BRANCH_IDS: [&str; 8] = [
    "StR-1", "StR-11", "StR-2", "SYS-1", "SYS-10", "SYS-2", "SYS-80", "SYS-81",
];
const FULFILLED_BY_7: [&str; 6] = ["StR-1", "StR-11", "SYS-10", "SYS-2", "SYS-80", "SYS-81"];

fn sorted<const N: usize>(ids: [&str; N]) -> Vec<String> {
    let mut v: Vec<String> = ids.map(String::from).to_vec();
    v.sort_by_key(|s| s.to_lowercase());
    v
}

/// `ids` in the order Postgres gave, compared without regard to collation.
fn same(mut got: Vec<String>, want: Vec<String>) {
    got.sort_by_key(|s| s.to_lowercase());
    assert_eq!(got, want);
}

fn row(id: &str, title: &str, text: &str, file: &str, str_id: Option<&str>) -> Row {
    (
        id.into(),
        title.into(),
        text.into(),
        file.into(),
        str_id.map(String::from),
    )
}

fn story(feature: i32, n: i32, slug: &str, state: &str) -> RequirementStory {
    RequirementStory {
        feature,
        n,
        slug: slug.into(),
        state: state.into(),
    }
}

// The pass.

#[tokio::test]
async fn the_pass_copies_the_entries_of_the_default_branch() {
    let w = World::new().await;
    w.pass().await;

    let mut rows = w.rows(None).await;
    rows.sort_by_key(|r| r.0.to_lowercase());
    let mut want = vec![
        row(
            "StR-1",
            "Know when it is stuck",
            "The owner learns that it is stuck.\nThey need not look for it. (Issue #1.)",
            STR,
            None,
        ),
        row(
            "StR-2",
            "Export the data",
            "The owner takes the data out. (Issue #2.)",
            STR,
            None,
        ),
        row(
            "SYS-1",
            "An old entry",
            "THE SYSTEM SHALL do an old thing. (ADR-0020 decision 2.)",
            SYS,
            None,
        ),
        row(
            "SYS-2",
            "Report a silent daemon",
            "WHEN the daemon is silent,\nTHE SYSTEM SHALL say so. \
             (StR-1. `ASSUMPTION`: after two minutes.)",
            SYS,
            Some("StR-1"),
        ),
        row(
            "SYS-10",
            "Export as CSV",
            "THE SYSTEM SHALL export CSV. (StR-1.)",
            SYS,
            Some("StR-1"),
        ),
    ];
    want.sort_by_key(|r| r.0.to_lowercase());
    assert_eq!(rows, want);
    assert_eq!(w.head(None).await.as_deref(), Some("main1"));
}

#[tokio::test]
async fn nothing_is_read_while_no_head_moved() {
    let w = World::new().await;
    w.designing().await;
    w.pass().await;
    let reads = w.host.reads();
    assert!(reads > 0);
    w.pass().await;
    assert_eq!(w.host.reads(), reads);
}

#[tokio::test]
async fn a_moved_default_head_replaces_the_rows_of_the_default_branch() {
    let w = World::new().await;
    w.pass().await;
    w.host.push_main(
        "main2",
        &[(SYS, "### SYS-2 Renamed\n\nNew text. (StR-2.)\n")],
    );
    w.pass().await;

    same(w.ids(None).await, sorted(["StR-1", "StR-2", "SYS-2"]));
    let sys = w.read("SYS-2").await;
    assert_eq!(sys.title, "Renamed");
    assert_eq!(sys.text, "New text. (StR-2.)");
    assert_eq!(sys.links, ["StR-2"]);
    assert_eq!(w.head(None).await.as_deref(), Some("main2"));
}

#[tokio::test]
async fn an_unmerged_design_pull_request_gives_the_features_rows() {
    let w = World::new().await;
    let f = w.designing().await;
    w.pass().await;

    same(w.ids(Some(f)).await, sorted(BRANCH_IDS));
    same(w.ids(None).await, sorted(MAIN_IDS));
    assert_eq!(w.head(Some(f)).await.as_deref(), Some("pr1"));
}

#[tokio::test]
async fn a_moved_pull_request_head_replaces_the_features_rows_and_links() {
    let w = World::new().await;
    let f = w.designing().await;
    w.pass().await;
    w.host.push_pr(
        70,
        7,
        "pr2",
        &[
            (
                SYS,
                format!("{MAIN_SYS}\n### SYS-82 Other\n\nB. (StR-11.)\n"),
            ),
            (
                "docs/features/7/feature.md",
                "# Plan tab\n\nServes: StR-11\nReuses: SYS-10\n".to_owned(),
            ),
        ],
    );
    w.pass().await;

    same(
        w.ids(Some(f)).await,
        sorted([
            "StR-1", "StR-11", "StR-2", "SYS-1", "SYS-10", "SYS-2", "SYS-82",
        ]),
    );
    same(w.fulfils(f).await, sorted(["StR-11", "SYS-10", "SYS-82"]));
    assert_eq!(w.head(Some(f)).await.as_deref(), Some("pr2"));
}

#[tokio::test]
async fn a_feature_fulfils_what_it_serves_reuses_and_adds_in_its_block() {
    let w = World::new().await;
    let f = w.designing().await;
    // SYS-90 is outside the block; SYS-82 is reserved and not in the file.
    let outside = format!("{MAIN_SYS}{NEW_SYS}\n### SYS-90 Not its own\n\nC. (StR-2.)\n");
    w.host.push_pr(70, 7, "pr1", &[(SYS, outside)]);
    w.pass().await;

    same(w.fulfils(f).await, sorted(FULFILLED_BY_7));
}

#[tokio::test]
async fn branch_rows_go_after_the_merge_and_the_links_are_kept() {
    let w = World::new().await;
    let f = w.designing().await;
    w.pass().await;
    w.set_state(f, "planned", None).await;
    w.host.merge(70, "main2");
    w.pass().await;

    assert_eq!(w.ids(Some(f)).await, Vec::<String>::new());
    same(w.ids(None).await, sorted(BRANCH_IDS));
    same(w.fulfils(f).await, sorted(FULFILLED_BY_7));

    // feature.md of the default branch is read once.
    w.host.push_main(
        "main3",
        &[("docs/features/7/feature.md", "Serves: StR-2\n")],
    );
    w.pass().await;
    same(w.fulfils(f).await, sorted(FULFILLED_BY_7));
}

#[tokio::test]
async fn a_feature_merged_before_is_read_on_the_first_pass() {
    let w = World::new().await;
    let f = w.feature(7, "accepted", Some(70)).await;
    w.blocks(f, 11, 80).await;
    w.host.push_pr(70, 7, "pr1", &branch_files());
    w.host.merge(70, "main2");
    w.pass().await;

    same(w.fulfils(f).await, sorted(FULFILLED_BY_7));
    assert_eq!(w.ids(Some(f)).await, Vec::<String>::new());
    same(w.ids(None).await, sorted(BRANCH_IDS));
}

#[tokio::test]
async fn the_rows_of_a_dropped_feature_go() {
    let w = World::new().await;
    let f = w.designing().await;
    w.pass().await;
    assert!(!w.ids(Some(f)).await.is_empty());
    w.set_state(f, "dropped", None).await;
    w.pass().await;

    assert_eq!(w.ids(Some(f)).await, Vec::<String>::new());
    assert_eq!(w.fulfils(f).await, Vec::<String>::new());
    same(w.ids(None).await, sorted(MAIN_IDS));
}

#[tokio::test]
async fn a_failed_read_of_the_default_branch_keeps_rows_and_head() {
    let w = World::new().await;
    w.pass().await;
    let before = w.rows(None).await;
    w.host.push_main(
        "main2",
        &[
            (STR, "### StR-3 New\n\nA.\n"),
            (SYS, "### SYS-3 New\n\nB. (StR-3.)\n"),
        ],
    );
    for broken in [STR, SYS] {
        w.host
            .with(|s| s.broken = HashSet::from([broken.to_owned()]));
        w.failing_pass().await;
        assert_eq!(w.rows(None).await, before, "{broken}");
        assert_eq!(w.head(None).await.as_deref(), Some("main1"), "{broken}");
    }
    w.host.with(|s| s.broken.clear());
    w.pass().await;

    same(w.ids(None).await, sorted(["StR-3", "SYS-3"]));
    assert_eq!(w.head(None).await.as_deref(), Some("main2"));
}

#[tokio::test]
async fn a_failed_read_of_a_design_branch_keeps_its_rows_and_head() {
    let w = World::new().await;
    let f = w.designing().await;
    w.pass().await;
    let before = w.rows(Some(f)).await;
    w.host.push_pr(
        70,
        7,
        "pr2",
        &[(SYS, "### SYS-83 Later\n\nD. (StR-11.)\n".to_owned())],
    );
    w.host.with(|s| s.broken = HashSet::from([SYS.to_owned()]));
    w.failing_pass().await;

    assert_eq!(w.rows(Some(f)).await, before);
    same(w.fulfils(f).await, sorted(FULFILLED_BY_7));
    assert_eq!(w.head(Some(f)).await.as_deref(), Some("pr1"));

    w.host.with(|s| s.broken.clear());
    w.pass().await;
    assert!(w.ids(Some(f)).await.contains(&"SYS-83".to_owned()));
    assert_eq!(w.head(Some(f)).await.as_deref(), Some("pr2"));
}

#[tokio::test]
async fn a_failed_read_of_a_head_keeps_the_rows() {
    let w = World::new().await;
    let f = w.designing().await;
    w.pass().await;
    let (main, branch) = (w.rows(None).await, w.rows(Some(f)).await);
    w.host.with(|s| s.no_heads = true);
    w.failing_pass().await;

    assert_eq!(w.rows(None).await, main);
    assert_eq!(w.rows(Some(f)).await, branch);
    assert_eq!(w.head(None).await.as_deref(), Some("main1"));
    assert_eq!(w.head(Some(f)).await.as_deref(), Some("pr1"));
}

#[tokio::test]
async fn a_failed_read_of_a_merged_feature_md_is_tried_again() {
    let w = World::new().await;
    let f = w.feature(7, "planned", Some(70)).await;
    w.blocks(f, 11, 80).await;
    w.host.push_pr(70, 7, "pr1", &branch_files());
    w.host.merge(70, "main2");
    w.host
        .with(|s| s.broken = HashSet::from(["docs/features/7/feature.md".to_owned()]));
    w.failing_pass().await;
    w.host.with(|s| s.broken.clear());
    w.pass().await;

    same(w.fulfils(f).await, sorted(FULFILLED_BY_7));
}

#[tokio::test]
async fn a_pass_writes_the_rows_of_its_repository_only() {
    let w = World::new().await;
    let other = register(&w.pool, "other").await;
    w.pass().await;
    let others: i64 = sqlx::query_scalar("select count(*) from requirements where repo_id = $1")
        .bind(other.id)
        .fetch_one(&w.pool)
        .await
        .unwrap();
    assert_eq!(others, 0);
    assert_eq!(
        requirements::read(&w.pool, other.id, "SYS-2")
            .await
            .unwrap(),
        None
    );

    let host = Host::new();
    host.push_main("o1", &[(STR, ""), (SYS, "### SYS-2 Theirs\n\nT.\n")]);
    requirements::pass(&w.pool, &host, &other).await.unwrap();
    same(w.ids(None).await, sorted(MAIN_IDS));
    assert_eq!(w.read("SYS-2").await.title, "Report a silent daemon");
}

// The read.

#[tokio::test]
async fn a_requirement_is_read_with_text_links_stories_source_and_file() {
    let w = World::new().await;
    let f = w.feature(7, "building", None).await;
    w.blocks(f, 1, 2).await;
    w.story(f, 2, "toast", "building", &["SYS-2"]).await;
    w.story(f, 1, "heartbeat", "shipped", &["SYS-2"]).await;
    w.pass().await;

    let stories = vec![
        story(7, 1, "heartbeat", "shipped"),
        story(7, 2, "toast", "building"),
    ];
    let status = Status::NotYet {
        shipped: 1,
        stories: 2,
    };
    assert_eq!(
        w.read("SYS-2").await,
        Requirement {
            id: "SYS-2".into(),
            title: "Report a silent daemon".into(),
            text: "WHEN the daemon is silent,\nTHE SYSTEM SHALL say so. \
                   (StR-1. `ASSUMPTION`: after two minutes.)"
                .into(),
            links: vec!["StR-1".into()],
            stories: stories.clone(),
            feature: Some(7),
            file: SYS.into(),
            status,
        }
    );
    assert_eq!(
        w.read("StR-1").await,
        Requirement {
            id: "StR-1".into(),
            title: "Know when it is stuck".into(),
            text: "The owner learns that it is stuck.\nThey need not look for it. (Issue #1.)"
                .into(),
            links: vec!["SYS-2".into(), "SYS-10".into()],
            stories,
            feature: Some(7),
            file: STR.into(),
            status,
        }
    );
}

#[tokio::test]
async fn an_older_entry_that_names_none_has_no_link_and_no_feature() {
    let w = World::new().await;
    w.pass().await;

    let old = w.read("SYS-1").await;
    assert_eq!(old.links, Vec::<String>::new());
    assert_eq!(old.feature, None);
    assert_eq!(w.read("StR-2").await.links, Vec::<String>::new());
    assert_eq!(
        requirements::read(&w.pool, w.repo.id, "SYS-999")
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn before_the_merge_the_text_is_that_of_the_features_branch() {
    let w = World::new().await;
    w.designing().await;
    w.pass().await;

    let str11 = w.read("StR-11").await;
    assert_eq!(str11.title, "See the roadmap");
    assert_eq!(str11.text, "The owner sees the roadmap. (Issue #7.)");
    assert_eq!(str11.links, ["SYS-80", "SYS-81"]);
    assert_eq!(str11.feature, Some(7));
    assert_eq!(str11.file, STR);
    assert_eq!(w.read("SYS-80").await.links, ["StR-11"]);
}

#[tokio::test]
async fn the_entry_of_the_default_branch_wins() {
    let w = World::new().await;
    w.designing().await;
    let changed = MAIN_SYS.replace("Report a silent daemon", "Changed on the branch");
    w.host.push_pr(70, 7, "pr1", &[(SYS, changed)]);
    w.pass().await;

    assert_eq!(w.read("SYS-2").await.title, "Report a silent daemon");
}

// When a requirement is fulfilled.

#[tokio::test]
async fn it_is_fulfilled_when_every_story_that_builds_it_is_shipped_or_satisfied() {
    let w = World::new().await;
    let f = w.feature(7, "building", None).await;
    w.story(f, 1, "a", "shipped", &["SYS-2"]).await;
    w.story(f, 2, "b", "satisfied", &["SYS-2"]).await;
    w.story(f, 3, "c", "ready", &["SYS-2"]).await;
    w.pass().await;

    let status = w.status("SYS-2").await;
    assert_eq!(
        status,
        Status::NotYet {
            shipped: 2,
            stories: 3
        }
    );
    assert_eq!(status.to_string(), "2 of 3 stories shipped");

    w.story_state(f, "c", "shipped").await;
    for id in ["SYS-2", "StR-1"] {
        assert_eq!(w.status(id).await, Status::Fulfilled, "{id}");
    }
    assert_eq!(Status::Fulfilled.to_string(), "fulfilled");
}

#[tokio::test]
async fn a_requirements_window_reads_one_of_four_stories_shipped() {
    let w = World::new().await;
    let f = w.designing().await;
    w.set_state(f, "building", None).await;
    w.host.merge(70, "main2");
    w.story(f, 1, "rows", "shipped", &["SYS-80"]).await;
    w.story(f, 2, "cards", "building", &["SYS-81"]).await;
    w.story(f, 3, "scroll", "waiting", &["SYS-80", "SYS-81"])
        .await;
    w.story(f, 4, "look", "waiting", &["StR-11"]).await;
    w.pass().await;

    let str11 = w.read("StR-11").await;
    assert_eq!(str11.text, "The owner sees the roadmap. (Issue #7.)");
    assert_eq!(str11.status.to_string(), "1 of 4 stories shipped");
    assert_eq!(str11.links, ["SYS-80", "SYS-81"]);
    assert_eq!(
        str11.stories,
        [
            story(7, 1, "rows", "shipped"),
            story(7, 2, "cards", "building"),
            story(7, 3, "scroll", "waiting"),
            story(7, 4, "look", "waiting"),
        ]
    );
}

#[tokio::test]
async fn a_stakeholder_requirement_counts_the_stories_of_its_system_requirements() {
    let w = World::new().await;
    let a = w.feature(7, "accepted", None).await;
    let b = w.feature(8, "building", None).await;
    w.story(a, 1, "silent", "shipped", &["SYS-2", "SYS-10"])
        .await;
    w.story(b, 1, "named", "ready", &["StR-1"]).await;
    // SYS-1 names no StR.
    w.story(b, 2, "old", "ready", &["SYS-1"]).await;
    w.pass().await;

    let str1 = w.read("StR-1").await;
    assert_eq!(
        str1.stories,
        [
            story(7, 1, "silent", "shipped"),
            story(8, 1, "named", "ready"),
        ]
    );
    assert_eq!(
        str1.status,
        Status::NotYet {
            shipped: 1,
            stories: 2
        }
    );
    assert_eq!(w.status("SYS-10").await, Status::Fulfilled);
    assert_eq!(w.read("StR-2").await.stories, []);
}

#[tokio::test]
async fn stories_of_another_repository_do_not_count() {
    let w = World::new().await;
    let other = register(&w.pool, "other").await;
    let theirs = w.feature_of(other.id, 7, "accepted", None).await;
    w.story(theirs, 1, "theirs", "shipped", &["SYS-2", "StR-1"])
        .await;
    w.pass().await;

    for id in ["SYS-2", "StR-1"] {
        let r = w.read(id).await;
        assert_eq!(r.stories, [], "{id}");
        assert_eq!(r.status, Status::NoStoryYet, "{id}");
    }
}

/// Bug #408: SYS-2 and SYS-10 are older entries, in no reserved block and built
/// by no story. The accepted feature #7 reuses them.
#[tokio::test]
async fn bug408_an_older_requirement_an_accepted_feature_reuses_is_fulfilled() {
    let w = World::new().await;
    let f = w.feature(7, "accepted", Some(70)).await;
    w.blocks(f, 11, 80).await;
    w.host.push_pr(70, 7, "pr1", &branch_files());
    w.host.merge(70, "main2");
    w.pass().await;

    for id in ["SYS-2", "SYS-10"] {
        let r = w.read(id).await;
        assert_eq!(r.stories, [], "{id}");
        assert_eq!(r.feature, None, "{id}");
        assert_eq!(r.status, Status::Fulfilled, "{id}");
    }
}

/// Feature #7 with SYS-2 and StR-1 in its blocks and no story, after a pass.
async fn without_a_story() -> (World, i64) {
    let w = World::new().await;
    let f = w.feature(7, "idea", None).await;
    w.blocks(f, 1, 2).await;
    w.pass().await;
    (w, f)
}

async fn both_read(w: &World, want: Status, when: &str) {
    for id in ["SYS-2", "StR-1"] {
        assert_eq!(w.status(id).await, want, "{id} {when}");
    }
}

#[tokio::test]
async fn without_a_story_it_is_proposed_in_each_state_before_cut_ok() {
    let (w, f) = without_a_story().await;
    for state in ["idea", "shaped", "intent-ok", "designed", "cut"] {
        w.set_state(f, state, None).await;
        both_read(&w, Status::Proposed, state).await;
    }
    assert_eq!(Status::Proposed.to_string(), "proposed");
}

#[tokio::test]
async fn without_a_story_it_is_proposed_after_a_send_back() {
    let (w, f) = without_a_story().await;
    for (from, to) in [
        ("shaped", State::Idea),
        ("cut", State::Designed),
        ("cut", State::IntentOk),
        ("cut-ok", State::Designed),
    ] {
        w.set_state(f, from, None).await;
        let mut feature = store::get(&w.pool, f).await.unwrap().unwrap();
        feature.transition(to).unwrap();
        store::save(&w.pool, &feature).await.unwrap();
        both_read(&w, Status::Proposed, from).await;
    }
}

#[tokio::test]
async fn without_a_story_it_is_proposed_in_an_exception_raised_before_t2() {
    let (w, f) = without_a_story().await;
    for resume in ["idea", "shaped", "intent-ok", "designed", "cut"] {
        w.set_state(f, "exception", Some(resume)).await;
        both_read(&w, Status::Proposed, resume).await;
    }
}

#[tokio::test]
async fn without_a_story_it_reads_no_story_yet_from_cut_ok_on() {
    let (w, f) = without_a_story().await;
    for state in ["cut-ok", "planned", "building", "built", "accepted"] {
        w.set_state(f, state, None).await;
        both_read(&w, Status::NoStoryYet, state).await;
    }
    for resume in ["cut-ok", "planned", "building"] {
        w.set_state(f, "exception", Some(resume)).await;
        both_read(&w, Status::NoStoryYet, resume).await;
    }
    assert_eq!(Status::NoStoryYet.to_string(), "no story yet");
}

#[tokio::test]
async fn an_entry_that_names_no_feature_reads_no_story_yet() {
    let w = World::new().await;
    let f = w.feature(7, "idea", None).await;
    w.blocks(f, 11, 80).await;
    w.pass().await;

    both_read(&w, Status::NoStoryYet, "without a block").await;
}
