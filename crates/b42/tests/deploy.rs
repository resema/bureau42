//! SYS-64: `b42 deploy` end to end: a fake source repository whose commits hold small `b42` and
//! `b42d` scripts, a fake `cargo` that "builds" them, and a real database of its own, dumped and
//! restored through the container of the test database. No herdr, no live system.
//!
//! The container is `$B42_TEST_DB_CONTAINER`, else compose's `test-db`; without it (a container
//! without Docker) the tests say so and pass.

mod common;

use b42::deploy::{Journal, Settings, Source, State, abandon, deploy, journal_path};
use b42::release;
use b42_bug::fakes::{Fake, StepScript, commit};
use b42_feature::cut::{Story, load_stories};
use b42_feature::fakes::FakeDesign;
use b42_feature::store;
use b42_feature::story::{Ports, StoryLane};
use b42_inbox::Notifier;
use sqlx::postgres::PgConnectOptions;
use sqlx::{Connection, Executor, PgConnection, PgPool};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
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
  # A test makes herdr unreachable: `up` fails, as the real one does then.
  [ ! -f "$B42_HOME/herdr-broken" ] || { echo "herdr cannot reach a pane it lists" >&2; exit 1; }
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

/// Bug #198: a deploy test that fails or is cut short never comes to `World::done`. Its fake
/// daemon, started as `b42 up` does, must end all the same. It needs no database container.
#[tokio::test]
async fn bug198_a_deploy_test_that_ends_early_leaves_no_daemon() {
    let container = container().unwrap_or_else(|| "none".into());
    let w = World::new("left", container).await;
    let sha = w.commit("old", "true", HEALTHY);
    w.install_and_start(&sha);
    let home = w.settings.home.clone();
    assert!(!common::under(&home).is_empty(), "no daemon seen");
    let (admin, db) = (w.admin.clone(), w.db.clone());
    w.pool.close().await;

    // All that runs when a test ends early: the world is dropped.
    drop(w);

    let mut c = PgConnection::connect_with(&admin).await.unwrap();
    c.execute(format!("drop database if exists {db} with (force)").as_str())
        .await
        .unwrap();
    common::assert_none_left(&home);
}

/// Bug #175: a Build step has ended and its commit is pushed, but the lane has not stored
/// `green_sha` yet. A deploy that starts then must wait for that save before it stops the daemon.
///
/// The test stops the real story lane in that save: a trigger makes it wait for an advisory lock
/// that the test holds. It runs without the database container too: the deploy then fails at its
/// backup, which is after the wait that is tested here.
#[tokio::test(flavor = "multi_thread")]
async fn sys64_bug175_a_deploy_waits_until_a_finished_step_is_saved() {
    const HOLD_SAVE: i64 = 175;
    let container = container();
    let mut w = World::new("save", container.clone().unwrap_or_else(|| "none".into())).await;
    w.settings.wait_limit = Duration::from_secs(60);
    let old = w.commit("old", "true", HEALTHY);
    let new = w.commit("new", "true", HEALTHY);
    git(&w.repo, &["checkout", "--quiet", &old]);
    release::install(&w.settings.home, &old, &w.repo.join("bin")).unwrap();
    release::switch(&w.settings.home, &old).unwrap();
    git(&w.repo, &["checkout", "--quiet", "main"]);
    // The daemon is seen as running, so the deploy does not take its rows as stale.
    b42_store::heartbeat::beat(&w.pool).await.unwrap();

    // A story in `building` without `green_sha`, as after a red Test commit.
    let repo_id: i64 =
        sqlx::query_scalar("insert into repos (name, github) values ('r', 'o/r') returning id")
            .fetch_one(&w.pool)
            .await
            .unwrap();
    store::insert_new(&w.pool, repo_id, 3, "Export as CSV", "Users want a CSV.")
        .await
        .unwrap();
    let feature_id = store::list(&w.pool).await.unwrap()[0].id;
    let story = Story {
        n: None,
        builds: vec![],
        id: "writer".into(),
        title: "CSV writer".into(),
        after: vec![],
        paths: vec!["src/export/**".into(), "tests/test_export.py".into()],
        spec: "Write rows as CSV.".into(),
        changes_tests: vec![],
    };
    load_stories(&w.pool, feature_id, &[story]).await.unwrap();
    sqlx::query(
        "update stories set state = 'building', branch = 'story/3/writer', red_sha = 'red0', \
         input = 'red CI output', test_files = '{tests/test_export.py}' where feature_id = $1",
    )
    .bind(feature_id)
    .execute(&w.pool)
    .await
    .unwrap();
    // The Build run has ended well, as the runner records it.
    sqlx::query(
        "insert into step_runs (feature_id, story_id, step, input_hash, status, ended_at) \
         values ($1, 'writer', 'build', 'h', 'succeeded', now())",
    )
    .bind(feature_id)
    .execute(&w.pool)
    .await
    .unwrap();

    // Saving `green_sha` waits for the lock.
    w.pool
        .execute(
            format!(
                "create function hold_save() returns trigger language plpgsql as \
                 $$ begin perform pg_advisory_xact_lock({HOLD_SAVE}); return new; end $$; \
                 create trigger hold_save before update on stories for each row \
                 when (new.green_sha is not null) execute function hold_save();"
            )
            .as_str(),
        )
        .await
        .unwrap();
    let mut holder = PgConnection::connect_with(&w.settings.database)
        .await
        .unwrap();
    sqlx::query("select pg_advisory_lock($1)")
        .bind(HOLD_SAVE)
        .execute(&mut holder)
        .await
        .unwrap();

    let fake = Arc::new(Fake::default());
    fake.with(|f| {
        f.build.push_back(StepScript::ok(vec![commit(
            "Build 3/writer: CSV writer",
            &[("src/export/csv.py", &["def write(rows): ..."])],
        )]))
    });
    let design = Arc::new(FakeDesign::default());
    let lane = Arc::new(StoryLane::new(
        w.pool.clone(),
        Ports {
            code: fake.clone(),
            runner: fake.clone(),
            queue: fake.clone(),
            inbox: design.clone(),
            host: design,
        },
    ));
    let ticking = lane.clone();
    let tick = tokio::spawn(async move { ticking.tick(feature_id, "writer").await });
    let mut saving = false;
    for _ in 0..300 {
        saving = sqlx::query_scalar(
            "select exists (select 1 from pg_locks where locktype = 'advisory' and not granted \
             and database = (select oid from pg_database where datname = current_database()))",
        )
        .fetch_one(&w.pool)
        .await
        .unwrap();
        if saving {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(saving, "the lane did not come to its save");
    assert_eq!(fake.with(|f| f.pushes.len()), 1, "the step has pushed");

    // The deploy starts now. Watch it until 3 s after it began to wait, or until it ends.
    let journal = journal_path(&w.settings.home);
    let state = || {
        let bytes = std::fs::read(&journal).ok()?;
        Some(serde_json::from_slice::<Journal>(&bytes).ok()?.state)
    };
    let settings = w.settings.clone();
    let mut running = Box::pin(deploy(&settings, Some(&new), &Quiet));
    let start = std::time::Instant::now();
    let mut waiting_since = None;
    let mut ended = None;
    while ended.is_none()
        && start.elapsed() < Duration::from_secs(30)
        && waiting_since.is_none_or(|t: std::time::Instant| t.elapsed() < Duration::from_secs(3))
    {
        ended = tokio::time::timeout(Duration::from_millis(100), &mut running)
            .await
            .ok()
            .map(Result::unwrap);
        if state() == Some(State::Waiting) {
            waiting_since.get_or_insert_with(std::time::Instant::now);
        }
    }
    let state_before_save = state();

    // Let the lane save; the deploy goes on.
    sqlx::query("select pg_advisory_unlock($1)")
        .bind(HOLD_SAVE)
        .execute(&mut holder)
        .await
        .unwrap();
    tick.await.unwrap().unwrap();
    let result = match ended {
        Some(state) => state,
        None => tokio::time::timeout(Duration::from_secs(60), running)
            .await
            .expect("the deploy does not end after the save")
            .unwrap(),
    };
    let log = std::fs::read_dir(w.settings.home.join("deploys"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "log"))
        .map(|p| std::fs::read_to_string(p).unwrap())
        .unwrap();
    lane.tick(feature_id, "writer").await.unwrap();
    let green: Option<String> =
        sqlx::query_scalar("select green_sha from stories where feature_id = $1")
            .bind(feature_id)
            .fetch_one(&w.pool)
            .await
            .unwrap();
    holder.close().await.unwrap();
    w.done().await;

    assert_eq!(
        state_before_save,
        Some(State::Waiting),
        "the deploy did not wait for the save of the finished step:\n{log}"
    );
    assert!(log.contains("backup: "), "{log}");
    if container.is_some() {
        assert_eq!(result, State::Done, "{log}");
    }
    assert!(green.is_some(), "the result of the step is saved");
    assert_eq!(fake.with(|f| f.runs.len()), 1, "the step is not run again");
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

/// Bug #196: a rollback whose start fails has put the database back already. Running
/// `b42 deploy` again must not restore the dump a second time, over work done since.
#[tokio::test]
async fn sys64_bug196_a_failed_rollback_does_not_restore_the_dump_again() {
    let Some(container) = container() else { return };
    let w = World::new("bug196", container).await;
    let old = w.commit("old", "true", HEALTHY);
    let new = w.commit("new", &w.migration(9001), HEALTHY);
    w.install_and_start(&old);
    let broken = w.settings.home.join("herdr-broken");
    std::fs::write(&broken, "").unwrap();

    // Neither the new build nor the old one starts.
    let e = deploy(&w.settings, Some(&new), &Quiet).await.unwrap_err();
    assert!(e.to_string().contains("the rollback failed too"), "{e}");
    let journal = || -> Journal {
        serde_json::from_slice(&std::fs::read(journal_path(&w.settings.home)).unwrap()).unwrap()
    };
    let id = journal().id;
    assert_eq!(journal().state, State::RollingBack);
    assert_eq!(journal().dump, PathBuf::new(), "the database is back");
    let log = std::fs::read_to_string(w.settings.home.join(format!("deploys/{id}.log"))).unwrap();
    assert!(log.contains("herdr cannot reach a pane it lists"), "{log}");

    // Work done since, and a migration that a build started by hand brought: a restore would
    // run now, and lose both.
    for sql in [
        "create table work_since ()",
        "insert into _sqlx_migrations (version, description, success, checksum, execution_time) \
         values (9002, 'fake', true, ''::bytea, 0)",
    ] {
        sqlx::query(sql).execute(&w.pool).await.unwrap();
    }

    // Still broken: it stays rolling back. Then herdr answers again.
    assert!(deploy(&w.settings, Some(&new), &Quiet).await.is_err());
    assert!(w.table("work_since").await, "restored again");
    std::fs::remove_file(&broken).unwrap();
    assert_eq!(w.deploy(&new).await, State::RolledBack);
    w.runs(&old).await;
    assert!(w.table("work_since").await, "restored again");
    w.done().await;
}

/// Every row and column of `pauses`, as the database at `options` has them.
async fn pauses(options: &PgConnectOptions) -> String {
    let mut c = PgConnection::connect_with(options).await.unwrap();
    let rows =
        sqlx::query_scalar("select coalesce(json_agg(p order by id), '[]')::text from pauses p")
            .fetch_one(&mut c)
            .await
            .unwrap();
    c.close().await.unwrap();
    rows
}

/// Who, since and note of the open pause.
async fn open_pause(pool: &PgPool) -> Option<(String, String, Option<String>)> {
    b42_store::pause::current(pool)
        .await
        .unwrap()
        .map(|p| (p.by, p.since, p.note))
}

/// Story 234/deploy (SYS-170): a deploy that goes live keeps who, since and note. A rollback
/// with a restore keeps them, and a pause made after the backup; lifting the hold leaves it.
#[tokio::test]
async fn sys170_a_deploy_and_a_rollback_with_a_restore_keep_the_pause() {
    let Some(container) = container() else { return };
    let w = World::new("pause", container).await;
    let old = w.commit("old", "true", HEALTHY);
    let good = w.commit("good", &w.migration(9001), HEALTHY);
    // After the backup, the new build ends the pause and makes another; it never beats.
    let silent = w.commit(
        "silent",
        &w.migration(9002),
        "#!/bin/sh\ndb=@DB@\n@MIGRATE@\n\
         psql -qc \"update pauses set resumed_at = now(), resumed_by = 'bob', \
         resumed_via = 'board' where resumed_at is null; \
         insert into pauses (paused_at, paused_by, paused_via, note) \
         values (now(), 'carol', 'board', 'after the backup')\"\n\
         exec sleep 600\n",
    );
    w.install_and_start(&old);
    b42_store::pause::pause(&w.pool, "alice", "cli", Some("weekly window at 98 %"))
        .await
        .unwrap();
    let paused = pauses(&w.settings.database).await;
    let before = open_pause(&w.pool).await;

    assert_eq!(w.deploy(&good).await, State::Done);
    w.runs(&good).await;
    assert_eq!(pauses(&w.settings.database).await, paused);
    assert_eq!(open_pause(&w.pool).await, before);

    assert_eq!(w.deploy(&silent).await, State::RolledBack);
    // The hold is lifted, and the pause is not.
    w.runs(&good).await;
    assert!(!w.table("m9002").await, "the dump is back");
    let failed = w
        .settings
        .database
        .clone()
        .database(&format!("{}_failed", w.db));
    assert_eq!(
        pauses(&w.settings.database).await,
        pauses(&failed).await,
        "the pauses as they were at the rollback, not at the backup"
    );
    let (by, _, note) = open_pause(&w.pool).await.expect("still paused");
    assert_eq!(
        (by.as_str(), note.as_deref()),
        ("carol", Some("after the backup"))
    );
    let first: (String, Option<String>, Option<String>) =
        sqlx::query_as("select paused_by, note, resumed_by from pauses order by id limit 1")
            .fetch_one(&w.pool)
            .await
            .unwrap();
    assert_eq!(
        first,
        (
            "alice".into(),
            Some("weekly window at 98 %".into()),
            Some("bob".into())
        )
    );
    // The sequence of `id` came too: the next pause can be made.
    b42_store::pause::resume(&w.pool, "alice", "cli")
        .await
        .unwrap();
    b42_store::pause::pause(&w.pool, "alice", "cli", None)
        .await
        .unwrap();
    assert_eq!(
        w.scalar("select count(*) from pauses where id > 2").await,
        1
    );
    w.done().await;
}

/// Story 234/deploy (SYS-170): a failed copy of the pause fails the rollback and keeps the hold.
#[tokio::test]
async fn sys170_a_failed_copy_of_the_pause_fails_the_rollback_and_keeps_the_hold() {
    let Some(container) = container() else { return };
    let w = World::new("copyfail", container).await;
    let old = w.commit("old", "true", HEALTHY);
    // After the backup, the new build makes a pause that the backup's table refuses.
    let new = w.commit(
        "new",
        &w.migration(9001),
        "#!/bin/sh\ndb=@DB@\n@MIGRATE@\n\
         psql -qc \"alter table pauses drop constraint refuses; \
         insert into pauses (paused_at, paused_by, paused_via, note) \
         values (now(), 'alice', 'cli', 'refused')\"\n\
         exec sleep 600\n",
    );
    w.install_and_start(&old);
    sqlx::query(
        "alter table pauses add constraint refuses check (note is distinct from 'refused')",
    )
    .execute(&w.pool)
    .await
    .unwrap();

    let e = deploy(&w.settings, Some(&new), &Quiet).await.unwrap_err();
    assert!(e.to_string().contains("the rollback failed too"), "{e}");
    let journal: Journal =
        serde_json::from_slice(&std::fs::read(journal_path(&w.settings.home)).unwrap()).unwrap();
    assert_eq!(journal.state, State::RollingBack);
    assert_ne!(journal.dump, PathBuf::new(), "the rollback is not through");

    // The restored database has not taken the live name, and it is still held.
    let mut c = PgConnection::connect_with(&w.admin).await.unwrap();
    let live: bool =
        sqlx::query_scalar("select exists (select 1 from pg_database where datname = $1)")
            .bind(&w.db)
            .fetch_one(&mut c)
            .await
            .unwrap();
    assert!(!live, "the restored database must not take the live name");
    let restore = w
        .settings
        .database
        .clone()
        .database(&format!("{}_restore", w.db));
    let mut restored = PgConnection::connect_with(&restore).await.unwrap();
    let held = b42_store::hold::held(&mut restored).await.unwrap();
    assert_eq!(held, Some(new.clone()));
    // The cause is fixed; the same command ends the rollback, with the pause.
    restored
        .execute("alter table pauses drop constraint refuses")
        .await
        .unwrap();
    restored.close().await.unwrap();

    assert_eq!(w.deploy(&new).await, State::RolledBack);
    w.runs(&old).await;
    let (by, _, note) = open_pause(&w.pool).await.expect("still paused");
    assert_eq!((by.as_str(), note.as_deref()), ("alice", Some("refused")));
    w.done().await;
}

/// Story 234/deploy (SYS-170): a rollback that died between the two renames copies the pause
/// again, over what the restored database holds.
#[tokio::test]
async fn sys170_a_rollback_that_died_between_the_renames_copies_the_pause_again() {
    let Some(container) = container() else { return };
    let w = World::new("between", container).await;
    let old = w.commit("old", "true", HEALTHY);
    let new = w.commit("new", "true", HEALTHY);
    w.install_and_start(&old);
    git(&w.repo, &["checkout", "--quiet", &new]);
    release::install(&w.settings.home, &new, &w.repo.join("bin")).unwrap();
    git(&w.repo, &["checkout", "--quiet", "main"]);
    let versions: String = sqlx::query_scalar(
        "select string_agg(version::text, ',' order by version) from _sqlx_migrations",
    )
    .fetch_one(&w.pool)
    .await
    .unwrap();
    w.b42("down");
    release::switch(&w.settings.home, &new).unwrap();
    b42_store::hold::set(&w.pool, &new).await.unwrap();
    b42_store::pause::pause(&w.pool, "alice", "cli", Some("at the backup"))
        .await
        .unwrap();

    // `<db>_restore` is the backup; the live database went on and is renamed already.
    let db = &w.db;
    let mut c = PgConnection::connect_with(&w.admin).await.unwrap();
    let disconnect = "select pg_terminate_backend(pid) from pg_stat_activity where datname = $1";
    sqlx::query(disconnect)
        .bind(db)
        .execute(&mut c)
        .await
        .unwrap();
    c.execute(format!("create database {db}_restore template {db}").as_str())
        .await
        .unwrap();
    b42_store::pause::resume(&w.pool, "bob", "board")
        .await
        .unwrap();
    b42_store::pause::pause(&w.pool, "carol", "board", Some("after the backup"))
        .await
        .unwrap();
    let paused = pauses(&w.settings.database).await;
    let before = open_pause(&w.pool).await;
    sqlx::query(disconnect)
        .bind(db)
        .execute(&mut c)
        .await
        .unwrap();
    c.execute(format!("alter database {db} rename to {db}_failed").as_str())
        .await
        .unwrap();

    std::fs::create_dir_all(w.settings.home.join("deploys")).unwrap();
    let journal = Journal {
        id: 1,
        sha: new.clone(),
        prev: old.clone(),
        state: State::RollingBack,
        reason: "crash".into(),
        // Restored already: the dump is not read again.
        dump: w.settings.home.join("crash.dump"),
        versions,
        migrates: true,
    };
    std::fs::write(
        journal_path(&w.settings.home),
        serde_json::to_vec(&journal).unwrap(),
    )
    .unwrap();

    assert_eq!(w.deploy(&new).await, State::RolledBack);
    w.runs(&old).await;
    assert_eq!(pauses(&w.settings.database).await, paused);
    assert_eq!(open_pause(&w.pool).await, before);
    w.done().await;
}

/// Bug #243: a rollback whose start fails keeps its state and hold, and `b42 deploy --abandon`
/// ends it, but only with the old release and its migrations in place.
#[tokio::test]
async fn sys64_bug243_a_failed_rollback_is_ended_by_abandon() {
    let Some(container) = container() else { return };
    let w = World::new("bug243", container).await;
    let old = w.commit("old", "true", HEALTHY);
    let new = w.commit("new", &w.migration(9001), HEALTHY);
    let path = journal_path(&w.settings.home);

    // Nothing to abandon: there is no journal.
    abandon(&w.settings).await.unwrap();
    assert!(!path.exists());

    w.install_and_start(&old);
    std::fs::write(w.settings.home.join("herdr-broken"), "").unwrap();
    let e = deploy(&w.settings, Some(&new), &Quiet).await.unwrap_err();
    let body: String = sqlx::query_scalar("select body from inbox_items where kind = 'exception'")
        .fetch_one(&w.pool)
        .await
        .unwrap();
    for text in [e.to_string(), body] {
        assert!(
            text.contains("retry the rollback") && text.contains("`b42 deploy --abandon`"),
            "{text}"
        );
    }
    let journal = || -> Journal { serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap() };
    let held = || async { b42_store::hold::held(&w.pool).await.unwrap() };
    assert_eq!(journal().state, State::RollingBack);
    assert_eq!(held().await, Some(new.clone()));

    // It refuses, and changes nothing.
    let refused = |want: &'static str| {
        let (w, path) = (&w, &path);
        async move {
            let before = std::fs::read(path).unwrap();
            let e = abandon(&w.settings).await.unwrap_err().to_string();
            assert!(e.contains(want), "{e}");
            assert_eq!(std::fs::read(path).unwrap(), before, "{want}");
            assert!(b42_store::hold::held(&w.pool).await.unwrap().is_some());
        }
    };
    release::switch(&w.settings.home, &new).unwrap();
    refused("`current` is").await;
    release::switch(&w.settings.home, &old).unwrap();
    sqlx::query(
        "insert into _sqlx_migrations (version, description, success, checksum, execution_time) \
         values (9002, 'fake', true, ''::bytea, 0)",
    )
    .execute(&w.pool)
    .await
    .unwrap();
    refused("the database has the migrations").await;
    sqlx::query("delete from _sqlx_migrations where version = 9002")
        .execute(&w.pool)
        .await
        .unwrap();
    let stuck = journal();
    let write = |j: &Journal| std::fs::write(&path, serde_json::to_vec(j).unwrap()).unwrap();
    write(&Journal {
        state: State::Checking,
        ..stuck.clone()
    });
    refused("stopped while checking").await;

    // As the live case: the database is back, the journal still names its dump.
    let dump = std::fs::read_dir(w.settings.home.join("backups"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    write(&Journal {
        dump: dump.clone(),
        ..stuck.clone()
    });
    abandon(&w.settings).await.unwrap();
    let ended = journal();
    assert_eq!(ended.state, State::RolledBack);
    assert_eq!(
        ended.reason,
        format!(
            "{}; the rollback's start failed; ended with `b42 deploy --abandon`",
            stuck.reason
        )
    );
    assert_eq!(held().await, None);
    assert!(dump.exists() && ended.dump == dump, "the dump is kept");
    assert_eq!(w.current(), old);
    assert_eq!(
        w.scalar("select count(*) from deploys where state = 'rolled_back'")
            .await,
        1
    );
    let log =
        std::fs::read_to_string(w.settings.home.join(format!("deploys/{}.log", ended.id))).unwrap();
    assert!(log.contains("start it with `b42 up`"), "{log}");

    // An ended journal: nothing to abandon.
    let before = std::fs::read(&path).unwrap();
    abandon(&w.settings).await.unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    w.done().await;
}
