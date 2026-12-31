//! F179 story `decide-run`: the live ports of the pass, with a fake runtime and a fake GitHub.

mod common;

use b42_agent_claude::ClaudeAgent;
use b42_auto::classify::{Class, Thing, classify};
use b42_auto::decide::{Decider, Diff, GitHub, Outcome, Request, RunningBuild};
use b42_auto::rules::{Change, ChangedFile, Changes};
use b42_auto::switch;
use b42_runner::ContainerSpec;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_wire::auto::{DecidingRun, LiveGitHub, pass};
use b42_wire::gh::Gh;
use base64::Engine;
use common::{TestDb, git, remote_and_clone, tmp};
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const PROPOSAL: &str = concat!(
    r#"{"answer":"approve","why":"small and tested","note":"","unsure":"no","#,
    r#""not_undoable":"no","data_loss":"none","changes_adr_or_str":"no","#,
    r#""undo":"revert the merge"}"#
);
const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const MOVED: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const SQL: &str = "create table marker_table (id bigint);\n";
const HOUR: Duration = Duration::from_secs(3600);

// ---- the fake runtime ----

/// The first output line of a run that kept the restriction.
fn init_line() -> String {
    json!({
        "type": "system",
        "subtype": "init",
        "cwd": "/work",
        "session_id": "s1",
        "tools": ["Read", "Glob", "Grep", "Write"],
        "mcp_servers": [],
        "model": "claude-sonnet-5-6",
        "permissionMode": "default",
    })
    .to_string()
}

fn write_proposal(c: &ContainerSpec, proposal: &str) {
    let dir = c.work_dir.join(".b42");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("decide.json"), proposal).unwrap();
}

/// A runtime whose agent writes `proposal`.
fn runtime(proposal: &str) -> FakeRuntime {
    let mut lines = vec![init_line()];
    lines.extend(
        include_str!("../../b42-runner/tests/fixtures/spike_usage.stream.jsonl")
            .lines()
            .map(str::to_owned),
    );
    let mut rt = FakeRuntime::with_lines(lines);
    let proposal = proposal.to_owned();
    rt.on_start = Some(Arc::new(move |c: &ContainerSpec| {
        write_proposal(c, &proposal)
    }));
    rt
}

// ---- the fake GitHub ----

const GH: &str = r#"#!/bin/sh
D='@DIR@'
p=
for a; do case "$a" in repos/*) p=$a ;; esac; done
echo "$p" >> "$D/calls.log"
n=$(echo "$p" | sed -n 's/.*[?&]page=\([0-9]*\).*/\1/p')
n=${n:-1}
case "$p" in
  repos/o/r/pulls/7/files*)
    if [ "$n" -le "$(cat "$D/pages")" ]; then cat "$D/files.json"; else echo '[]'; fi ;;
  repos/o/r/pulls/7|repos/o/r/pulls/7\?*)
    if [ -f "$D/pull-next.json" ] && [ -f "$D/seen" ]; then cat "$D/pull-next.json"
    else touch "$D/seen"; cat "$D/pull.json"; fi ;;
  repos/o/r/compare/*)
    if [ "$n" -gt 1 ]; then echo '{"files":[],"commits":[]}'; exit 0; fi
    case "$p" in
      *@HEAD@*) cat "$D/compare.json" ;;
      *) if [ -f "$D/compare-next.json" ]; then cat "$D/compare-next.json"
         else cat "$D/compare.json"; fi ;;
    esac ;;
  repos/o/r/contents/*|repos/o/r/git/blobs/*) cat "$D/contents.json" ;;
  *) echo "gh: Not Found (HTTP 404)" >&2; exit 1 ;;
esac
"#;

struct Hub {
    dir: PathBuf,
}

impl Hub {
    /// Pull request 7 of `o/r` from `branch`, with `files`.
    fn new(branch: &str, files: &[Value]) -> Hub {
        let hub = Hub { dir: tmp("hub") };
        hub.put("pull.json", &pull_json(HEAD, branch, files.len()));
        hub.put("files.json", &json!(files));
        hub.put("compare.json", &compare_json(HEAD, files));
        hub.put(
            "contents.json",
            &json!({
                "type": "file",
                "encoding": "base64",
                "sha": "blob-contents",
                "content": base64::engine::general_purpose::STANDARD.encode(SQL),
            }),
        );
        std::fs::write(hub.dir.join("pages"), "1").unwrap();
        let bin = hub.dir.join("gh");
        let script = GH
            .replace("@DIR@", &hub.dir.display().to_string())
            .replace("@HEAD@", HEAD);
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        hub
    }

    fn put(&self, name: &str, value: &Value) {
        std::fs::write(self.dir.join(name), value.to_string()).unwrap();
    }

    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn live(&self, db: &TestDb, self_repo: &str) -> LiveGitHub {
        LiveGitHub {
            pool: db.pool.clone(),
            gh: Gh::with_bin(self.dir.join("gh").display().to_string()),
            self_repo: Some(self_repo.into()),
        }
    }
}

fn pull_json(head: &str, branch: &str, changed: usize) -> Value {
    json!({
        "number": 7,
        "state": "open",
        "changed_files": changed,
        "head": {"sha": head, "ref": branch, "repo": {"full_name": "o/r"}},
        "base": {"sha": "cccccccccccccccccccccccccccccccccccccccc", "ref": "main",
                 "repo": {"full_name": "o/r"}},
    })
}

fn compare_json(head: &str, files: &[Value]) -> Value {
    json!({
        "status": "ahead",
        "ahead_by": 1,
        "total_commits": 1,
        "commits": [{"sha": head}],
        "files": files,
    })
}

fn entry(path: &str, status: &str, sha: &str) -> Value {
    json!({
        "filename": path,
        "status": status,
        "sha": sha,
        "changes": 2,
        "additions": 1,
        "deletions": 1,
        "patch": format!("@@ -1 +1 @@\n-old of {path}\n+new of {path}"),
    })
}

fn harmless() -> Vec<Value> {
    vec![entry(
        "crates/b42-board/src/render.rs",
        "modified",
        "blob-render",
    )]
}

// ---- the world ----

struct World {
    db: TestDb,
    repo: i64,
    git_base: String,
    runs: PathBuf,
}

/// The repository `o/r` with a default branch and the branch `feature/5` of its pull request.
async fn world() -> World {
    let db = TestDb::migrated().await;
    b42_testdb::seed_usage_reading(&db.pool, 10.0).await;
    let repo = db.repo("demo", "o/r").await;
    let root = tmp("decide");
    let (git_base, bare, clone) = remote_and_clone(&root);
    git(&clone, &["checkout", "-b", "feature/5"]);
    std::fs::write(clone.join("pr-only.txt"), "from the pull request\n").unwrap();
    git(&clone, &["add", "."]);
    git(&clone, &["commit", "-m", "the pull request"]);
    git(&clone, &["push", &bare.display().to_string(), "feature/5"]);
    World {
        db,
        repo,
        git_base,
        runs: root.join("runs"),
    }
}

impl World {
    fn deciding(&self, runtime: FakeRuntime) -> DecidingRun<FakeRuntime, FakeToken> {
        DecidingRun {
            pool: self.db.pool.clone(),
            runtime,
            tokens: FakeToken("sk-ant-oat01-FAKE-TOKEN-VALUE".into()),
            agent: Arc::new(ClaudeAgent),
            image: "b42-agent:test".into(),
            runs_dir: self.runs.clone(),
            git_base: self.git_base.clone(),
            timeout: Duration::from_secs(90),
            self_repo: Some("o/r".into()),
        }
    }

    async fn item(&self, kind: &str, options: &[&str], body: &str) -> i64 {
        sqlx::query_scalar(
            "insert into inbox_items (kind, subject, title, body, options, repo_id) \
             values ($1, 'feature #5', 'ITEM-TITLE-MARKER', $2, $3, $4) returning id",
        )
        .bind(kind)
        .bind(body)
        .bind(options.iter().map(|o| o.to_string()).collect::<Vec<_>>())
        .bind(self.repo)
        .fetch_one(&self.db.pool)
        .await
        .unwrap()
    }

    /// An `intent` item of a feature with pull request 7: the item and the feature.
    async fn intent(&self) -> (i64, i64) {
        let item = self
            .item(
                "intent",
                &["approve", "send back", "drop"],
                "ITEM-BODY-MARKER",
            )
            .await;
        let feature = sqlx::query_scalar(
            "insert into features (repo_id, issue_number, title, state, pr_number, inbox_item_id) \
             values ($1, 5, 'f', 'building', 7, $2) returning id",
        )
        .bind(self.repo)
        .bind(item)
        .fetch_one(&self.db.pool)
        .await
        .unwrap();
        (item, feature)
    }

    /// An open question of pull request 7 that the merge queue never saw.
    async fn question(&self) -> i64 {
        let item = self.item("decision", &["A", "B"], "Which one?").await;
        sqlx::query(
            "insert into decision_items (inbox_item_id, repo_id, pr_number, path, q_id, \
             open_count, total_count) values ($1, $2, 7, 'docs/notes.md', 'Q1', 1, 1)",
        )
        .bind(item)
        .bind(self.repo)
        .execute(&self.db.pool)
        .await
        .unwrap();
        item
    }

    async fn request(&self, item: i64, diff: Option<Diff>) -> Request {
        let classified = match classify(&self.db.pool, item).await.unwrap() {
            Class::Case(c) => c,
            Class::Waits(why) => panic!("{why}"),
        };
        let item = b42_inbox::store::list(&self.db.pool, false)
            .await
            .unwrap()
            .into_iter()
            .find(|i| i.id == item)
            .unwrap();
        Request {
            item,
            classified,
            diff,
        }
    }

    /// The answer of an item and who gave it.
    async fn answer(&self, item: i64) -> (Option<String>, String) {
        sqlx::query_as("select answer, answered_by from inbox_items where id = $1")
            .bind(item)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    async fn count(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sql)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }
}

struct NoBuild;

impl RunningBuild for NoBuild {
    fn running(&self) -> Option<String> {
        None
    }
}

fn migration_diff() -> Diff {
    Diff {
        changes: Changes {
            files: vec![ChangedFile {
                path: "crates/b42-store/migrations/0099_marker.sql".into(),
                previous: None,
                change: Change::Added,
                content: Some(SQL.into()),
            }],
            complete: true,
        },
        text: "DIFF-TEXT-MARKER\n".into(),
        blobs: vec![(
            "crates/b42-store/migrations/0099_marker.sql".into(),
            Some("blob-marker".into()),
        )],
    }
}

/// The names and texts of the files of a directory.
fn files_of(dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.is_dir() {
            out.extend(files_of(&path));
        } else {
            out.push((
                path.display().to_string(),
                std::fs::read_to_string(&path).unwrap(),
            ));
        }
    }
    out
}

// ---- the deciding run ----

#[tokio::test]
async fn the_deciding_run_gets_a_clone_of_the_default_branch_and_the_pack_to_judge() {
    let w = world().await;
    let (item, _) = w.intent().await;
    let request = w.request(item, Some(migration_diff())).await;

    let mut rt = runtime(PROPOSAL);
    type Seen = (Vec<(String, String)>, bool, bool);
    let seen: Arc<Mutex<Option<Seen>>> = Arc::default();
    let into = seen.clone();
    rt.on_start = Some(Arc::new(move |c: &ContainerSpec| {
        *into.lock().unwrap() = Some((
            files_of(&c.context_dir),
            c.work_dir.join("a.txt").exists(),
            c.work_dir.join("pr-only.txt").exists(),
        ));
        write_proposal(c, PROPOSAL);
    }));
    let run = w.deciding(rt);
    run.decide(&request).await.unwrap();

    let (files, default_branch, pull_request) = seen.lock().unwrap().take().unwrap();
    assert!(default_branch, "a clone of the default branch");
    assert!(!pull_request, "never of the pull request");
    for marker in [
        "ITEM-TITLE-MARKER",
        "ITEM-BODY-MARKER",
        "DIFF-TEXT-MARKER",
        "create table marker_table",
    ] {
        let holding: Vec<_> = files.iter().filter(|f| f.1.contains(marker)).collect();
        assert!(
            !holding.is_empty(),
            "no context file holds {marker}: {files:?}"
        );
        for (name, text) in holding {
            assert!(
                text.to_lowercase().contains("material to judge"),
                "{name} is not marked as material to judge: {text}"
            );
        }
    }
    let command = run.runtime.specs.lock().unwrap()[0].command.join("\n");
    assert!(command.contains("changes_adr_or_str"), "{command}");
}

#[tokio::test]
async fn the_deciding_run_gives_the_proposal_it_wrote_and_its_run() {
    let w = world().await;
    let (item, _) = w.intent().await;
    let request = w.request(item, Some(migration_diff())).await;

    let outcome = w
        .deciding(runtime(PROPOSAL))
        .decide(&request)
        .await
        .unwrap();

    let Outcome::Proposal { text, run } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(text, PROPOSAL);
    let id = w
        .count("select id from step_runs where step = 'decide' and status = 'succeeded'")
        .await;
    assert_eq!(run, Some(id));
}

#[tokio::test]
async fn a_deciding_run_the_usage_guard_refuses_is_refused() {
    let w = world().await;
    let (item, _) = w.intent().await;
    let request = w.request(item, Some(migration_diff())).await;
    b42_testdb::seed_usage_reading(&w.db.pool, 99.0).await;

    let run = w.deciding(runtime(PROPOSAL));
    let outcome = run.decide(&request).await.unwrap();

    assert!(matches!(outcome, Outcome::Refused(_)), "{outcome:?}");
    assert_eq!(run.runtime.starts(), 0);
}

#[tokio::test]
async fn a_deciding_run_has_90_seconds() {
    let db = TestDb::migrated().await;
    let agents = b42_agents::Registry::from_env().unwrap();

    let run = DecidingRun::from_env(db.pool.clone(), &agents).unwrap();

    assert_eq!(run.timeout, Duration::from_secs(90));
}

#[test]
fn the_decide_playbook_names_every_field_and_is_listed() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../playbooks");
    let text = std::fs::read_to_string(dir.join("decide.md")).expect("playbooks/decide.md");
    let prompt = b42_bug::playbook::section(&text, "prompt").unwrap();
    for field in [
        ".b42/decide.json",
        "answer",
        "why",
        "note",
        "unsure",
        "not_undoable",
        "data_loss",
        "changes_adr_or_str",
        "undo",
        "cannot",
        "material to judge",
    ] {
        assert!(prompt.contains(field), "{field} is missing: {prompt}");
    }
    let readme = std::fs::read_to_string(dir.join("README.md")).unwrap();
    assert!(readme.contains("`decide.md`"), "{readme}");
}

// ---- one pass with the live ports ----

#[tokio::test]
async fn a_pass_with_the_live_ports_answers_an_item_from_the_runs_proposal() {
    let w = world().await;
    let (item, _) = w.intent().await;
    switch::on(&w.db.pool, Some(HOUR)).await.unwrap();
    let hub = Hub::new("feature/5", &harmless());

    let run = w.deciding(runtime(PROPOSAL));
    pass(&run, &hub.live(&w.db, "o/r"), &NoBuild).await.unwrap();

    assert_eq!(
        w.answer(item).await,
        (Some("approve".into()), "bureau42".into())
    );
    let (head, run_id): (Option<String>, Option<i64>) =
        sqlx::query_as("select head, run_id from auto_decisions where item_id = $1")
            .bind(item)
            .fetch_one(&w.db.pool)
            .await
            .unwrap();
    assert_eq!(head.as_deref(), Some(HEAD));
    let id = w
        .count("select id from step_runs where step = 'decide'")
        .await;
    assert_eq!(run_id, Some(id));
}

#[tokio::test]
async fn a_deciding_run_that_times_out_leaves_the_item() {
    let w = world().await;
    let (item, _) = w.intent().await;
    switch::on(&w.db.pool, Some(HOUR)).await.unwrap();
    let hub = Hub::new("feature/5", &harmless());
    let mut rt = runtime(PROPOSAL);
    rt.lines = vec![init_line()];
    rt.hang = true;
    let mut run = w.deciding(rt);
    run.timeout = Duration::from_secs(1);

    let github = hub.live(&w.db, "o/r");
    tokio::time::timeout(Duration::from_secs(60), pass(&run, &github, &NoBuild))
        .await
        .expect("the run ends at its timeout")
        .unwrap();

    assert_eq!(w.answer(item).await.0, None);
    assert_eq!(w.count("select count(*) from auto_left").await, 1);
    assert_eq!(w.count("select count(*) from auto_decisions").await, 0);
    assert_eq!(
        w.count(
            "select count(*) from step_runs where step = 'decide' and exit_reason = 'timeout' \
             and status = 'failed'"
        )
        .await,
        1
    );
}

/// One pass over an open question of a pull request on `branch`.
async fn question_on(branch: &str) -> (World, i64) {
    let w = world().await;
    let item = w.question().await;
    switch::on(&w.db.pool, Some(HOUR)).await.unwrap();
    let hub = Hub::new(branch, &harmless());
    let run = w.deciding(runtime(&PROPOSAL.replace("approve", "A")));
    pass(&run, &hub.live(&w.db, "o/r"), &NoBuild).await.unwrap();
    (w, item)
}

async fn assert_left_to_the_owner(branch: &str) {
    let (w, item) = question_on(branch).await;
    assert_eq!(w.answer(item).await.0, None);
    assert_eq!(w.count("select count(*) from auto_left").await, 1);
    assert_eq!(w.count("select count(*) from auto_decisions").await, 0);
}

#[tokio::test]
async fn a_question_of_an_undo_branch_never_queued_is_left_to_the_owner() {
    assert_left_to_the_owner("undo/3").await;
}

#[tokio::test]
async fn a_question_of_a_keep_branch_never_queued_is_left_to_the_owner() {
    assert_left_to_the_owner("keep/3").await;
}

#[tokio::test]
async fn a_question_of_another_branch_is_answered() {
    let (w, item) = question_on("decision/undo-later").await;
    assert_eq!(w.answer(item).await, (Some("A".into()), "bureau42".into()));
}

// ---- GitHub's files and diffs ----

fn four_files() -> Vec<Value> {
    let mut renamed = entry("crates/b42-board/src/new.rs", "renamed", "blob-new");
    renamed["previous_filename"] = json!("crates/b42-board/src/old.rs");
    vec![
        entry("crates/b42-board/src/render.rs", "modified", "blob-render"),
        entry(
            "crates/b42-store/migrations/0099_marker.sql",
            "added",
            "blob-marker",
        ),
        entry("crates/b42-board/src/gone.rs", "removed", "blob-gone"),
        renamed,
    ]
}

fn assert_four_files(diff: &Diff) {
    assert!(diff.changes.complete);
    let file = |path: &str| {
        diff.changes
            .files
            .iter()
            .find(|f| f.path == path)
            .unwrap_or_else(|| panic!("{path} is missing: {:?}", diff.changes.files))
    };
    assert_eq!(diff.changes.files.len(), 4);
    assert_eq!(
        file("crates/b42-board/src/render.rs").change,
        Change::Modified
    );
    let migration = file("crates/b42-store/migrations/0099_marker.sql");
    assert_eq!(migration.change, Change::Added);
    assert_eq!(migration.content.as_deref(), Some(SQL));
    assert_eq!(file("crates/b42-board/src/gone.rs").change, Change::Removed);
    let renamed = file("crates/b42-board/src/new.rs");
    assert_eq!(renamed.change, Change::Renamed);
    assert_eq!(
        renamed.previous.as_deref(),
        Some("crates/b42-board/src/old.rs")
    );
    for f in &diff.changes.files {
        assert!(diff.text.contains(&f.path), "{}: {}", f.path, diff.text);
        assert!(
            diff.text.contains(&format!("+new of {}", f.path)),
            "{}",
            diff.text
        );
    }
    let mut blobs = diff.blobs.clone();
    blobs.sort();
    let blob = |p: &str, s: Option<&str>| (p.to_owned(), s.map(str::to_owned));
    assert_eq!(
        blobs,
        [
            blob("crates/b42-board/src/gone.rs", None),
            blob("crates/b42-board/src/new.rs", Some("blob-new")),
            blob("crates/b42-board/src/old.rs", None),
            blob("crates/b42-board/src/render.rs", Some("blob-render")),
            blob(
                "crates/b42-store/migrations/0099_marker.sql",
                Some("blob-marker")
            ),
        ]
    );
}

#[tokio::test]
async fn the_pull_request_is_read_with_its_complete_file_list() {
    let w = world().await;
    let (item, feature) = w.intent().await;
    let hub = Hub::new("feature/5", &four_files());

    let pull = hub
        .live(&w.db, "o/r")
        .pull(item, &Thing::Feature(feature))
        .await
        .unwrap();

    assert_eq!(pull.head, HEAD);
    assert!(pull.own_repository);
    assert_four_files(&pull.diff);
    for call in hub.calls().iter().filter(|c| c.contains("/contents/")) {
        assert!(
            call.contains(&format!("ref={HEAD}")),
            "not at the head: {call}"
        );
    }
}

#[tokio::test]
async fn a_pull_request_of_another_repository_is_not_bureau42s_own() {
    let w = world().await;
    let (item, feature) = w.intent().await;
    let hub = Hub::new("feature/5", &harmless());

    let pull = hub
        .live(&w.db, "o/bureau42")
        .pull(item, &Thing::Feature(feature))
        .await
        .unwrap();

    assert!(!pull.own_repository);
}

#[tokio::test]
async fn the_head_of_the_pull_request_is_read_anew() {
    let w = world().await;
    let (item, feature) = w.intent().await;
    let hub = Hub::new("feature/5", &harmless());
    hub.put("pull-next.json", &pull_json(MOVED, "feature/5", 1));
    let github = hub.live(&w.db, "o/r");
    let about = Thing::Feature(feature);

    assert_eq!(github.head(item, &about).await.unwrap(), HEAD);
    assert_eq!(github.head(item, &about).await.unwrap(), MOVED);
}

#[tokio::test]
async fn changes_and_blobs_are_pinned_to_one_head_when_the_branch_moves() {
    let w = world().await;
    let (item, feature) = w.intent().await;
    let before = [entry("crates/x/src/before.rs", "modified", "blob-before")];
    let after = [entry("crates/x/src/after.rs", "modified", "blob-after")];
    let hub = Hub::new("feature/5", &before);
    hub.put("files.json", &json!(after));
    hub.put("pull-next.json", &pull_json(MOVED, "feature/5", 1));
    hub.put("compare-next.json", &compare_json(MOVED, &after));

    let read = hub
        .live(&w.db, "o/r")
        .pull(item, &Thing::Feature(feature))
        .await;

    // It may give up, or say the list is not to be relied on; never mix two heads.
    let Ok(pull) = read else { return };
    if !pull.diff.changes.complete {
        return;
    }
    let (path, blob) = match pull.head.as_str() {
        HEAD => ("crates/x/src/before.rs", "blob-before"),
        _ => ("crates/x/src/after.rs", "blob-after"),
    };
    assert_eq!(pull.diff.blobs, [(path.to_owned(), Some(blob.to_owned()))]);
    let paths: Vec<_> = pull
        .diff
        .changes
        .files
        .iter()
        .map(|f| f.path.as_str())
        .collect();
    assert_eq!(paths, [path]);
    assert!(pull.diff.text.contains(&format!("+new of {path}")));
}

/// A modified file whose patch GitHub left out.
fn without_patch() -> Vec<Value> {
    let mut file = entry("crates/x/src/large.rs", "modified", "blob-large");
    file.as_object_mut().unwrap().remove("patch");
    vec![file]
}

/// `n` changed files.
fn many(n: usize) -> Vec<Value> {
    (0..n)
        .map(|i| entry(&format!("crates/x/src/f{i}.rs"), "modified", "blob"))
        .collect()
}

#[tokio::test]
async fn a_pull_request_with_an_omitted_patch_is_reported_as_cut() {
    let w = world().await;
    let (item, feature) = w.intent().await;
    let hub = Hub::new("feature/5", &without_patch());

    let pull = hub
        .live(&w.db, "o/r")
        .pull(item, &Thing::Feature(feature))
        .await
        .unwrap();

    assert!(!pull.diff.changes.complete);
}

#[tokio::test]
async fn a_pull_request_with_more_files_than_are_listed_is_reported_as_cut() {
    let w = world().await;
    let (item, feature) = w.intent().await;
    // GitHub lists at most 3000 files of a pull request, and 300 of a comparison.
    let hub = Hub::new("feature/5", &many(100));
    std::fs::write(hub.dir.join("pages"), "30").unwrap();
    hub.put("pull.json", &pull_json(HEAD, "feature/5", 3500));
    hub.put("compare.json", &compare_json(HEAD, &many(300)));

    let pull = hub
        .live(&w.db, "o/r")
        .pull(item, &Thing::Feature(feature))
        .await
        .unwrap();

    assert!(!pull.diff.changes.complete);
}

#[tokio::test]
async fn a_comparison_is_read_with_its_complete_file_list() {
    let w = world().await;
    let hub = Hub::new("feature/5", &four_files());

    let diff = hub.live(&w.db, "o/r").compare("main", HEAD).await.unwrap();

    assert_four_files(&diff);
}

#[tokio::test]
async fn a_comparison_with_a_cut_list_is_reported_as_cut() {
    let w = world().await;
    let hub = Hub::new("feature/5", &many(300));

    let diff = hub.live(&w.db, "o/r").compare("main", HEAD).await.unwrap();

    assert!(!diff.changes.complete);
}

#[tokio::test]
async fn a_comparison_with_an_omitted_patch_is_reported_as_cut() {
    let w = world().await;
    let hub = Hub::new("feature/5", &without_patch());

    let diff = hub.live(&w.db, "o/r").compare("main", HEAD).await.unwrap();

    assert!(!diff.changes.complete);
}
