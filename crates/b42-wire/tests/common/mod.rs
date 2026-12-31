#![allow(dead_code)]
//! Test helpers: a private schema per test, a fake `gh` script that answers
//! from recorded JSON and logs its calls, and local git repositories.

use b42_testdb::TestSchema;
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

pub fn tmp(name: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let d = std::env::temp_dir().join(format!("b42-wire-{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

pub struct TestDb {
    pub pool: PgPool,
    schema: TestSchema,
}

impl TestDb {
    pub async fn migrated() -> TestDb {
        let schema = TestSchema::create("wire").await;
        let pool = PgPoolOptions::new()
            .max_connections(6)
            .connect(&schema.url)
            .await
            .unwrap();
        b42_store::migrate(&pool).await.unwrap();
        TestDb { pool, schema }
    }

    pub async fn repo(&self, name: &str, github: &str) -> i64 {
        sqlx::query_scalar("insert into repos (name, github) values ($1, $2) returning id")
            .bind(name)
            .bind(github)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    pub async fn drop(self) {
        self.pool.close().await;
        drop(self.schema);
    }
}

/// A `gh` stand-in. Routes are keyed `METHOD path` for `gh api -X METHOD path
/// ...` and `run <sub> <id>` for `gh run <sub> <id> ...`. Every call is
/// logged, one line of arguments each.
pub struct FakeGh {
    pub dir: PathBuf,
    routes: Vec<(String, String)>,
}

impl FakeGh {
    pub fn new(name: &str) -> FakeGh {
        FakeGh {
            dir: tmp(name),
            routes: vec![],
        }
    }

    fn file(&self, content: &str) -> PathBuf {
        let p = self.dir.join(format!("r{}", self.routes.len()));
        std::fs::write(&p, content).unwrap();
        p
    }

    /// Answer `key` with `body` on stdout.
    pub fn route(mut self, key: &str, body: &str) -> FakeGh {
        let f = self.file(body);
        self.routes
            .push((key.into(), format!("cat '{}'", f.display())));
        self
    }

    /// Answer `key` with `gh: <msg> (HTTP <code>)` and exit 1.
    pub fn fail(mut self, key: &str, code: u16, msg: &str) -> FakeGh {
        self.routes.push((
            key.into(),
            format!("echo '{msg} (HTTP {code})' >&2; exit 1"),
        ));
        self
    }

    /// `gh run download`: copy `file` into the `-D` directory.
    pub fn artifact(mut self, key: &str, file: &Path) -> FakeGh {
        self.routes.push((
            key.into(),
            format!(
                "for a; do [ \"$p\" = -D ] && d=$a; p=$a; done; cp '{}' \"$d/junit.xml\"",
                file.display()
            ),
        ));
        self
    }

    /// Write the script and return the path to it.
    pub fn build(self) -> (PathBuf, FakeGh) {
        let log = self.dir.join("calls.log");
        let mut s = format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\ncase \"$1\" in\n  api) key=\"$3 $4\" ;;\n  run) key=\"run $2 $3\" ;;\n  *) key=\"$*\" ;;\nesac\ncase \"$key\" in\n",
            log.display()
        );
        for (k, cmd) in &self.routes {
            s.push_str(&format!("  '{k}') {cmd} ;;\n"));
        }
        s.push_str("  *) echo \"gh: Not Found (HTTP 404)\" >&2; exit 1 ;;\nesac\n");
        let bin = self.dir.join("gh");
        std::fs::write(&bin, s).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        (bin, self)
    }

    pub fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

/// GitHub's answer to the read of one issue (`b42_gh::issue::read`): an open `bug`
/// and `feature` issue created on 2026-12-20, with `edits` of its body as (time, editor).
pub fn issue_answer(
    title: &str,
    body: &str,
    author: Option<&str>,
    edits: &[(&str, &str)],
) -> String {
    let edits: Vec<_> = edits
        .iter()
        .map(|(at, who)| serde_json::json!({"editedAt": at, "editor": {"login": who}}))
        .collect();
    serde_json::json!({"data": {"repository": {"issueOrPullRequest": {
        "__typename": "Issue",
        "title": title,
        "body": body,
        "state": "OPEN",
        "createdAt": "2026-12-20T09:00:00Z",
        "author": author.map(|a| serde_json::json!({"login": a})),
        "labels": {"pageInfo": {"hasNextPage": false},
            "nodes": [{"name": "bug"}, {"name": "feature"}]},
        "userContentEdits": {"pageInfo": {"hasNextPage": false}, "nodes": edits},
        "timelineItems": {"pageInfo": {"hasNextPage": false}, "nodes": []}}}}})
    .to_string()
}

impl FakeGh {
    /// `build`, and answer the read of issue `n` (its call ends in `number=<n>`) with the
    /// answer given for it. Every other call goes to the routes.
    pub fn build_by_number(self, answers: &[(i32, String)]) -> (PathBuf, FakeGh) {
        let (inner, fake) = self.build();
        for (n, answer) in answers {
            std::fs::write(fake.dir.join(format!("issue-{n}")), answer).unwrap();
        }
        let script = format!(
            "#!/bin/sh\nfor a; do case \"$a\" in number=*) f=\"{dir}/issue-${{a#number=}}\"\n\
             if [ -f \"$f\" ]; then echo \"$*\" >> '{dir}/calls.log'; cat \"$f\"; exit 0; fi ;;\n\
             esac; done\nexec '{inner}' \"$@\"\n",
            dir = fake.dir.display(),
            inner = inner.display()
        );
        let bin = fake.dir.join("gh-by-number");
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        (bin, fake)
    }
}

pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@localhost"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A bare repo `<root>/o/r.git` with a `main` commit, and a clone of it.
/// Returns (git_base, bare, clone).
pub fn remote_and_clone(root: &Path) -> (String, PathBuf, PathBuf) {
    let bare = root.join("remote/o/r.git");
    std::fs::create_dir_all(&bare).unwrap();
    git(&bare, &["init", "--bare", "-b", "main"]);
    let clone = root.join("clone");
    std::fs::create_dir_all(&clone).unwrap();
    git(&clone, &["init", "-b", "main"]);
    std::fs::write(clone.join("a.txt"), "a\n").unwrap();
    git(&clone, &["add", "."]);
    git(&clone, &["commit", "-m", "base"]);
    git(&clone, &["push", &bare.display().to_string(), "main"]);
    (
        format!("file://{}", root.join("remote").display()),
        bare,
        clone,
    )
}
