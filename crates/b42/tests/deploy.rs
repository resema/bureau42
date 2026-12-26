//! SYS-64: `b42 deploy` end to end: a fake source repository whose commits hold small `b42` and
//! `b42d` scripts, a fake `cargo` that "builds" them, and a real database of its own, dumped and
//! restored through the container of the test database. No herdr, no live system.
//!
//! The container is `$B42_TEST_DB_CONTAINER`, else compose's `test-db`; without it (a container
//! without Docker) the tests say so and pass.

use b42::deploy::{Journal, Settings, Source, State, deploy, journal_path};
use b42::release;
use b42_inbox::Notifier;
use sqlx::postgres::PgConnectOptions;
use sqlx::{Connection, Executor, PgConnection, PgPool};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

struct Quiet;

impl Notifier for Quiet {
    fn notify(&self, _: &str, _: &str) {}
}

fn container() -> Option<String> {
    let name = std::env::var("B42_TEST_DB_CONTAINER");
    let set = name.is_ok();
    let name = name.unwrap_or_else(|_| "bureau42-v2-test-db-1".into());
    let there = Command::new("docker")
        .args(["exec", &name, "true"])
        .output()
        .is_ok_and(|o| o.status.success());
    assert!(there || !set, "B42_TEST_DB_CONTAINER {name} is not running");
    if !there {
        eprintln!("skipped: no container {name}");
    }
    there.then_some(name)
}

/// The `b42` of a release: `up` starts `current/b42d`, `down` stops it, `migrate` runs
/// `@MIGRATE@` on the database named.
const B42: &str = r#"#!/bin/sh
case "$1" in
up)
  # What the deploy sets for itself must not reach the daemon.
  [ -z "$B42_DEPLOY_WORKER" ] || exit 1
  nohup "$B42_HOME/current/b42d" </dev/null >>"$B42_HOME/daemon.log" 2>&1 &
  echo $! >"$B42_HOME/daemon.pid" ;;
down)
  if [ -f "$B42_HOME/daemon.pid" ]; then
    pid=$(cat "$B42_HOME/daemon.pid"); kill "$pid" 2>/dev/null
    while kill -0 "$pid" 2>/dev/null; do sleep 0.1; done
    rm "$B42_HOME/daemon.pid"
  fi ;;
migrate)
  db=$3
  @MIGRATE@ ;;
esac
"#;

/// A healthy `b42d`: it applies its migration, then beats as its release.
const HEALTHY: &str = r#"#!/bin/sh
db=@DB@
@MIGRATE@
sha=$(basename "$(cd "$(dirname "$0")" && pwd -P)")
while :; do
  psql -qc "insert into daemon_heartbeat (id, at, sha) values (1, now(), '$sha')
    on conflict (id) do update set at = now(), sha = '$sha'"
  sleep 0.3
done
"#;

struct World {
    _root: tempfile::TempDir,
    settings: Settings,
    pool: PgPool,
    admin: PgConnectOptions,
    db: String,
    container: String,
    repo: PathBuf,
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn script(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

impl World {
    async fn new(tag: &str, container: String) -> World {
        let base = std::env::var("B42_TEST_DATABASE_URL").expect("B42_TEST_DATABASE_URL");
        let admin: PgConnectOptions = base.parse().unwrap();
        let db = format!("b42_deploy_{tag}_{}", std::process::id());
        let mut c = PgConnection::connect_with(&admin).await.unwrap();
        c.execute(format!("create database {db}").as_str())
            .await
            .unwrap();
        let options = admin.clone().database(&db);
        let pool = b42_store::connect_with(options.clone()).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();

        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        let repo = root.path().join("repo");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "--quiet", "--initial-branch=main"]);
        let cargo = root.path().join("cargo");
        script(
            &cargo,
            "#!/bin/sh\nmkdir -p \"$CARGO_TARGET_DIR/release\"\n\
             cp bin/b42 bin/b42d \"$CARGO_TARGET_DIR/release/\"\n",
        );
        let settings = Settings {
            home,
            database: options,
            env: Vec::new(),
            container: container.clone(),
            cargo: cargo.display().to_string(),
            source: Some(Source {
                url: repo.display().to_string(),
                default_branch: "main".into(),
            }),
            self_repo: None,
            wait_limit: Duration::from_secs(2),
            health_limit: Duration::from_secs(6),
            poll: Duration::from_millis(200),
        };
        World {
            _root: root,
            settings,
            pool,
            admin,
            db,
            container,
            repo,
        }
    }

    fn psql(&self) -> String {
        format!(
            "psql() {{ docker exec {} psql -U postgres -v ON_ERROR_STOP=1 -d \"$db\" \"$@\"; }}\n",
            self.container
        )
    }

    /// SQL that applies migration `n` once, as sqlx records it, creating table `m<n>`.
    fn migration(&self, n: u32) -> String {
        format!(
            "psql -qc \"create table if not exists m{n} (); insert into _sqlx_migrations \
             (version, description, success, checksum, execution_time) \
             values ({n}, 'fake', true, ''::bytea, 0) on conflict do nothing\""
        )
    }

    /// A commit whose release migrates with `migrate` and runs `b42d`.
    fn commit(&self, name: &str, migrate: &str, b42d: &str) -> String {
        let psql = self.psql();
        let b42 = B42
            .replace("#!/bin/sh\n", &format!("#!/bin/sh\n# {name}\n{psql}"))
            .replace("@MIGRATE@", migrate);
        let b42d = b42d
            .replace("#!/bin/sh\n", &format!("#!/bin/sh\n{psql}"))
            .replace("@DB@", &self.db)
            .replace("@MIGRATE@", migrate);
        script(&self.repo.join("bin/b42"), &b42);
        script(&self.repo.join("bin/b42d"), &b42d);
        git(&self.repo, &["add", "-A"]);
        git(&self.repo, &["commit", "--quiet", "-m", name]);
        git(&self.repo, &["rev-parse", "HEAD"])
    }

    /// Install `sha` by hand and start it, as the first rollout does.
    fn install_and_start(&self, sha: &str) {
        git(&self.repo, &["checkout", "--quiet", sha]);
        release::install(&self.settings.home, sha, &self.repo.join("bin")).unwrap();
        release::switch(&self.settings.home, sha).unwrap();
        git(&self.repo, &["checkout", "--quiet", "main"]);
        self.b42("up");
    }

    fn b42(&self, arg: &str) {
        let home = &self.settings.home;
        let status = Command::new(home.join("current/b42"))
            .arg(arg)
            .env("B42_HOME", home)
            .status()
            .unwrap();
        assert!(status.success());
    }

    async fn deploy(&self, sha: &str) -> State {
        deploy(&self.settings, Some(sha), &Quiet).await.unwrap()
    }

    fn current(&self) -> String {
        release::current_sha(&self.settings.home).unwrap()
    }

    async fn scalar(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    async fn table(&self, name: &str) -> bool {
        sqlx::query_scalar("select to_regclass($1) is not null")
            .bind(name)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// Nothing is held, and the daemon of `sha` beats.
    async fn runs(&self, sha: &str) {
        assert_eq!(self.current(), sha);
        assert_eq!(
            b42_store::hold::held(&self.pool).await.unwrap(),
            None,
            "the hold is lifted"
        );
        self.beats(sha).await;
    }

    /// Wait for a new heartbeat of `sha`; a fixed pause is too short on a busy CI machine.
    async fn beats(&self, sha: &str) {
        let since: String = sqlx::query_scalar("select now()::text")
            .fetch_one(&self.pool)
            .await
            .unwrap();
        for _ in 0..300 {
            let beats: bool = sqlx::query_scalar(
                "select exists (select 1 from daemon_heartbeat \
                 where sha = $1 and at > $2::timestamptz)",
            )
            .bind(sha)
            .bind(&since)
            .fetch_one(&self.pool)
            .await
            .unwrap();
            if beats {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("the daemon of {sha} does not beat");
    }

    async fn exceptions(&self) -> i64 {
        self.scalar("select count(*) from inbox_items where kind = 'exception'")
            .await
    }

    async fn done(self) {
        self.b42("down");
        self.pool.close().await;
        let mut c = PgConnection::connect_with(&self.admin).await.unwrap();
        for db in ["", "_try", "_restore", "_failed"] {
            c.execute(format!("drop database if exists {}{db} with (force)", self.db).as_str())
                .await
                .unwrap();
        }
    }
}

#[tokio::test]
async fn sys64_deploy_goes_live_or_goes_back() {
    let Some(container) = container() else { return };
    let w = World::new("e2e", container).await;
    let first = w.commit("first", "true", HEALTHY);
    let good = w.commit("good", &w.migration(9001), HEALTHY);
    let exits = w.commit("exits", "true", "#!/bin/sh\necho 'no config' >&2\nexit 1\n");
    let silent = w.commit(
        "silent",
        &w.migration(9002),
        "#!/bin/sh\ndb=@DB@\n@MIGRATE@\nexec sleep 600\n",
    );
    let badmig = w.commit("badmig", "echo 'bad migration' >&2; exit 1", HEALTHY);
    w.install_and_start(&first);
    // Ten dumps of earlier deploys, older than any of this run.
    let backups = w.settings.home.join("backups");
    std::fs::create_dir_all(&backups).unwrap();
    for n in 0..10 {
        std::fs::write(backups.join(format!("1000000000{n:03}-old.dump")), "").unwrap();
    }

    // A good build goes live, its migration with it.
    assert_eq!(w.deploy(&good[..10]).await, State::Done);
    w.runs(&good).await;
    assert!(w.table("m9001").await);
    assert_eq!(w.exceptions().await, 0);
    // The last ten dumps stay.
    assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 10);
    assert!(!backups.join("1000000000000-old.dump").exists());
    assert!(backups.join("1000000000001-old.dump").exists());
    assert_eq!(
        w.scalar("select count(*) from deploys where state = 'done' and migrates")
            .await,
        1
    );

    // A build that exits at once: back to the old one, no restore.
    assert_eq!(w.deploy(&exits).await, State::RolledBack);
    w.runs(&good).await;
    assert_eq!(w.exceptions().await, 1);
    let body: String = sqlx::query_scalar("select body from inbox_items where kind = 'exception'")
        .fetch_one(&w.pool)
        .await
        .unwrap();
    assert!(
        body.contains("no heartbeat") && body.contains("no config"),
        "{body}"
    );
    sqlx::query("update inbox_items set answer = 'ok'")
        .execute(&w.pool)
        .await
        .unwrap();

    // A build that migrates and never beats: the old one and the dump come back.
    assert_eq!(w.deploy(&silent).await, State::RolledBack);
    w.runs(&good).await;
    assert!(!w.table("m9002").await, "the dump is back");
    assert!(w.table("m9001").await);
    assert_eq!(w.exceptions().await, 2);
    assert_eq!(
        w.scalar("select count(*) from deploys where state = 'rolled_back'")
            .await,
        2,
        "the row of the deploy survived the restore"
    );

    // A migration that fails on the copy: nothing is switched.
    assert_eq!(w.deploy(&badmig).await, State::Failed);
    w.runs(&good).await;
    let log = std::fs::read_to_string(journal_path(&w.settings.home)).unwrap();
    assert!(log.contains("copy of the database"), "{log}");

    // Work in flight: the deploy gives up after its limit and lifts the hold.
    sqlx::query(
        "with r as (insert into repos (name, github) values ('r', 'o/r') returning id) \
         insert into queue_entries (repo_id, pr_number, branch, state) \
         select id, 1, 'b', 'checking' from r",
    )
    .execute(&w.pool)
    .await
    .unwrap();
    let next = w.commit("next", "true", HEALTHY);
    assert_eq!(w.deploy(&next).await, State::Failed);
    w.runs(&good).await;

    // Three releases are kept.
    sqlx::query("delete from queue_entries")
        .execute(&w.pool)
        .await
        .unwrap();
    assert_eq!(w.deploy(&next).await, State::Done);
    let releases = std::fs::read_dir(w.settings.home.join("releases"))
        .unwrap()
        .count();
    assert_eq!(releases, release::KEEP);
    w.done().await;
}

/// The table of crash points: a journal left in a state, the world as it could be then, and
/// where running `b42 deploy` again leads.
#[tokio::test]
async fn sys64_a_deploy_that_died_is_finished_or_undone() {
    let Some(container) = container() else { return };
    let w = World::new("crash", container).await;
    let old = w.commit("old", "true", HEALTHY);
    let new = w.commit("new", &w.migration(9001), HEALTHY);
    let bad = w.commit("bad", "true", "#!/bin/sh\nexit 1\n");
    w.install_and_start(&old);
    // Build both releases once.
    for sha in [&new, &bad] {
        git(&w.repo, &["checkout", "--quiet", sha]);
        release::install(&w.settings.home, sha, &w.repo.join("bin")).unwrap();
    }
    git(&w.repo, &["checkout", "--quiet", "main"]);
    let versions: String = sqlx::query_scalar(
        "select string_agg(version::text, ',' order by version) from _sqlx_migrations",
    )
    .fetch_one(&w.pool)
    .await
    .unwrap();
    let dump = w.settings.home.join("crash.dump");
    let out = Command::new("docker")
        .args([
            "exec",
            &w.container,
            "pg_dump",
            "-U",
            "postgres",
            "-Fc",
            &w.db,
        ])
        .output()
        .unwrap();
    std::fs::write(&dump, out.stdout).unwrap();
    let journal = |sha: &str, state: State| {
        std::fs::create_dir_all(w.settings.home.join("deploys")).unwrap();
        let j = Journal {
            id: 1,
            sha: sha.into(),
            prev: old.clone(),
            state,
            reason: "crash".into(),
            dump: dump.clone(),
            versions: versions.clone(),
            migrates: true,
        };
        std::fs::write(
            journal_path(&w.settings.home),
            serde_json::to_vec(&j).unwrap(),
        )
        .unwrap();
    };
    let back_to_old = || {
        w.b42("down");
        release::switch(&w.settings.home, &old).unwrap();
        w.b42("up");
    };

    // Before the switch: the hold goes, and the same commit starts afresh.
    for state in [State::Building, State::Waiting, State::Backup, State::Trial] {
        journal(&new, state);
        b42_store::hold::set(&w.pool, &new).await.unwrap();
        assert_eq!(w.deploy(&new).await, State::Done, "{state:?}");
        w.runs(&new).await;
        back_to_old();
    }

    // Stopped, not yet switched; and switched, not yet started: finished.
    for (state, switched) in [(State::Switching, false), (State::Switching, true)] {
        journal(&new, state);
        b42_store::hold::set(&w.pool, &new).await.unwrap();
        w.b42("down");
        if switched {
            release::switch(&w.settings.home, &new).unwrap();
        }
        assert_eq!(w.deploy(&new).await, State::Done, "{state:?} {switched}");
        w.runs(&new).await;
        // Healthy but the hold not lifted yet: the daemon is left running.
        journal(&new, State::Checking);
        b42_store::hold::set(&w.pool, &new).await.unwrap();
        let pid = std::fs::read_to_string(w.settings.home.join("daemon.pid")).unwrap();
        assert_eq!(w.deploy(&new).await, State::Done);
        assert_eq!(
            pid,
            std::fs::read_to_string(w.settings.home.join("daemon.pid")).unwrap()
        );
        w.runs(&new).await;
        back_to_old();
    }

    // Checking a build that does not come up: rolled back.
    journal(&bad, State::Checking);
    w.b42("down");
    release::switch(&w.settings.home, &bad).unwrap();
    assert_eq!(w.deploy(&bad).await, State::RolledBack);
    w.runs(&old).await;

    // Rolling back, the new build still current and its migration applied: restored.
    let rolling = || async {
        journal(&new, State::RollingBack);
        b42_store::hold::set(&w.pool, &new).await.unwrap();
        w.b42("down");
        release::switch(&w.settings.home, &new).unwrap();
    };
    rolling().await;
    w.b42("up");
    w.beats(&new).await;
    assert!(w.table("m9001").await);
    assert_eq!(w.deploy(&new).await, State::RolledBack);
    w.runs(&old).await;
    assert!(!w.table("m9001").await);

    // Dead between the two renames: there is no live database.
    rolling().await;
    let mut c = PgConnection::connect_with(&w.admin).await.unwrap();
    let db = &w.db;
    c.execute(format!("drop database if exists {db}_failed with (force)").as_str())
        .await
        .unwrap();
    sqlx::query("select pg_terminate_backend(pid) from pg_stat_activity where datname = $1")
        .bind(db)
        .execute(&mut c)
        .await
        .unwrap();
    c.execute(format!("alter database {db} rename to {db}_restore").as_str())
        .await
        .unwrap();
    assert_eq!(w.deploy(&new).await, State::RolledBack);
    w.runs(&old).await;

    // Restored already, the old build not started: started.
    journal(&new, State::RollingBack);
    w.b42("down");
    assert_eq!(w.deploy(&new).await, State::RolledBack);
    w.runs(&old).await;
    w.done().await;
}
