//! SYS-137 (ADR-0059): `b42 install <sha>` end to end. Releases are small `b42` and `b42d`
//! scripts; the database is one of its own, dumped and restored as a deploy does it. No herdr,
//! no live system.
//!
//! `pg_dump` runs in `$B42_TEST_DB_CONTAINER`, else in compose's `test-db`. Without that
//! container each test runs again in a process of its own with a stand-in `docker` first on
//! `PATH`, which runs the host's `psql`, `pg_dump` and `pg_restore`. Without those too the
//! tests say so and pass.

use b42::deploy::{Journal, Settings, State, deploy, journal_path};
use b42::install::install;
use b42::release;
use b42_inbox::Notifier;
use serde_json::Value;
use sqlx::postgres::PgConnectOptions;
use sqlx::{Connection, Executor, PgConnection, PgPool};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

struct Quiet;

impl Notifier for Quiet {
    fn notify(&self, _: &str, _: &str) {}
}

/// Set on the run of a test that has the stand-in `docker`.
const CHILD: &str = "B42_INSTALL_TEST_CHILD";
/// A container that no `docker` has: a backup taken "in" it fails.
const NO_CONTAINER: &str = "b42-no-such-container";

const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const C: &str = "cccccccccccccccccccccccccccccccccccccccc";

fn script(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn base_url() -> String {
    std::env::var("B42_TEST_DATABASE_URL").expect("B42_TEST_DATABASE_URL")
}

/// The container to use in the test `test`; `None` when there is nothing more to do here.
fn container(test: &str) -> Option<String> {
    if std::env::var_os(CHILD).is_some() {
        return Some("stand-in".into());
    }
    let name = std::env::var("B42_TEST_DB_CONTAINER");
    let set = name.is_ok();
    let name = name.unwrap_or_else(|_| "bureau42-v2-test-db-1".into());
    let there = Command::new("docker")
        .args(["exec", &name, "true"])
        .output()
        .is_ok_and(|o| o.status.success());
    assert!(there || !set, "B42_TEST_DB_CONTAINER {name} is not running");
    if there {
        return Some(name);
    }
    let tools = ["psql", "pg_dump", "pg_restore"].iter().all(|tool| {
        Command::new(tool)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    });
    if !tools {
        eprintln!("skipped: no container {name} and no Postgres tools");
        return None;
    }
    with_stand_in(test);
    None
}

/// Run the test `test` again with the stand-in `docker`; it must pass there.
fn with_stand_in(test: &str) {
    let url = base_url();
    let options: PgConnectOptions = url.parse().unwrap();
    let password = url
        .split_once("://")
        .and_then(|(_, rest)| rest.split_once('@'))
        .and_then(|(user, _)| user.split_once(':'))
        .map_or("", |(_, password)| password);
    let root = tempfile::tempdir().unwrap();
    script(
        &root.path().join("docker"),
        &format!(
            "#!/bin/sh\n\
             case \"$1\" in\n\
             exec)\n\
             shift; [ \"$1\" != -i ] || shift\n\
             [ \"$1\" != {NO_CONTAINER} ] || {{ echo 'no such container' >&2; exit 1; }}\n\
             shift\n\
             PGHOST='{}' PGPORT='{}' PGPASSWORD='{password}' exec \"$@\" ;;\n\
             ps | rm) exit 0 ;;\n\
             *) exit 1 ;;\n\
             esac\n",
            options.get_host(),
            options.get_port(),
        ),
    );
    let path = format!(
        "{}:{}",
        root.path().display(),
        std::env::var("PATH").unwrap()
    );
    let out = Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD, "1")
        .env("PATH", path)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The `b42` of a release. `up` runs `@UP@` and starts `current/b42d`. `down` stops it; the
/// first time it finds a daemon it notes the hold and the journal, ends the "last step" of that
/// daemon before the stop (`step_result`) and leaves `at_stop` after it.
const B42: &str = r#"#!/bin/sh
case "$1" in
up)
  [ -z "$B42_DEPLOY_WORKER" ] || exit 1
  # A test makes herdr unreachable: `up` fails, as the real one does then.
  [ ! -f "$B42_HOME/herdr-broken" ] || { echo "herdr cannot reach a pane it lists" >&2; exit 1; }
  sha=$(basename "$(cd "$B42_HOME/current" && pwd -P)")
  [ ! -f "$B42_HOME/deploys/journal.json" ] ||
    cp "$B42_HOME/deploys/journal.json" "$B42_HOME/journal-at-up-$sha.json"
  @UP@
  nohup "$B42_HOME/current/b42d" </dev/null >>"$B42_HOME/daemon.log" 2>&1 &
  echo $! >"$B42_HOME/daemon.pid" ;;
down)
  ps -o pgid= -p $$ >"$B42_HOME/down.pgid"
  if [ -f "$B42_HOME/daemon.pid" ]; then
    first=
    if [ ! -f "$B42_HOME/stopped-once" ]; then
      first=1
      : >"$B42_HOME/stopped-once"
      psql -Atc "select sha from deploy_hold" >"$B42_HOME/hold-at-stop"
      [ ! -f "$B42_HOME/deploys/journal.json" ] ||
        cp "$B42_HOME/deploys/journal.json" "$B42_HOME/journal-at-stop.json"
      psql -qc "create table if not exists step_result ()"
    fi
    pid=$(cat "$B42_HOME/daemon.pid"); kill "$pid" 2>/dev/null
    while kill -0 "$pid" 2>/dev/null; do sleep 0.1; done
    rm "$B42_HOME/daemon.pid"
    [ -z "$first" ] || psql -qc "create table if not exists at_stop ()"
  fi ;;
esac
exit 0
"#;

/// A healthy `b42d`: it applies its migration, notes the hold, then beats as its release.
const HEALTHY: &str = r#"#!/bin/sh
@MIGRATE@
sha=$(basename "$(cd "$(dirname "$0")" && pwd -P)")
psql -Atc "select sha from deploy_hold" >"$B42_HOME/hold-seen-by-$sha"
while :; do
  psql -qc "insert into daemon_heartbeat (id, at, sha) values (1, now(), '$sha')
    on conflict (id) do update set at = now(), sha = '$sha'"
  sleep 0.3
done
"#;

/// A `b42d` that migrates and never beats.
const SILENT: &str = r#"#!/bin/sh
@MIGRATE@
sha=$(basename "$(cd "$(dirname "$0")" && pwd -P)")
psql -Atc "select sha from deploy_hold" >"$B42_HOME/hold-seen-by-$sha"
exec sleep 600
"#;

/// A `b42d` that starts no daemon.
const EXITS: &str = "#!/bin/sh\necho 'no config' >&2\nexit 1\n";

/// SQL that applies migration `n` once, as sqlx records it, creating table `m<n>`.
fn migration(n: u32) -> String {
    format!(
        "psql -qc \"create table if not exists m{n} (); insert into _sqlx_migrations \
         (version, description, success, checksum, execution_time) \
         values ({n}, 'fake', true, ''::bytea, 0) on conflict do nothing\""
    )
}

struct World {
    _root: tempfile::TempDir,
    settings: Settings,
    pool: PgPool,
    admin: PgConnectOptions,
    db: String,
    container: String,
    built: PathBuf,
}

impl World {
    async fn new(tag: &str, container: String) -> World {
        let admin: PgConnectOptions = base_url().parse().unwrap();
        let db = format!("b42_install_{tag}_{}", std::process::id());
        let mut c = PgConnection::connect_with(&admin).await.unwrap();
        c.execute(format!("create database {db}").as_str())
            .await
            .unwrap();
        let options = admin.clone().database(&db);
        let pool = b42_store::connect_with(options.clone()).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();

        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let built = root.path().join("built");
        let settings = Settings {
            home,
            database: options,
            env: Vec::new(),
            container: container.clone(),
            cargo: "false".into(),
            source: None,
            self_repo: None,
            wait_limit: Duration::from_secs(600),
            health_limit: Duration::from_secs(10),
            poll: Duration::from_millis(200),
        };
        World {
            _root: root,
            settings,
            pool,
            admin,
            db,
            container,
            built,
        }
    }

    fn home(&self) -> &Path {
        &self.settings.home
    }

    /// A built release `sha` whose `up` runs `up` first and whose daemon is `b42d`.
    fn release_with(&self, sha: &str, up: &str, b42d: &str, migrate: &str) {
        let psql = format!(
            "#!/bin/sh\npsql() {{ docker exec {} psql -U postgres -v ON_ERROR_STOP=1 -d {} \
             \"$@\"; }}\n",
            self.container, self.db
        );
        let b42 = B42.replace("#!/bin/sh\n", &psql).replace("@UP@", up);
        let b42d = b42d
            .replace("#!/bin/sh\n", &psql)
            .replace("@MIGRATE@", migrate);
        let from = self.built.join(sha);
        script(&from.join("b42"), &b42);
        script(&from.join("b42d"), &b42d);
        release::install(self.home(), sha, &from).unwrap();
    }

    fn release(&self, sha: &str, b42d: &str, migrate: &str) {
        self.release_with(sha, "true", b42d, migrate);
    }

    /// Point `current` at `sha`, start it and wait for its heartbeat.
    async fn running(&self, sha: &str) {
        release::switch(self.home(), sha).unwrap();
        self.up();
        self.beats(sha).await;
    }

    fn up(&self) {
        let status = Command::new(self.home().join("current/b42"))
            .arg("up")
            .env("B42_HOME", self.home())
            .stdin(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
    }

    fn pid(&self) -> String {
        std::fs::read_to_string(self.home().join("daemon.pid")).unwrap()
    }

    /// Kill the daemon as a crash would: nothing of `down` runs.
    fn kill_daemon(&self) {
        let pid = self.pid().trim().to_owned();
        let status = Command::new("sh")
            .args([
                "-c",
                "kill \"$1\"; while kill -0 \"$1\" 2>/dev/null; do sleep 0.1; done",
                "sh",
                &pid,
            ])
            .status()
            .unwrap();
        assert!(status.success());
        std::fs::remove_file(self.home().join("daemon.pid")).unwrap();
    }

    fn note(&self, name: &str) -> String {
        std::fs::read_to_string(self.home().join(name))
            .unwrap_or_else(|e| panic!("{name}: {e}"))
            .trim()
            .to_owned()
    }

    fn json(&self, name: &str) -> Value {
        serde_json::from_str(&self.note(name)).unwrap()
    }

    fn journal(&self) -> Journal {
        serde_json::from_slice(&std::fs::read(journal_path(self.home())).unwrap()).unwrap()
    }

    fn current(&self) -> String {
        release::current_sha(self.home()).unwrap()
    }

    fn dumps(&self) -> Vec<PathBuf> {
        let Ok(dir) = std::fs::read_dir(self.home().join("backups")) else {
            return Vec::new();
        };
        dir.map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "dump"))
            .collect()
    }

    /// What the dump holds, as `pg_restore -l` lists it.
    fn listing(&self, dump: &Path) -> String {
        let out = Command::new("docker")
            .args(["exec", "-i", &self.container, "pg_restore", "-l"])
            .stdin(std::fs::File::open(dump).unwrap())
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// A dump of the database as it is now.
    fn dump_now(&self) -> PathBuf {
        let out = Command::new("docker")
            .args(["exec", &self.container, "pg_dump", "-U", "postgres", "-Fc"])
            .arg(&self.db)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let path = self.home().join("before.dump");
        std::fs::write(&path, out.stdout).unwrap();
        path
    }

    async fn versions(&self) -> String {
        sqlx::query_scalar(
            "select string_agg(version::text, ',' order by version) from _sqlx_migrations",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    /// The journal of the deploy (or, `by_hand`, the install) of `sha` from `A` that died in
    /// `state`, with its row and its hold.
    async fn died(&self, sha: &str, state: State, dump: &Path, by_hand: bool) {
        let j = Journal {
            id: 1,
            sha: sha.into(),
            prev: A.into(),
            state,
            reason: "crash".into(),
            dump: dump.to_path_buf(),
            versions: self.versions().await,
            migrates: false,
        };
        let mut value = serde_json::to_value(&j).unwrap();
        if by_hand {
            value["by_hand"] = Value::Bool(true);
        }
        std::fs::create_dir_all(self.home().join("deploys")).unwrap();
        std::fs::write(
            journal_path(self.home()),
            serde_json::to_vec(&value).unwrap(),
        )
        .unwrap();
        sqlx::query(
            "insert into deploys (id, sha, prev_sha, state, reason, migrates) \
             values (1, $1, $2, $3, '', false) \
             on conflict (id) do update set sha = excluded.sha, state = excluded.state",
        )
        .bind(sha)
        .bind(A)
        .bind(state.as_str())
        .execute(&self.pool)
        .await
        .unwrap();
        b42_store::hold::set(&self.pool, sha).await.unwrap();
    }

    async fn row_of_the_dead(&self) -> String {
        sqlx::query_scalar("select state from deploys where id = 1")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn install(&self, sha: &str) -> State {
        install(&self.settings, sha, &Quiet).await.unwrap()
    }

    async fn table(&self, name: &str) -> bool {
        sqlx::query_scalar("select to_regclass($1) is not null")
            .bind(name)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn database_exists(&self, name: &str) -> bool {
        sqlx::query_scalar("select exists (select 1 from pg_database where datname = $1)")
            .bind(name)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn held(&self) -> Option<String> {
        b42_store::hold::held(&self.pool).await.unwrap()
    }

    async fn exceptions(&self) -> Vec<String> {
        sqlx::query_scalar("select body from inbox_items where kind = 'exception'")
            .fetch_all(&self.pool)
            .await
            .unwrap()
    }

    /// `current` is `sha`, nothing is held, and the daemon of `sha` beats.
    async fn runs(&self, sha: &str) {
        assert_eq!(self.current(), sha);
        assert_eq!(self.held().await, None, "the hold is lifted");
        self.beats(sha).await;
    }

    /// Wait for a new heartbeat of `sha`.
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

    /// `b42 install <sha>`, the command itself.
    fn command(&self, sha: &str) -> Output {
        let url = base_url();
        let (server, _) = url.rsplit_once('/').unwrap();
        let mut c = Command::new(env!("CARGO_BIN_EXE_b42"));
        c.args(["install", sha])
            .env("B42_HOME", self.home())
            .env("B42_DATABASE_URL", format!("{server}/{}", self.db))
            .env("B42_DB_CONTAINER", &self.container)
            .env("B42_CONFIG", self.home().join("no-config.toml"))
            .env("XDG_CONFIG_HOME", self.home().join("xdg"))
            .env_remove("B42_DEPLOY_WORKER")
            .env_remove("B42_SUPERVISED")
            .stdin(Stdio::null());
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("HERDR_") {
                c.env_remove(name);
            }
        }
        c.output().unwrap()
    }

    async fn done(self) {
        if self.home().join("daemon.pid").exists() {
            self.kill_daemon();
        }
        self.pool.close().await;
        let mut c = PgConnection::connect_with(&self.admin).await.unwrap();
        for db in ["", "_try", "_restore", "_failed"] {
            c.execute(format!("drop database if exists {}{db} with (force)", self.db).as_str())
                .await
                .unwrap();
        }
    }
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[tokio::test]
async fn a_good_install_goes_live_with_a_backup_taken_after_the_stop() {
    let Some(container) = container("a_good_install_goes_live_with_a_backup_taken_after_the_stop")
    else {
        return;
    };
    let w = World::new("good", container).await;
    w.release(A, HEALTHY, "true");
    w.release(B, HEALTHY, "true");
    w.running(A).await;

    assert_eq!(w.install(B).await, State::Done);

    w.runs(B).await;
    // The hold and the journal were there before anything stopped, and the hold stayed until
    // the new build beat.
    assert_eq!(w.note("hold-at-stop"), B);
    assert_eq!(w.note(&format!("hold-seen-by-{B}")), B);
    assert_eq!(w.json("journal-at-stop.json")["by_hand"], true);
    // `current` moved only with a backup in the journal.
    let at_up = w.json(&format!("journal-at-up-{B}.json"));
    assert_eq!(at_up["by_hand"], true);
    let dumps = w.dumps();
    assert_eq!(dumps.len(), 1, "{dumps:?}");
    assert_eq!(at_up["dump"], dumps[0].to_str().unwrap());
    let listing = w.listing(&dumps[0]);
    assert!(
        listing.contains("at_stop"),
        "the backup was taken before the daemon had stopped: {listing}"
    );
    assert!(!w.database_exists(&format!("{}_try", w.db)).await);
    let j = w.journal();
    assert_eq!((j.sha.as_str(), j.prev.as_str()), (B, A));
    assert_eq!(j.state, State::Done);
    let state: String = sqlx::query_scalar("select state from deploys where id = $1")
        .bind(j.id)
        .fetch_one(&w.pool)
        .await
        .unwrap();
    assert_eq!(state, "done");
    assert!(w.exceptions().await.is_empty());
    w.done().await;
}

#[tokio::test]
async fn a_hand_install_of_a_bad_build_goes_back() {
    let Some(container) = container("a_hand_install_of_a_bad_build_goes_back") else {
        return;
    };
    let w = World::new("bad", container).await;
    w.release(A, HEALTHY, "true");
    w.release(B, EXITS, "true");
    w.running(A).await;

    assert_eq!(w.install(B).await, State::RolledBack);

    w.runs(A).await;
    let raised = w.exceptions().await;
    assert_eq!(raised.len(), 1, "{raised:?}");
    assert!(raised[0].contains("no heartbeat"), "{}", raised[0]);
    assert_eq!(w.journal().state, State::RolledBack);
    assert_eq!(w.dumps().len(), 1, "the backup is kept");
    w.done().await;
}

#[tokio::test]
async fn going_back_after_a_migration_loses_no_work() {
    let Some(container) = container("going_back_after_a_migration_loses_no_work") else {
        return;
    };
    let w = World::new("work", container).await;
    w.release(A, HEALTHY, "true");
    w.release(B, SILENT, &migration(9001));
    w.running(A).await;
    assert!(!w.table("step_result").await);

    assert_eq!(w.install(B).await, State::RolledBack);

    w.runs(A).await;
    assert!(
        w.table("step_result").await,
        "the result of the step that ended before the stop is lost"
    );
    assert!(!w.table("m9001").await, "the backup is back");
    assert_eq!(
        w.note(&format!("hold-seen-by-{B}")),
        B,
        "no step or merge may start while the new build runs"
    );
    w.done().await;
}

#[tokio::test]
async fn an_install_does_not_wait_for_running_work() {
    let Some(container) = container("an_install_does_not_wait_for_running_work") else {
        return;
    };
    let w = World::new("nowait", container).await;
    w.release(A, HEALTHY, "true");
    w.release(B, HEALTHY, "true");
    w.running(A).await;
    sqlx::query(
        "with r as (insert into repos (name, github) values ('r', 'o/r') returning id) \
         insert into queue_entries (repo_id, pr_number, branch, state) \
         select id, 1, 'b', 'checking' from r",
    )
    .execute(&w.pool)
    .await
    .unwrap();

    // The wait limit of these settings is 10 minutes.
    let state = tokio::time::timeout(Duration::from_secs(60), w.install(B))
        .await
        .expect("the install waits for the work");

    assert_eq!(state, State::Done);
    w.runs(B).await;
    w.done().await;
}

#[tokio::test]
async fn the_running_commit_is_backed_up_and_restarted() {
    let Some(container) = container("the_running_commit_is_backed_up_and_restarted") else {
        return;
    };
    let w = World::new("same", container).await;
    w.release(A, HEALTHY, "true");
    w.running(A).await;
    let before = w.pid();

    assert_eq!(w.install(A).await, State::Done);

    w.runs(A).await;
    assert_ne!(w.pid(), before, "the daemon was not restarted");
    let dumps = w.dumps();
    assert_eq!(dumps.len(), 1, "{dumps:?}");
    assert!(w.listing(&dumps[0]).contains("at_stop"));
    w.done().await;
}

#[tokio::test]
async fn an_install_is_refused_while_the_deploy_lock_is_held() {
    let Some(container) = container("an_install_is_refused_while_the_deploy_lock_is_held") else {
        return;
    };
    let w = World::new("locked", container).await;
    w.release(A, HEALTHY, "true");
    w.release(B, HEALTHY, "true");
    w.running(A).await;
    let before = w.pid();
    let lock = std::fs::File::create(w.home().join("deploy.lock")).unwrap();
    lock.try_lock().unwrap();

    let e = install(&w.settings, B, &Quiet).await.unwrap_err();

    assert!(e.to_string().contains("another deploy runs"), "{e}");
    assert_eq!(w.pid(), before);
    assert_eq!(w.current(), A);
    assert_eq!(w.held().await, None);
    assert!(!journal_path(w.home()).exists());
    assert!(w.dumps().is_empty());
    lock.unlock().unwrap();
    w.done().await;
}

#[tokio::test]
async fn a_release_that_is_not_built_is_refused_and_nothing_stops() {
    let Some(container) = container("a_release_that_is_not_built_is_refused_and_nothing_stops")
    else {
        return;
    };
    let w = World::new("unbuilt", container).await;
    w.release(A, HEALTHY, "true");
    w.running(A).await;
    let before = w.pid();

    let e = install(&w.settings, B, &Quiet).await.unwrap_err();

    assert!(e.to_string().contains(&B[..7]), "{e}");
    assert_eq!(w.pid(), before);
    assert_eq!(w.current(), A);
    assert_eq!(w.held().await, None);
    assert!(w.dumps().is_empty());
    w.done().await;
}

#[tokio::test]
async fn a_leftover_rehearsal_is_removed() {
    let Some(container) = container("a_leftover_rehearsal_is_removed") else {
        return;
    };
    let w = World::new("leftover", container).await;
    w.release(A, HEALTHY, "true");
    w.release(B, HEALTHY, "true");
    w.running(A).await;
    let folder = w.home().join("rehearsal");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("live.dump"), "rows").unwrap();

    assert_eq!(w.install(B).await, State::Done);

    assert!(!folder.exists(), "the leftover rehearsal is still there");
    w.runs(B).await;
    w.done().await;
}

#[tokio::test]
async fn a_backup_that_fails_starts_the_old_release_and_lifts_the_hold() {
    let Some(container) =
        container("a_backup_that_fails_starts_the_old_release_and_lifts_the_hold")
    else {
        return;
    };
    let mut w = World::new("nodump", container).await;
    w.release(A, HEALTHY, "true");
    w.release(B, HEALTHY, "true");
    w.running(A).await;
    // The releases keep the real container; only the backup of the install has none.
    w.settings.container = NO_CONTAINER.into();

    assert_eq!(w.install(B).await, State::Failed);

    w.runs(A).await;
    assert_eq!(w.note("hold-at-stop"), B, "it failed before the stop");
    assert!(!w.home().join(format!("hold-seen-by-{B}")).exists());
    assert_eq!(w.journal().state, State::Failed);
    w.done().await;
}

#[tokio::test]
async fn a_backup_that_does_not_restore_starts_the_old_release_and_lifts_the_hold() {
    let Some(container) =
        container("a_backup_that_does_not_restore_starts_the_old_release_and_lifts_the_hold")
    else {
        return;
    };
    let w = World::new("norestore", container).await;
    w.release(A, HEALTHY, "true");
    w.release(B, HEALTHY, "true");
    w.running(A).await;
    // Dumps well; its restore into another database fails.
    w.pool
        .execute(
            format!(
                "create function public.only_live() returns int language plpgsql as \
                 $$ begin if current_database() <> '{}' then raise exception 'not live'; end if; \
                 return 1; end $$; \
                 create materialized view public.only_live_view as select public.only_live() as x;",
                w.db
            )
            .as_str(),
        )
        .await
        .unwrap();

    assert_eq!(w.install(B).await, State::Failed);

    w.runs(A).await;
    assert_eq!(w.note("hold-at-stop"), B, "it failed before the stop");
    assert!(
        !w.home().join(format!("hold-seen-by-{B}")).exists(),
        "`current` moved without a checked backup"
    );
    assert_eq!(w.journal().state, State::Failed);
    assert!(!w.database_exists(&format!("{}_try", w.db)).await);
    w.done().await;
}

#[tokio::test]
async fn an_old_release_that_does_not_come_up_either_keeps_the_backup_and_the_hold() {
    let Some(container) =
        container("an_old_release_that_does_not_come_up_either_keeps_the_backup_and_the_hold")
    else {
        return;
    };
    let w = World::new("neither", container).await;
    w.release(A, HEALTHY, "true");
    w.release(B, HEALTHY, "true");
    w.running(A).await;
    std::fs::write(w.home().join("herdr-broken"), "").unwrap();

    let e = install(&w.settings, B, &Quiet).await.unwrap_err();

    assert!(e.to_string().contains("the rollback failed too"), "{e}");
    assert_eq!(w.journal().state, State::RollingBack);
    assert_eq!(w.held().await, Some(B.into()));
    assert_eq!(w.dumps().len(), 1);
    assert_eq!(w.current(), A);

    // Once herdr answers, the next run finishes it.
    std::fs::remove_file(w.home().join("herdr-broken")).unwrap();
    assert_eq!(
        deploy(&w.settings, Some(B), &Quiet).await.unwrap(),
        State::RolledBack
    );
    w.runs(A).await;
    w.done().await;
}

#[tokio::test]
async fn a_dead_deploy_that_had_not_switched_is_ended() {
    let Some(container) = container("a_dead_deploy_that_had_not_switched_is_ended") else {
        return;
    };
    let w = World::new("early", container).await;
    w.release(A, HEALTHY, "true");
    w.release(B, HEALTHY, "true");
    w.release(C, HEALTHY, "true");
    w.running(A).await;
    let trial = format!("{}_try", w.db);

    for state in [State::Building, State::Waiting, State::Backup, State::Trial] {
        w.died(B, state, Path::new(""), false).await;
        let mut c = PgConnection::connect_with(&w.admin).await.unwrap();
        c.execute(format!("create database {trial}").as_str())
            .await
            .unwrap();

        assert_eq!(w.install(C).await, State::Done, "{state:?}");

        w.runs(C).await;
        assert!(!w.database_exists(&trial).await, "{state:?}");
        assert_eq!(w.row_of_the_dead().await, "failed", "{state:?}");
        assert_eq!(w.journal().sha, C);

        // Back to `A` for the next round.
        w.kill_daemon();
        w.running(A).await;
    }
    w.done().await;
}

#[tokio::test]
async fn a_dead_deploy_whose_new_build_beats_is_closed_as_done() {
    let Some(container) = container("a_dead_deploy_whose_new_build_beats_is_closed_as_done") else {
        return;
    };
    let w = World::new("healthy", container).await;
    w.release(A, HEALTHY, "true");
    w.release(B, HEALTHY, "true");
    w.release(C, HEALTHY, "true");
    w.running(A).await;
    let dump = w.dump_now();
    w.kill_daemon();
    w.running(B).await;
    w.died(B, State::Checking, &dump, false).await;
    w.pool.execute("create table work_since ()").await.unwrap();

    assert_eq!(w.install(C).await, State::Done);

    w.runs(C).await;
    assert_eq!(w.row_of_the_dead().await, "done");
    assert!(w.table("work_since").await, "the old dump was restored");
    assert_eq!(w.journal().prev, B);
    w.done().await;
}

#[tokio::test]
async fn a_dead_deploy_that_had_switched_is_rolled_back_first() {
    let Some(container) = container("a_dead_deploy_that_had_switched_is_rolled_back_first") else {
        return;
    };
    let w = World::new("switched", container).await;
    w.release(A, HEALTHY, "true");
    w.release(B, SILENT, &migration(9001));
    w.release(C, HEALTHY, "true");

    for state in [State::Switching, State::Checking, State::RollingBack] {
        w.running(A).await;
        let dump = w.dump_now();
        w.kill_daemon();
        w.died(B, state, &dump, false).await;
        release::switch(w.home(), B).unwrap();
        w.up();
        for _ in 0..300 {
            if w.table("m9001").await {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(w.table("m9001").await);

        assert_eq!(w.install(C).await, State::Done, "{state:?}");

        w.runs(C).await;
        assert!(!w.table("m9001").await, "{state:?}: not restored");
        assert_eq!(w.row_of_the_dead().await, "rolled_back", "{state:?}");
        assert_eq!(w.journal().prev, A, "{state:?}: `current` went back");
        w.kill_daemon();
    }
    w.done().await;
}

#[tokio::test]
async fn a_dead_deploy_between_the_two_renames_is_finished_first() {
    let Some(container) = container("a_dead_deploy_between_the_two_renames_is_finished_first")
    else {
        return;
    };
    let w = World::new("renames", container).await;
    w.release(A, HEALTHY, "true");
    w.release(B, HEALTHY, "true");
    w.release(C, HEALTHY, "true");
    w.running(A).await;
    let dump = w.dump_now();
    w.kill_daemon();
    w.died(B, State::RollingBack, &dump, false).await;
    release::switch(w.home(), B).unwrap();
    // The live database is gone; its restored backup waits for its name.
    let mut c = PgConnection::connect_with(&w.admin).await.unwrap();
    let db = &w.db;
    sqlx::query("select pg_terminate_backend(pid) from pg_stat_activity where datname = $1")
        .bind(db)
        .execute(&mut c)
        .await
        .unwrap();
    c.execute(format!("alter database {db} rename to {db}_restore").as_str())
        .await
        .unwrap();

    assert_eq!(w.install(C).await, State::Done);

    w.runs(C).await;
    assert_eq!(w.row_of_the_dead().await, "rolled_back");
    assert_eq!(w.journal().prev, A);
    w.done().await;
}

/// ADR-0059 "Crash points": `switching` with `current` old, stopped or not.
#[tokio::test]
async fn an_install_that_died_before_the_switch_goes_on_from_the_stop() {
    let Some(container) = container("an_install_that_died_before_the_switch_goes_on_from_the_stop")
    else {
        return;
    };
    let w = World::new("crash_stop", container).await;
    w.release(A, HEALTHY, "true");
    w.release(B, HEALTHY, "true");

    for (by_deploy, stopped) in [(true, false), (true, true), (false, false), (false, true)] {
        let case = format!("by deploy {by_deploy}, stopped {stopped}");
        w.running(A).await;
        w.died(B, State::Switching, Path::new(""), true).await;
        if stopped {
            w.kill_daemon();
        }
        for dump in w.dumps() {
            std::fs::remove_file(dump).unwrap();
        }
        let _ = std::fs::remove_file(w.home().join(format!("journal-at-up-{B}.json")));

        let state = if by_deploy {
            deploy(&w.settings, Some(B), &Quiet).await.unwrap()
        } else {
            w.install(B).await
        };

        assert_eq!(state, State::Done, "{case}");
        w.runs(B).await;
        // `current` moved only with a backup in the journal.
        let at_up = w.json(&format!("journal-at-up-{B}.json"));
        assert_eq!(at_up["by_hand"], true, "{case}");
        let dump = at_up["dump"].as_str().unwrap();
        assert!(
            !dump.is_empty() && Path::new(dump).is_file(),
            "{case}: switched without a backup: {dump:?}"
        );
        w.kill_daemon();
    }
    w.done().await;
}

/// ADR-0059 "Crash points": `switching` with `current` new: the backup is checked.
#[tokio::test]
async fn an_install_that_died_after_the_switch_is_started_and_checked() {
    let Some(container) = container("an_install_that_died_after_the_switch_is_started_and_checked")
    else {
        return;
    };
    let w = World::new("crash_start", container).await;
    w.release(A, HEALTHY, "true");
    w.release(B, HEALTHY, "true");

    for by_deploy in [true, false] {
        w.running(A).await;
        let dump = w.dump_now();
        w.kill_daemon();
        w.died(B, State::Switching, &dump, true).await;
        release::switch(w.home(), B).unwrap();

        let state = if by_deploy {
            deploy(&w.settings, Some(B), &Quiet).await.unwrap()
        } else {
            w.install(B).await
        };

        assert_eq!(state, State::Done, "by deploy {by_deploy}");
        w.runs(B).await;
        w.kill_daemon();
    }
    w.done().await;
}

/// ADR-0059 "Crash points": `checking` and `rolling_back` as for a deploy.
#[tokio::test]
async fn an_install_that_died_while_checking_or_rolling_back_is_finished() {
    let Some(container) =
        container("an_install_that_died_while_checking_or_rolling_back_is_finished")
    else {
        return;
    };
    let w = World::new("crash_back", container).await;
    w.release(A, HEALTHY, "true");
    w.release(B, SILENT, &migration(9001));
    w.release(C, HEALTHY, "true");

    for (state, by_deploy) in [
        (State::Checking, true),
        (State::Checking, false),
        (State::RollingBack, true),
        (State::RollingBack, false),
    ] {
        let case = format!("{state:?}, by deploy {by_deploy}");
        w.running(A).await;
        let dump = w.dump_now();
        w.kill_daemon();
        w.died(B, state, &dump, true).await;
        release::switch(w.home(), B).unwrap();
        w.up();
        for _ in 0..300 {
            if w.table("m9001").await {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(w.table("m9001").await);

        if by_deploy {
            let ended = deploy(&w.settings, Some(B), &Quiet).await.unwrap();
            assert_eq!(ended, State::RolledBack, "{case}");
            w.runs(A).await;
        } else {
            // It finishes the dead one and then does its own.
            assert_eq!(w.install(C).await, State::Done, "{case}");
            w.runs(C).await;
            assert_eq!(w.journal().prev, A, "{case}");
            assert_eq!(w.row_of_the_dead().await, "rolled_back", "{case}");
        }
        assert!(!w.table("m9001").await, "{case}: not restored");
        w.kill_daemon();
    }
    w.done().await;
}

#[tokio::test]
async fn the_command_installs_in_a_session_of_its_own() {
    let Some(container) = container("the_command_installs_in_a_session_of_its_own") else {
        return;
    };
    let w = World::new("command", container).await;
    w.release(A, HEALTHY, "true");
    w.release(B, HEALTHY, "true");
    w.running(A).await;

    let out = w.command(B);

    assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    w.runs(B).await;
    // Safety: `getpgrp` takes and touches nothing.
    let own = unsafe { libc::getpgrp() };
    assert_ne!(
        w.note("down.pgid"),
        own.to_string(),
        "stopping herdr could stop the install"
    );
    w.done().await;
}

#[tokio::test]
async fn the_command_of_a_bad_build_fails_and_says_why() {
    let Some(container) = container("the_command_of_a_bad_build_fails_and_says_why") else {
        return;
    };
    let w = World::new("command_bad", container).await;
    w.release(A, HEALTHY, "true");
    // Its `up` starts no daemon and says so: no 2 minutes to wait.
    w.release_with(B, "exit 1", HEALTHY, "true");
    w.running(A).await;

    let out = w.command(B);

    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(said(&out).contains("b42 up failed"), "{}", said(&out));
    w.runs(A).await;
    assert_eq!(w.exceptions().await.len(), 1);
    w.done().await;
}

#[test]
fn the_readme_documents_b42_install_under_deploy() {
    let readme =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md")).unwrap();
    let deploy = readme
        .split_once("\n### Deploy\n")
        .expect("README has a Deploy section")
        .1;
    let deploy = deploy.split("\n### ").next().unwrap();
    let deploy = deploy.split("\n## ").next().unwrap();
    assert!(deploy.contains("b42 install"), "{deploy}");
}

/// #199: a deploy that died while rehearsing is given up by an install too.
#[tokio::test]
async fn an_install_ends_a_deploy_that_died_while_rehearsing() {
    let Some(container) = container("an_install_ends_a_deploy_that_died_while_rehearsing") else {
        return;
    };
    let w = World::new("rehearsing", container).await;
    w.release(A, HEALTHY, "true");
    w.release(B, HEALTHY, "true");
    w.release(C, HEALTHY, "true");
    w.running(A).await;
    w.died(B, State::Building, Path::new(""), false).await;
    // A rehearsal comes before the hold.
    b42_store::hold::lift(&w.pool).await.unwrap();
    let mut journal = w.json("deploys/journal.json");
    journal["state"] = Value::String("rehearsing".into());
    std::fs::write(
        journal_path(w.home()),
        serde_json::to_vec(&journal).unwrap(),
    )
    .unwrap();
    sqlx::query("update deploys set state = 'rehearsing' where id = 1")
        .execute(&w.pool)
        .await
        .unwrap();
    let folder = w.home().join("rehearsal");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("live.dump"), "rows").unwrap();

    assert_eq!(w.install(C).await, State::Done);

    w.runs(C).await;
    assert!(!folder.exists(), "the leftover rehearsal is still there");
    assert_eq!(w.row_of_the_dead().await, "failed");
    assert_eq!(w.journal().prev, A);
    w.done().await;
}
