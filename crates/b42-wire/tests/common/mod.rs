#![allow(dead_code)]
//! Test helpers: a private schema per test, a fake `gh` script that answers
//! from recorded JSON and logs its calls, and local git repositories.

use sqlx::{Executor, PgPool, postgres::PgPoolOptions};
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
    admin: PgPool,
    schema: String,
}

impl TestDb {
    pub async fn migrated() -> TestDb {
        let base = std::env::var("B42_TEST_DATABASE_URL")
            .expect("B42_TEST_DATABASE_URL must point at a Postgres test database");
        let schema = format!(
            "t_wire_{}_{}",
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
            .max_connections(6)
            .connect(&format!("{base}?options=-csearch_path%3D{schema}"))
            .await
            .unwrap();
        b42_store::migrate(&pool).await.unwrap();
        TestDb {
            pool,
            admin,
            schema,
        }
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
        self.admin
            .execute(format!("drop schema {} cascade", self.schema).as_str())
            .await
            .unwrap();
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
