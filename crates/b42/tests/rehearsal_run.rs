//! SYS-132, SYS-133, SYS-135, SYS-136 (arc42 06): the whole rehearsal, old, new and old again.
//! The releases are small shell scripts whose daemon beats into the rehearsal's database. No
//! herdr, no live system.
//!
//! `docker` is a script put first on `PATH` of a child run of this test binary. It notes every
//! call. With the container of the test database (`$B42_TEST_DB_CONTAINER`, else compose's
//! `test-db`) it hands the call to Docker. Without it, it makes each "container" a Postgres
//! server of its own with the local `initdb`. With neither the tests say so and pass.

mod common;

use b42::rehearsal::{Failure, Limits, Rehearsal};
use b42::release;
use b42::target::{Environment, Target};
use sqlx::postgres::PgConnectOptions;
use sqlx::{Connection, Executor, PgConnection};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Set on the child run; a folder for the fake `docker` and for what the scripts note.
const NOTES: &str = "B42_REHEARSAL_RUN_NOTES";
/// The real `docker`, when the test database's container is there.
const REAL: &str = "B42_REHEARSAL_RUN_DOCKER";

const OLD: &str = "1111111111111111111111111111111111111111";
const NEW: &str = "2222222222222222222222222222222222222222";

const STEPS: [&str; 10] = [
    "database",
    "dump",
    "restore",
    "empty",
    "start old",
    "stop old",
    "start new",
    "stop new",
    "start old again",
    "remove",
];

/// `b42 up` of a build: starts `current/b42d` and returns, as the real one does.
const UP: &str = r#"nohup "$B42_HOME/current/b42d" </dev/null >>"$B42_HOME/daemon.log" 2>&1 &"#;

/// `b42 up` that leaves long logs behind and starts nothing.
const NO_DAEMON: &str = r#"for i in $(seq -w 1 500); do
      echo "daemon-line-$i" >>"$B42_HOME/daemon.log"
      echo "server-line-$i" >>"$B42_HOME/herdr/server.log"
    done"#;

/// `down` only asks the daemon to end: whoever stops it has to wait for the daemon lock.
const B42: &str = r#"#!/bin/sh
echo "@BUILD@ $1 $B42_HOME" >>"@NOTES@/calls"
case "$1" in
  up)
    @UP@
    ;;
  down)
    if [ -f "$B42_HOME/daemon.pid" ]; then
      kill "$(cat "$B42_HOME/daemon.pid")" 2>/dev/null
      rm -f "$B42_HOME/daemon.pid"
    fi
    ;;
esac
exit 0
"#;

/// Holds the daemon lock while it runs, for a second after it is told to end, too.
const B42D: &str = r#"#!/bin/sh
exec 9>>"$B42_HOME/daemon.lock"
if ! flock -n 9; then
  echo "@BUILD@ found the daemon lock held" >>"@NOTES@/lock-held"
  exit 1
fi
trap 'sleep 1 9>&-; exit 0' TERM
echo $$ >"$B42_HOME/daemon.pid"
q() { @PSQL@ "$B42_DATABASE_URL" -v ON_ERROR_STOP=1 -qtAc "$1" 9>&-; }
repos=$(q "select count(*) from repos")
migrated=$(q "select to_regclass('public.m9001') is not null")
echo "@BUILD@ repos=$repos m9001=$migrated added=$ADDED" >>"@NOTES@/starts"
@FIRST@
while :; do
  q "insert into daemon_heartbeat (id, at, sha) values (1, now(), '@SHA@')
     on conflict (id) do update set at = now(), sha = '@SHA@'"
  sleep 0.2 9>&-
done
"#;

/// The new build's migration, as sqlx records it.
const MIGRATE: &str = r#"q "create table m9001 ();
  insert into _sqlx_migrations (version, description, success, checksum, execution_time)
  values (9001, 'fake', true, ''::bytea, 0)""#;

/// An old daemon refuses a database that holds a migration it does not know.
const REFUSE_UNKNOWN: &str = r#"if [ "$(q "select count(*) from _sqlx_migrations where version = 9001")" != 0 ]; then
  echo "the database has a migration that this build does not know" >&2
  exit 1
fi"#;

/// The fake `docker` when there is none: a "container" is a Postgres server of its own.
const FAKE_DOCKER: &str = r#"bin="@PGBIN@"
boxes="@NOTES@/boxes"
if ! getent passwd "$(id -u)" >/dev/null; then
  echo "postgres:x:$(id -u):$(id -g):postgres:@NOTES@:/bin/false" >"@NOTES@/passwd"
  echo "postgres:x:$(id -g):" >"@NOTES@/group"
  export NSS_WRAPPER_PASSWD="@NOTES@/passwd" NSS_WRAPPER_GROUP="@NOTES@/group"
  export LD_PRELOAD=libnss_wrapper.so
fi
case "$1" in
inspect) echo fake-image ;;
port) echo "127.0.0.1:@PORT@" ;;
run)
  shift
  name= label= user=
  while [ $# -gt 0 ]; do
    case "$1" in
      --name) name=$2; shift ;;
      --label) label=$2; shift ;;
      -e) case "$2" in POSTGRES_USER=*) user=${2#*=} ;; esac; shift ;;
    esac
    shift
  done
  box="$boxes/$name"
  mkdir -p "$box"
  echo "$label" >"$box/label"
  echo "$POSTGRES_PASSWORD" >"$box/password"
  "$bin/initdb" -D "$box/data" -U "$user" --auth=scram-sha-256 --pwfile="$box/password" \
    --no-sync --locale=C.UTF-8 --encoding=UTF8 >&2 || exit 1
  "$bin/pg_ctl" -D "$box/data" -l "$box/log" -w start >&2 \
    -o "-c port=@PORT@ -c listen_addresses=127.0.0.1 -c unix_socket_directories='' -c fsync=off" ||
    exit 1
  echo "$name" ;;
ps)
  label=
  for a; do case "$a" in label=*) label=${a#label=} ;; esac; done
  for box in "$boxes"/*; do
    [ -d "$box" ] && [ "$(cat "$box/label")" = "$label" ] && basename "$box"
  done
  exit 0 ;;
rm)
  shift
  for a; do
    case "$a" in -*) continue ;; esac
    "$bin/pg_ctl" -D "$boxes/$a/data" -m immediate -w stop >&2
    rm -rf "$boxes/$a"
  done ;;
exec)
  shift
  [ "$1" != -i ] || shift
  box=$1 program=$2
  shift 2
  if [ "$box" = the-live ]; then
    export PGHOST='@HOST@' PGPORT='@LIVEPORT@' PGPASSWORD='@PASSWORD@'
  else
    export PGHOST=127.0.0.1 PGPORT=@PORT@
    PGPASSWORD=$(cat "$boxes/$box/password") && export PGPASSWORD
  fi
  exec "$bin/$program" "$@" ;;
*) echo "the fake docker does not know: $*" >&2; exit 1 ;;
esac"#;

fn script(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// The folder of the newest local Postgres server programs.
fn pg_bin() -> Option<PathBuf> {
    std::fs::read_dir("/usr/lib/postgresql")
        .ok()?
        .flatten()
        .filter(|e| e.path().join("bin/initdb").is_file())
        .max_by_key(|e| e.file_name().to_string_lossy().parse::<u32>().unwrap_or(0))
        .map(|e| e.path().join("bin"))
}

fn live_container() -> String {
    std::env::var("B42_TEST_DB_CONTAINER").unwrap_or_else(|_| "bureau42-v2-test-db-1".into())
}

/// The first call of a test: run it again in a child with the noting `docker` first on `PATH`.
/// Returns the folder of the notes in that child, `None` in the parent.
fn in_child(name: &str) -> Option<PathBuf> {
    if let Some(notes) = std::env::var_os(NOTES) {
        return Some(notes.into());
    }
    let path = std::env::var_os("PATH").unwrap();
    let container = live_container();
    let there = Command::new("docker")
        .args(["exec", &container, "true"])
        .output()
        .is_ok_and(|o| o.status.success());
    assert!(
        there || std::env::var_os("B42_TEST_DB_CONTAINER").is_none(),
        "B42_TEST_DB_CONTAINER {container} is not running"
    );
    let real = there.then(|| {
        std::env::split_paths(&path)
            .map(|dir| dir.join("docker"))
            .find(|p| p.is_file())
            .expect("docker on PATH")
    });
    if real.is_none() && pg_bin().is_none() {
        eprintln!("skipped: neither the container {container} nor initdb");
        return None;
    }
    let notes = tempfile::tempdir().unwrap();
    let mut with_fake = std::ffi::OsString::from(notes.path().join("bin"));
    with_fake.push(":");
    with_fake.push(path);
    let mut child = Command::new(std::env::current_exe().unwrap());
    child
        .args([name, "--exact", "--nocapture", "--test-threads=1"])
        .env(NOTES, notes.path())
        .env("PATH", with_fake);
    match real {
        Some(real) => child.env(REAL, real),
        None => child.env_remove(REAL),
    };
    let out = child.output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    None
}

/// What the builds do differently from two healthy ones.
struct Builds {
    new_up: &'static str,
    old_first: &'static str,
    new_first: &'static str,
}

impl Default for Builds {
    fn default() -> Builds {
        Builds {
            new_up: UP,
            old_first: "",
            new_first: "",
        }
    }
}

/// The "live" instance: a home with both releases built and `current` at the old one, and a
/// database of its own with rows. Dropping it removes all a rehearsal may have left.
struct World {
    live: Target,
    notes: PathBuf,
    db: String,
    user: String,
    root: tempfile::TempDir,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.notes.join("rm-broken"));
        for id in self.containers() {
            let _ = Command::new("docker")
                .args(["rm", "-f", "-v", &id])
                .output();
        }
        for (pid, _) in common::under(&self.live.home) {
            let _ = Command::new("kill").args(["-KILL", &pid]).output();
        }
        if let Ok(pid) = std::fs::read_to_string(self.notes.join("hung")) {
            let _ = Command::new("kill").args(["-KILL", pid.trim()]).output();
        }
        let drop = format!("drop database if exists {} with (force)", self.db);
        let _ = Command::new("docker")
            .args(["exec", "-i", &self.live.container, "psql", "-U", &self.user])
            .args(["-d", "template1", "-c", &drop])
            .output();
    }
}

impl World {
    async fn new(notes: PathBuf, tag: &str, builds: Builds) -> World {
        let base = std::env::var("B42_TEST_DATABASE_URL").expect("B42_TEST_DATABASE_URL");
        let admin: PgConnectOptions = base.parse().unwrap();
        let db = format!("b42_run_{tag}_{}", std::process::id());
        let mut c = PgConnection::connect_with(&admin).await.unwrap();
        c.execute(format!("create database {db}").as_str())
            .await
            .unwrap();
        let options = admin.clone().database(&db);

        let real = std::env::var(REAL).ok();
        let (container, psql, backend) = match &real {
            Some(docker) => (
                live_container(),
                "psql".to_owned(),
                format!("exec \"{docker}\" \"$@\""),
            ),
            None => {
                let bin = pg_bin().unwrap();
                // A port that is free now, for the one rehearsal of this test.
                let port = std::net::TcpListener::bind("127.0.0.1:0")
                    .unwrap()
                    .local_addr()
                    .unwrap()
                    .port();
                let password = base
                    .split_once("://")
                    .and_then(|(_, rest)| rest.rsplit_once('@'))
                    .and_then(|(login, _)| login.split_once(':'))
                    .map(|(_, password)| password)
                    .expect("a password in B42_TEST_DATABASE_URL");
                let backend = FAKE_DOCKER
                    .replace("@PGBIN@", &bin.display().to_string())
                    .replace("@HOST@", admin.get_host())
                    .replace("@LIVEPORT@", &admin.get_port().to_string())
                    .replace("@PASSWORD@", password)
                    .replace("@PORT@", &port.to_string());
                (
                    "the-live".to_owned(),
                    bin.join("psql").display().to_string(),
                    backend,
                )
            }
        };
        let docker = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >>\"@NOTES@/docker.args\"\n\
             if [ \"$1\" = rm ] && [ -f \"@NOTES@/rm-broken\" ]; then\n\
             echo 'the container cannot be removed' >&2; exit 1\nfi\n{backend}\n"
        )
        .replace("@NOTES@", &notes.display().to_string());
        script(&notes.join("bin/docker"), &docker);
        script(&notes.join("herdr"), "#!/bin/sh\nexit 0\n");

        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        for (sha, build, up, first) in [
            (OLD, "old", UP, builds.old_first),
            (NEW, "new", builds.new_up, builds.new_first),
        ] {
            let fill = |text: &str| {
                text.replace("@UP@", up)
                    .replace("@FIRST@", first)
                    .replace("@BUILD@", build)
                    .replace("@SHA@", sha)
                    .replace("@PSQL@", &psql)
                    .replace("@NOTES@", &notes.display().to_string())
            };
            let built = root.path().join("built").join(sha);
            script(&built.join("b42"), &fill(B42));
            script(&built.join("b42d"), &fill(B42D));
            release::install(&home, sha, &built).unwrap();
        }
        release::switch(&home, OLD).unwrap();
        std::fs::create_dir_all(home.join("herdr/herdr")).unwrap();
        std::fs::write(home.join("herdr/herdr/config.toml"), "# live\n").unwrap();
        std::fs::create_dir_all(home.join("deploys")).unwrap();

        let world = World {
            live: Target {
                log: home.join("deploys/1.log"),
                dump: home.join("backups/none.dump"),
                home,
                env: Environment::Deploy(Vec::new()),
                database: options.clone(),
                container,
                deadline: None,
            },
            notes,
            db,
            user: admin.get_username().to_owned(),
            root,
        };
        let pool = b42_store::connect_with(options).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
        for sql in [
            "insert into repos (name, github) values ('one', 'someone/one')",
            "insert into bugs (repo_id, issue_number, title, state) \
             select id, 7, 'a bug', 'recorded' from repos",
            "insert into step_runs (bug_id, step, input_hash, status) \
             select id, 'reproduce', 'h', 'running' from bugs",
            "insert into queue_entries (repo_id, pr_number, branch, state) \
             select id, 3, 'b', 'queued' from repos",
        ] {
            pool.execute(sql).await.unwrap();
        }
        pool.close().await;
        world
    }

    fn folder(&self) -> PathBuf {
        self.live.home.join("rehearsal")
    }

    /// The id that no other test run uses, as the container is named after it.
    fn id(&self) -> i64 {
        i64::from(std::process::id())
    }

    async fn run(&self, limits: Limits) -> (Result<(), Failure>, Vec<String>) {
        let lines = Mutex::new(Vec::new());
        let log = |line: &str| lines.lock().unwrap().push(line.to_owned());
        let rehearsal = Rehearsal::new(
            self.live.clone(),
            self.id(),
            OLD,
            NEW,
            self.notes.join("herdr"),
            vec![("ADDED".into(), "yes".into())],
        );
        let result = tokio::time::timeout(Duration::from_secs(150), rehearsal.run(limits, &log))
            .await
            .expect("the rehearsal does not end");
        (result, lines.into_inner().unwrap())
    }

    fn note(&self, file: &str) -> Vec<String> {
        std::fs::read_to_string(self.notes.join(file))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// The calls of the releases' `b42` as `<build> <command>`, each for the rehearsal's home.
    fn calls(&self) -> Vec<String> {
        let home = format!(" {}", self.folder().display());
        self.note("calls")
            .iter()
            .map(|line| {
                line.strip_suffix(&home)
                    .unwrap_or_else(|| panic!("not for the rehearsal: {line}"))
                    .to_owned()
            })
            .collect()
    }

    /// The containers, running or not, with the label of the live home.
    fn containers(&self) -> Vec<String> {
        let filter = format!("label=b42.rehearsal={}", self.live.home.display());
        let out = Command::new("docker")
            .args(["ps", "-a", "--filter", &filter, "--format", "{{.Names}}"])
            .output()
            .unwrap();
        assert!(out.status.success() || std::thread::panicking(), "{out:?}");
        String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .map(str::to_owned)
            .collect()
    }

    fn assert_nothing_left(&self) {
        assert!(!self.folder().exists(), "the folder and dump are left");
        assert_eq!(self.containers(), Vec::<String>::new(), "a container");
        common::assert_none_left(&self.live.home);
    }

    /// Every file and link of the live home but the deploy's log.
    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        fn walk(dir: &Path, found: &mut BTreeMap<PathBuf, Vec<u8>>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                let kind = entry.file_type().unwrap();
                if kind.is_symlink() {
                    let to = std::fs::read_link(&path).unwrap();
                    found.insert(path, to.display().to_string().into_bytes());
                } else if kind.is_dir() {
                    if entry.file_name() != "deploys" {
                        walk(&path, found);
                    }
                } else {
                    let content = std::fs::read(&path).unwrap();
                    found.insert(path, content);
                }
            }
        }
        let mut found = BTreeMap::new();
        walk(&self.root.path().join("home"), &mut found);
        found
    }

    /// Every table of the live database with its rows.
    async fn rows(&self) -> BTreeMap<String, Vec<String>> {
        let mut c = PgConnection::connect_with(&self.live.database)
            .await
            .unwrap();
        let tables: Vec<String> =
            sqlx::query_scalar("select tablename::text from pg_tables where schemaname = 'public'")
                .fetch_all(&mut c)
                .await
                .unwrap();
        let mut all = BTreeMap::new();
        for table in tables {
            let sql = format!("select t::text from \"{table}\" t order by 1");
            let found: Vec<String> = sqlx::query_scalar(&sql).fetch_all(&mut c).await.unwrap();
            all.insert(table, found);
        }
        all
    }

    /// How often the dump was restored.
    fn restores(&self) -> usize {
        self.note("docker.args")
            .iter()
            .filter(|l| l.starts_with("exec ") && l.contains(" pg_restore "))
            .count()
    }
}

/// Limits that no step of a healthy rehearsal comes near.
fn limits() -> Limits {
    Limits {
        all: Duration::from_secs(120),
        remove: Duration::from_secs(20),
        heartbeat: Duration::from_secs(20),
    }
}

/// The lines of a passed rehearsal: one a step, in order.
fn assert_each_step_once(lines: &[String]) {
    assert_eq!(lines.len(), STEPS.len(), "one line a step: {lines:#?}");
    for (line, step) in lines.iter().zip(STEPS) {
        assert!(line.contains(step), "no `{step}` in: {line}");
        if step == "start old" {
            assert!(!line.contains("again"), "{line}");
        }
    }
}

#[tokio::test]
async fn a_good_build_passes_each_step_in_order_and_leaves_nothing() {
    let Some(notes) = in_child("a_good_build_passes_each_step_in_order_and_leaves_nothing") else {
        return;
    };
    let w = World::new(notes, "good", Builds::default()).await;
    let (files, rows) = (w.files(), w.rows().await);

    let (result, lines) = w.run(limits()).await;

    result.unwrap_or_else(|f| panic!("{f:?}\n{lines:#?}"));
    assert_each_step_once(&lines);
    // Old, new and old again, on a copy without rows.
    assert_eq!(
        w.note("starts"),
        [
            "old repos=0 m9001=f added=yes",
            "new repos=0 m9001=f added=yes",
            "old repos=0 m9001=f added=yes",
        ]
    );
    // Both stops are the old build's, and so is all that `remove` still calls.
    let calls = w.calls();
    assert_eq!(
        calls.get(..5).expect("five calls"),
        ["old up", "old down", "new up", "old down", "old up"],
        "{calls:?}"
    );
    assert!(calls[5..].iter().all(|c| c == "old down"), "{calls:?}");
    assert_eq!(
        w.note("lock-held"),
        Vec::<String>::new(),
        "a stop did not wait"
    );
    assert_eq!(w.restores(), 1, "no migration ran");

    w.assert_nothing_left();
    // Nothing of the live instance but the dump's read.
    assert_eq!(w.files(), files, "the live home");
    assert_eq!(w.rows().await, rows, "the live rows");
    let of_live: Vec<String> = w
        .note("docker.args")
        .into_iter()
        .filter(|l| l.split_whitespace().any(|a| a == w.live.container))
        .collect();
    assert!(
        of_live.iter().any(|l| l.contains(" pg_dump ")),
        "{of_live:?}"
    );
    assert!(
        of_live
            .iter()
            .all(|l| l.starts_with("inspect ") || l.contains(" pg_dump ")),
        "{of_live:?}"
    );
}

/// Set by a build's `b42d` script when it runs this test binary to read the agent table.
const AS_DAEMON: &str = "B42_REHEARSAL_RUN_AS_DAEMON";

/// No test of its own: what `b42d` does with the settings at its start, in the environment of
/// the process that calls it.
#[test]
fn reads_the_agent_table_as_b42d_does() {
    if std::env::var_os(AS_DAEMON).is_some()
        && let Err(e) = b42_agents::Registry::from_env()
    {
        eprintln!("b42d: {e:#}");
        std::process::exit(1);
    }
}

/// Bug #358: the settings file that the rehearsal names for its daemon must be readable by all
/// that reads it, the agent table too.
#[tokio::test]
async fn a_build_whose_daemon_reads_the_agent_table_passes() {
    let Some(notes) = in_child("a_build_whose_daemon_reads_the_agent_table_passes") else {
        return;
    };
    let read: &'static str = Box::leak(
        format!(
            "{AS_DAEMON}=1 \"{}\" reads_the_agent_table_as_b42d_does --exact --nocapture \
             9>&- || exit 1",
            std::env::current_exe().unwrap().display()
        )
        .into_boxed_str(),
    );
    let builds = Builds {
        old_first: read,
        new_first: read,
        ..Builds::default()
    };
    let w = World::new(notes, "agents", builds).await;

    let (result, lines) = w
        .run(Limits {
            heartbeat: Duration::from_secs(8),
            ..limits()
        })
        .await;

    result.unwrap_or_else(|f| panic!("{f:?}\n{lines:#?}"));
    assert_each_step_once(&lines);
    w.assert_nothing_left();
}

#[tokio::test]
async fn a_build_with_a_migration_starts_the_old_one_again_on_the_restored_empty_dump() {
    let Some(notes) =
        in_child("a_build_with_a_migration_starts_the_old_one_again_on_the_restored_empty_dump")
    else {
        return;
    };
    let builds = Builds {
        old_first: REFUSE_UNKNOWN,
        new_first: MIGRATE,
        ..Builds::default()
    };
    let w = World::new(notes, "migration", builds).await;
    let rows = w.rows().await;

    let (result, lines) = w.run(limits()).await;

    result.unwrap_or_else(|f| panic!("{f:?}\n{lines:#?}"));
    assert_each_step_once(&lines);
    assert_eq!(
        w.note("starts"),
        [
            "old repos=0 m9001=f added=yes",
            // The new build migrates after this line.
            "new repos=0 m9001=f added=yes",
            "old repos=0 m9001=f added=yes",
        ]
    );
    assert_eq!(w.restores(), 2, "the dump was not restored again");
    w.assert_nothing_left();
    assert_eq!(w.rows().await, rows, "the live rows");
}

#[tokio::test]
async fn a_build_that_starts_no_daemon_fails_at_start_new_with_the_last_log_lines() {
    let Some(notes) =
        in_child("a_build_that_starts_no_daemon_fails_at_start_new_with_the_last_log_lines")
    else {
        return;
    };
    let builds = Builds {
        new_up: NO_DAEMON,
        ..Builds::default()
    };
    let w = World::new(notes, "nodaemon", builds).await;
    let began = Instant::now();

    let (result, lines) = w
        .run(Limits {
            heartbeat: Duration::from_secs(8),
            ..limits()
        })
        .await;

    let failure = result.expect_err("a build without a daemon passed");
    assert_eq!(failure.step, "start new", "{failure:?}");
    assert!(failure.reason.contains("heartbeat"), "{}", failure.reason);
    assert!(
        began.elapsed() < Duration::from_secs(60),
        "not the limit of the heartbeat"
    );
    let log = lines.join("\n");
    assert!(log.contains("start new"), "{log}");
    for text in [&failure.last_lines, &log] {
        for last in ["daemon-line-500", "server-line-500"] {
            assert!(text.contains(last), "no {last} in: {text}");
        }
        for first in ["daemon-line-001", "server-line-001"] {
            assert!(!text.contains(first), "not only the last lines: {first}");
        }
    }
    assert_eq!(
        w.note("starts"),
        ["old repos=0 m9001=f added=yes"],
        "a step ran after the failed one"
    );
    let calls = w.calls();
    assert_eq!(
        calls
            .iter()
            .filter(|c| c.ends_with(" up"))
            .collect::<Vec<_>>(),
        ["old up", "new up"]
    );
    w.assert_nothing_left();
    assert_eq!(release::current_sha(&w.live.home).as_deref(), Some(OLD));
}

#[tokio::test]
async fn an_old_build_that_starts_only_once_fails_at_start_old_again() {
    let Some(notes) = in_child("an_old_build_that_starts_only_once_fails_at_start_old_again")
    else {
        return;
    };
    let builds = Builds {
        old_first: r#"if [ -f "$B42_HOME/old-ran" ]; then
  echo "cannot start a second time" >&2
  exit 1
fi
: >"$B42_HOME/old-ran""#,
        ..Builds::default()
    };
    let w = World::new(notes, "once", builds).await;

    let (result, lines) = w
        .run(Limits {
            heartbeat: Duration::from_secs(8),
            ..limits()
        })
        .await;

    let failure = result.expect_err("an old build that starts only once passed");
    assert_eq!(failure.step, "start old again", "{failure:?}\n{lines:#?}");
    assert!(failure.reason.contains("heartbeat"), "{}", failure.reason);
    let log = lines.join("\n");
    assert!(log.contains("start old again"), "{log}");
    for text in [&failure.last_lines, &log] {
        assert!(text.contains("cannot start a second time"), "{text}");
    }
    assert_eq!(w.note("starts").len(), 3, "old, new and old again");
    w.assert_nothing_left();
}

#[tokio::test]
async fn a_step_past_the_deadline_is_killed_in_time_for_remove() {
    let Some(notes) = in_child("a_step_past_the_deadline_is_killed_in_time_for_remove") else {
        return;
    };
    let hang: &'static str = Box::leak(
        format!(
            "sleep 600 &\n    echo $! >\"{}/hung\"\n    wait",
            notes.display()
        )
        .into_boxed_str(),
    );
    let builds = Builds {
        new_up: hang,
        ..Builds::default()
    };
    let w = World::new(notes, "deadline", builds).await;
    let began = Instant::now();

    // The steps have 30 s; the heartbeat limit is not what ends this one.
    let (result, lines) = w
        .run(Limits {
            all: Duration::from_secs(50),
            remove: Duration::from_secs(20),
            heartbeat: Duration::from_secs(120),
        })
        .await;
    let took = began.elapsed();

    let failure = result.expect_err("a step that hangs passed");
    assert_eq!(failure.step, "start new", "{failure:?}\n{lines:#?}");
    assert!(failure.reason.contains("deadline"), "{}", failure.reason);
    assert!(took >= Duration::from_secs(29), "ended early: {took:?}");
    assert!(
        took < Duration::from_secs(50),
        "the last 20 s are for remove, and it ends in them: {took:?}"
    );
    let pid = w.note("hung").concat();
    assert!(!pid.is_empty(), "the step did not hang");
    let alive = Command::new("kill").args(["-0", &pid]).output().unwrap();
    assert!(!alive.status.success(), "the child of the step still runs");
    w.assert_nothing_left();
}

#[tokio::test]
async fn a_failed_remove_fails_the_rehearsal_and_names_what_is_left() {
    let Some(notes) = in_child("a_failed_remove_fails_the_rehearsal_and_names_what_is_left") else {
        return;
    };
    let w = World::new(notes, "noremove", Builds::default()).await;
    std::fs::write(w.notes.join("rm-broken"), "").unwrap();

    let (result, lines) = w.run(limits()).await;

    let failure = result.expect_err("passed with its container left");
    assert_eq!(failure.step, "remove", "{failure:?}\n{lines:#?}");
    let container = format!("b42-rehearsal-{}", w.id());
    assert_eq!(w.containers(), std::slice::from_ref(&container));
    assert!(w.folder().is_dir());
    for left in [container, w.folder().display().to_string()] {
        assert!(
            failure.reason.contains(&left),
            "`{left}` is not named: {}",
            failure.reason
        );
    }
    let log = lines.join("\n");
    assert!(log.contains("remove"), "{log}");
}
