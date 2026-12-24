#![allow(dead_code)]
//! A fake `herdr` script that logs its environment and arguments and answers
//! from fixtures, so no real herdr runs.

use b42_herdr::Herdr;
use sqlx::{Executor, PgPool, postgres::PgPoolOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// A private schema with the migrations applied and one run per call of
/// `run`.
pub struct TestDb {
    pub pool: PgPool,
    bug_id: i64,
}

pub async fn test_db() -> TestDb {
    let base = std::env::var("B42_TEST_DATABASE_URL")
        .expect("B42_TEST_DATABASE_URL must point at a Postgres test database");
    let schema = format!(
        "t_herdr_{}_{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    );
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&base)
        .await
        .unwrap();
    admin
        .execute(format!("create schema {schema}").as_str())
        .await
        .unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&format!("{base}?options=-csearch_path%3D{schema}"))
        .await
        .unwrap();
    b42_store::migrate(&pool).await.unwrap();
    let repo: i64 = sqlx::query_scalar(
        "insert into repos (name, github) values ('demo', 'o/demo') returning id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let bug_id = sqlx::query_scalar(
        "insert into bugs (repo_id, issue_number, title, state) \
         values ($1, 1, 't', 'recorded') returning id",
    )
    .bind(repo)
    .fetch_one(&pool)
    .await
    .unwrap();
    TestDb { pool, bug_id }
}

impl TestDb {
    /// A step run: `ended_min_ago` `None` is a running one.
    pub async fn run(&self, ended_min_ago: Option<i32>) -> i64 {
        sqlx::query_scalar(
            "insert into step_runs (bug_id, step, input_hash, status, model, ended_at) \
             values ($1, 'fix', gen_random_uuid()::text, case when $2::int is null then 'running' else 'succeeded' end, 'm', \
             now() - make_interval(mins => $2)) returning id",
        )
        .bind(self.bug_id)
        .bind(ended_min_ago)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

pub struct Fake {
    pub herdr: Herdr,
    pub log: PathBuf,
}

pub fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("b42-herdr-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// `workspaces` and `panes` are the JSON the script prints for
/// `workspace list` and `pane list`; `up` makes the socket file exist, and
/// `workspace list` fail when it does not.
pub fn fake(root: &Path, workspaces: &str, panes: &str, up: bool) -> Fake {
    let home = root.join("home");
    let herdr = Herdr::at(&home).unwrap();
    std::fs::create_dir_all(herdr.dir().join("herdr")).unwrap();
    if up {
        std::fs::write(herdr.socket(), "").unwrap();
    }
    std::fs::write(root.join("ws.json"), workspaces).unwrap();
    std::fs::write(root.join("panes.json"), panes).unwrap();
    std::fs::write(root.join("tabs.json"), NO_TABS).unwrap();
    let log = root.join("calls.log");
    let script = format!(
        r#"#!/bin/sh
echo "XDG=$XDG_CONFIG_HOME SOCK=${{HERDR_SOCKET_PATH-unset}} PANE=${{HERDR_PANE_ID-unset}} :: $*" >> "{log}"
case "$1 $2" in
  "workspace list") cat "{ws}" ;;
  "pane list") cat "{panes}" ;;
  "pane split") n=$(cat "{root}/n" 2>/dev/null || echo 9); echo $((n+1)) > "{root}/n"; echo "{{\"result\":{{\"pane\":{{\"pane_id\":\"w1:p$n\"}}}}}}" ;;
  "pane layout") cat "{root}/layout.json" 2>/dev/null || echo '{{"result":{{}}}}' ;;
  "tab list") cat "{root}/tabs.json" ;;
  "tab create")
    # What a created tab changes: the tab and pane lists given by a test.
    [ -f "{root}/after-create-tabs.json" ] && cp "{root}/after-create-tabs.json" "{root}/tabs.json"
    [ -f "{root}/after-create-panes.json" ] && cp "{root}/after-create-panes.json" "{root}/panes.json"
    echo '{{"result":{{"tab":{{"tab_id":"w2:t2"}}}}}}' ;;
  "pane move") if [ -f "{root}/move-fails" ]; then echo "cannot move" >&2; exit 1; fi; echo '{{"result":{{}}}}' ;;
  "pane process-info") cat "{root}/proc-$4.json" 2>/dev/null || echo '{{"result":{{}}}}' ;;
  *) echo '{{"result":{{}}}}' ;;
esac
"#,
        log = log.display(),
        ws = root.join("ws.json").display(),
        panes = root.join("panes.json").display(),
        root = root.display(),
    );
    let bin = root.join("herdr");
    std::fs::write(&bin, script).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    Fake {
        herdr: herdr.with_bin(bin),
        log,
    }
}

impl Fake {
    pub fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

pub const WORKSPACES: &str = r#"{"id":"cli:workspace:list","result":{"type":"workspace_list","workspaces":[{"label":"other","workspace_id":"w1"},{"label":"bureau","workspace_id":"w2"}]}}"#;

pub const PANES: &str = r#"{"id":"cli:pane:list","result":{"type":"pane_list","panes":[{"pane_id":"w2:p1","label":"b42d","tab_id":"w2:t1"},{"pane_id":"w2:p2","label":"run-7","tab_id":"w2:t1"},{"pane_id":"w2:p3","tab_id":"w2:t1"}]}}"#;

pub const NO_TABS: &str = r#"{"result":{"tabs":[{"label":"1","number":1,"pane_count":2,"tab_id":"w2:t1","workspace_id":"w2"}]}}"#;

/// `PANES` after the `runs` tab was created: it has one pane of its own.
pub const PANES_NEW_TAB: &str = r#"{"result":{"panes":[{"pane_id":"w2:p1","label":"b42d","tab_id":"w2:t1"},{"pane_id":"w2:p2","label":"run-7","tab_id":"w2:t1"},{"pane_id":"w2:p20","tab_id":"w2:t2"}]}}"#;

pub const TABS_WITH_RUNS: &str = r#"{"result":{"tabs":[{"label":"1","tab_id":"w2:t1","workspace_id":"w2"},{"label":"runs","tab_id":"w2:t2","workspace_id":"w2"}]}}"#;
