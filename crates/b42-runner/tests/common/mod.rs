#![allow(dead_code)]
//! Test helpers: a private schema per test, a bare remote with history, fixture lines.

use sqlx::{Executor, PgPool, postgres::PgPoolOptions};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

pub struct TestDb {
    pub pool: PgPool,
    pub bug_id: i64,
}

pub async fn test_db() -> TestDb {
    let base = std::env::var("B42_TEST_DATABASE_URL")
        .expect("B42_TEST_DATABASE_URL must point at a Postgres test database");
    let schema = format!(
        "t_runner_{}_{}",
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

pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@localhost"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A bare remote with branches `main` and `other`, 3 commits and a tag `baseline`.
/// Returns (tempdir guard, file:// URL, sha of main).
pub fn remote() -> (tempfile::TempDir, String, String) {
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("src");
    std::fs::create_dir(&src).unwrap();
    git(&src, &["init", "-q", "-b", "main"]);
    for i in 1..=3 {
        std::fs::write(src.join("f.txt"), format!("v{i}")).unwrap();
        git(&src, &["add", "-A"]);
        git(&src, &["commit", "-qm", &format!("c{i}")]);
        if i == 1 {
            git(&src, &["tag", "baseline"]);
        }
    }
    git(&src, &["branch", "other"]);
    let sha = git(&src, &["rev-parse", "HEAD"]);
    let bare: PathBuf = t.path().join("remote.git");
    git(
        t.path(),
        &[
            "clone",
            "-q",
            "--bare",
            src.to_str().unwrap(),
            bare.to_str().unwrap(),
        ],
    );
    let url = format!("file://{}", bare.display());
    (t, url, sha)
}

pub fn fixture_lines() -> Vec<String> {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/spike_usage.stream.jsonl"
    ))
    .unwrap()
    .lines()
    .map(str::to_owned)
    .collect()
}

/// The totals the runner keeps: the adapter's decoder, its usage deltas summed.
pub struct UsageTracker {
    decoder: Box<dyn b42_agent::EventDecoder>,
    usage: b42_agent::Usage,
}

impl UsageTracker {
    pub fn new() -> Self {
        use b42_agent::AgentCli;
        UsageTracker {
            decoder: b42_agent_claude::ClaudeAgent.decoder(),
            usage: b42_agent::Usage::default(),
        }
    }

    pub fn feed_line(&mut self, line: &str) {
        for ev in self.decoder.feed(line) {
            if let b42_agent::AgentEvent::Usage(u) = ev {
                self.usage.add(&u);
            }
        }
    }

    pub fn usage(&self) -> &b42_agent::Usage {
        &self.usage
    }
}
