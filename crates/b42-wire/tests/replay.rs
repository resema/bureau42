//! F179 story `replay` (SYS-177): the replay with the live ports, a fake runtime and a fake
//! GitHub. All items are invented.

mod common;

use b42_agent_claude::ClaudeAgent;
use b42_auto::decide::RunningBuild;
use b42_auto::replay::{Span, Verdict};
use b42_auto::switch;
use b42_runner::ContainerSpec;
use b42_runner::fake::{FakeRuntime, FakeToken};
use b42_wire::auto::{DecidingRun, LiveGitHub, replay};
use b42_wire::gh::Gh;
use common::{TestDb, git, remote_and_clone, tmp};
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const AT: &str = "2026-12-30T12:00:00Z";

/// A `gh` that knows pull request 7 of `o/r` and logs all it is called with.
const GH: &str = r#"#!/bin/sh
D='@DIR@'
echo "$*" >> "$D/calls.log"
p=
for a; do case "$a" in repos/*) p=$a ;; esac; done
case "$p" in
  repos/o/r/pulls/7) cat "$D/pull.json" ;;
  repos/o/r/compare/*) cat "$D/compare.json" ;;
  *) echo "gh: Not Found (HTTP 404)" >&2; exit 1 ;;
esac
"#;

struct Hub {
    dir: PathBuf,
}

impl Hub {
    /// Pull request 7 changes one harmless file.
    fn new() -> Hub {
        let dir = tmp("replay-hub");
        let files = json!([{
            "filename": "crates/b42-board/src/render.rs",
            "status": "modified",
            "sha": "blob-render",
            "changes": 2,
            "additions": 1,
            "deletions": 1,
            "patch": "@@ -1 +1 @@\n-old\n+new",
        }]);
        let pull: Value = json!({
            "number": 7,
            "state": "open",
            "changed_files": 1,
            "head": {"sha": HEAD, "ref": "feature/5", "repo": {"full_name": "o/r"}},
            "base": {"sha": "cccccccccccccccccccccccccccccccccccccccc", "ref": "main",
                     "repo": {"full_name": "o/r"}},
        });
        let compare = json!({
            "status": "ahead",
            "ahead_by": 1,
            "total_commits": 1,
            "commits": [{"sha": HEAD}],
            "files": files,
        });
        std::fs::write(dir.join("pull.json"), pull.to_string()).unwrap();
        std::fs::write(dir.join("compare.json"), compare.to_string()).unwrap();
        let bin = dir.join("gh");
        std::fs::write(&bin, GH.replace("@DIR@", &dir.display().to_string())).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        Hub { dir }
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(self.dir.join("calls.log")).unwrap_or_default()
    }

    fn live(&self, db: &TestDb) -> LiveGitHub {
        LiveGitHub {
            pool: db.pool.clone(),
            gh: Gh::with_bin(self.dir.join("gh").display().to_string()),
            self_repo: Some("o/r".into()),
        }
    }
}

struct NoBuild;

impl RunningBuild for NoBuild {
    fn running(&self) -> Option<String> {
        None
    }
}

/// The context files of each run.
type Seen = Arc<Mutex<Vec<String>>>;

/// A runtime whose agent approves an `intent` and picks `A` for a question.
fn runtime(seen: Seen) -> FakeRuntime {
    let mut lines = vec![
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
        .to_string(),
    ];
    lines.extend(
        include_str!("../../b42-runner/tests/fixtures/spike_usage.stream.jsonl")
            .lines()
            .map(str::to_owned),
    );
    let mut rt = FakeRuntime::with_lines(lines);
    rt.on_start = Some(Arc::new(move |c: &ContainerSpec| {
        let context = context_of(&c.context_dir);
        let answer = if context.contains("Which one?") {
            "A"
        } else {
            "approve"
        };
        seen.lock().unwrap().push(context);
        let proposal = json!({
            "answer": answer,
            "why": "small and tested",
            "note": "",
            "unsure": "no",
            "not_undoable": "no",
            "data_loss": "none",
            "changes_adr_or_str": "no",
            "undo": "revert the merge",
        });
        let dir = c.work_dir.join(".b42");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("decide.json"), proposal.to_string()).unwrap();
    }));
    rt
}

/// The texts of all files of a directory.
fn context_of(dir: &Path) -> String {
    let mut out = String::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.is_dir() {
            out.push_str(&context_of(&path));
        } else {
            out.push_str(&std::fs::read_to_string(&path).unwrap());
        }
    }
    out
}

struct World {
    db: TestDb,
    repo: i64,
    git_base: String,
    runs: PathBuf,
}

/// The repository `o/r` with its default branch.
async fn world() -> World {
    let db = TestDb::migrated().await;
    b42_testdb::seed_usage_reading(&db.pool, 10.0).await;
    let repo = db.repo("demo", "o/r").await;
    let root = tmp("replay");
    let (git_base, bare, clone) = remote_and_clone(&root);
    git(&clone, &["checkout", "-b", "feature/5"]);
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

    async fn item(
        &self,
        kind: &str,
        options: &[&str],
        body: &str,
        answer: &str,
        note: Option<&str>,
    ) -> i64 {
        sqlx::query_scalar(
            "insert into inbox_items \
             (kind, subject, title, body, options, repo_id, answer, note, answered_at) \
             values ($1, 'feature #5', 'a title', $2, $3, $4, $5, $6, $7::timestamptz) \
             returning id",
        )
        .bind(kind)
        .bind(body)
        .bind(options.iter().map(|o| o.to_string()).collect::<Vec<_>>())
        .bind(self.repo)
        .bind(answer)
        .bind(note)
        .bind(AT)
        .fetch_one(&self.db.pool)
        .await
        .unwrap()
    }

    /// An answered `intent` item of a feature with pull request 7.
    async fn intent(&self, answer: &str, note: Option<&str>) -> i64 {
        let item = self
            .item(
                "intent",
                &["approve", "send back", "drop"],
                "the body",
                answer,
                note,
            )
            .await;
        sqlx::query(
            "insert into features (repo_id, issue_number, title, state, pr_number, inbox_item_id) \
             values ($1, 5, 'f', 'building', 7, $2)",
        )
        .bind(self.repo)
        .bind(item)
        .execute(&self.db.pool)
        .await
        .unwrap();
        item
    }

    /// An answered open question of pull request 7.
    async fn question(&self, answer: &str) -> i64 {
        let item = self
            .item("decision", &["A", "B"], "Which one?", answer, None)
            .await;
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

    /// Every row that an answer, a merge, a deploy or a record of auto mode would change.
    async fn snapshot(&self) -> Vec<(&'static str, String)> {
        let mut all = Vec::new();
        for table in [
            "inbox_items",
            "auto_mode",
            "auto_decisions",
            "auto_left",
            "auto_undos",
            "queue_entries",
            "deploy_offers",
            "decision_items",
            "features",
        ] {
            let rows: String = sqlx::query_scalar(&format!(
                "select coalesce(json_agg(t order by t::text), '[]')::text from {table} t"
            ))
            .fetch_one(&self.db.pool)
            .await
            .unwrap();
            all.push((table, rows));
        }
        all
    }
}

#[tokio::test]
async fn f179_replay_with_the_live_ports_runs_the_deciding_run_and_acts_on_nothing() {
    let w = world().await;
    let intent = w.intent("approve", Some("RECORDED-NOTE-MARKER")).await;
    let question = w.question("B").await;
    let stuck = w
        .item("stuck", &["ok"], "a thing is stuck", "ok", None)
        .await;
    let hub = Hub::new();
    let seen = Seen::default();
    let run = w.deciding(runtime(seen.clone()));
    let before = w.snapshot().await;
    let span = Span {
        since: "2026-12-30T00:00:00Z".into(),
        until: None,
        items: Vec::new(),
    };

    let report = replay(&run, &hub.live(&w.db), &NoBuild, &span)
        .await
        .unwrap();

    assert_eq!(run.runtime.starts(), 2, "no run for the stuck item");
    assert_eq!(report.stuck, 1);
    assert_eq!(report.lines.len(), 2, "{report:?}");
    assert!(report.lines.iter().all(|l| l.item != stuck), "{report:?}");
    for (item, verdict, proposal) in [
        (intent, Verdict::Same, "approve"),
        (question, Verdict::Different, "A"),
    ] {
        let line = report.lines.iter().find(|l| l.item == item).unwrap();
        assert_eq!(line.verdict, verdict, "{line:?}");
        assert_eq!(line.proposal.as_deref(), Some(proposal), "{line:?}");
    }

    assert_eq!(w.snapshot().await, before);
    assert!(!switch::is_on(&w.db.pool).await.unwrap());
    let calls = hub.calls();
    for write in ["POST", "PUT", "PATCH", "DELETE", "pr merge"] {
        assert!(!calls.contains(write), "GitHub was written to: {calls}");
    }
    for context in seen.lock().unwrap().iter() {
        assert!(
            !context.contains("RECORDED-NOTE-MARKER"),
            "the run saw the recorded answer: {context}"
        );
    }
}
