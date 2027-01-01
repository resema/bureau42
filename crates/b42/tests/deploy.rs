//! SYS-64: `b42 deploy` end to end: a fake source repository whose commits hold small `b42` and
//! `b42d` scripts, a fake `cargo` that "builds" them, and a real database of its own, dumped and
//! restored through the container of the test database. No live system. Each deploy is rehearsed
//! first (#199).
//!
//! A test that deploys runs again in a child process of this test binary, with a `herdr` that
//! does nothing and a noting `docker` first on `PATH`. The container is
//! `$B42_TEST_DB_CONTAINER`, else compose's `test-db`; then the `docker` hands each call to
//! Docker. Without it, the `docker` makes each "container" a Postgres server of its own with the
//! local `initdb`. With neither the tests say so and pass.

mod common;

use b42::deploy::{Journal, Settings, Source, State, abandon, deploy, journal_path};
use b42::rehearsal::{Limits, Rehearsal};
use b42::release;
use b42::target::{Environment, Target};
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

/// Set on the child run: the folder of its `docker` and `herdr`, and of what they note.
const NOTES: &str = "B42_DEPLOY_TEST_NOTES";

/// The fake `docker` when there is none: a "container" is a Postgres server of its own, and
/// `the-live` is the server of the test database.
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

/// The folder of the newest local Postgres server programs.
fn pg_bin() -> Option<PathBuf> {
    std::fs::read_dir("/usr/lib/postgresql")
        .ok()?
        .flatten()
        .filter(|e| e.path().join("bin/initdb").is_file())
        .max_by_key(|e| e.file_name().to_string_lossy().parse::<u32>().unwrap_or(0))
        .map(|e| e.path().join("bin"))
}

/// What the child run of a test has besides the usual.
#[derive(Default)]
struct Child {
    /// No `herdr` on `PATH` at all.
    no_herdr: bool,
    /// `HOME` is a folder of its own, and `B42_HOME` is not set.
    own_home: bool,
    env: Vec<(&'static str, &'static str)>,
}

/// The folder of the notes of this child run.
fn notes() -> PathBuf {
    std::env::var_os(NOTES).expect("in the child run").into()
}

/// In the child run: the container of the "live" database. Else the test runs as that child, and
/// there is nothing more to do here.
fn container() -> Option<String> {
    container_with(Child::default())
}

fn container_with(child: Child) -> Option<String> {
    if let Some(notes) = std::env::var_os(NOTES) {
        return Some(std::fs::read_to_string(Path::new(&notes).join("container")).unwrap());
    }
    let name = std::env::var("B42_TEST_DB_CONTAINER");
    let set = name.is_ok();
    let name = name.unwrap_or_else(|_| "bureau42-v2-test-db-1".into());
    let there = Command::new("docker")
        .args(["exec", &name, "true"])
        .output()
        .is_ok_and(|o| o.status.success());
    assert!(there || !set, "B42_TEST_DB_CONTAINER {name} is not running");
    if !there && pg_bin().is_none() {
        eprintln!("skipped: neither the container {name} nor initdb");
        return None;
    }
    run_child(there.then_some(name), child);
    None
}

/// Run this test again in a process of its own; it must pass there.
fn run_child(real: Option<String>, child: Child) {
    let test = std::thread::current().name().unwrap().to_owned();
    assert_ne!(test, "main", "the test's name is not known");
    let notes = tempfile::tempdir().unwrap();
    let at = notes.path().display().to_string();
    let path = std::env::var_os("PATH").unwrap();
    let (container, backend) = match &real {
        Some(name) => {
            let docker = std::env::split_paths(&path)
                .map(|dir| dir.join("docker"))
                .find(|p| p.is_file())
                .expect("docker on PATH");
            (
                name.clone(),
                format!("exec \"{}\" \"$@\"", docker.display()),
            )
        }
        None => {
            let url = std::env::var("B42_TEST_DATABASE_URL").expect("B42_TEST_DATABASE_URL");
            let admin: PgConnectOptions = url.parse().unwrap();
            let password = url
                .split_once("://")
                .and_then(|(_, rest)| rest.rsplit_once('@'))
                .and_then(|(login, _)| login.split_once(':'))
                .map(|(_, password)| password)
                .expect("a password in B42_TEST_DATABASE_URL");
            // A port that is free now, for the one rehearsal at a time of this test.
            let port = std::net::TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap()
                .port();
            let backend = FAKE_DOCKER
                .replace("@PGBIN@", &pg_bin().unwrap().display().to_string())
                .replace("@HOST@", admin.get_host())
                .replace("@LIVEPORT@", &admin.get_port().to_string())
                .replace("@PASSWORD@", password)
                .replace("@PORT@", &port.to_string());
            ("the-live".to_owned(), backend)
        }
    };
    std::fs::write(notes.path().join("container"), container).unwrap();
    let bin = notes.path().join("bin");
    let docker = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >>\"@NOTES@/docker.args\"\n\
         if [ \"$1\" = run ] && [ -f \"@NOTES@/no-run\" ]; then\n\
         echo 'no container can be made' >&2; exit 1\nfi\n{backend}\n"
    )
    .replace("@NOTES@", &at);
    script(&bin.join("docker"), &docker);
    let mut dirs = vec![bin.clone()];
    if child.no_herdr {
        dirs.extend(std::env::split_paths(&path).filter(|dir| !dir.join("herdr").exists()));
    } else {
        script(&bin.join("herdr"), "#!/bin/sh\nexit 0\n");
        dirs.extend(std::env::split_paths(&path));
    }

    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([&test, "--exact", "--nocapture", "--test-threads=1"])
        .env(NOTES, notes.path())
        .env("PATH", std::env::join_paths(dirs).unwrap())
        .envs(child.env.iter().copied());
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("HERDR_") {
            command.env_remove(name);
        }
    }
    if child.own_home {
        let user = notes.path().join("user");
        std::fs::create_dir_all(&user).unwrap();
        // The real Docker keeps its settings under the real home.
        if let Some(home) = std::env::var_os("HOME")
            && std::env::var_os("DOCKER_CONFIG").is_none()
        {
            command.env("DOCKER_CONFIG", Path::new(&home).join(".docker"));
        }
        command.env("HOME", user).env_remove("B42_HOME");
    }
    let out = command.output().unwrap();
    // A fake "container" that a failed test left.
    if let (Some(bin), Ok(boxes)) = (pg_bin(), std::fs::read_dir(notes.path().join("boxes"))) {
        for left in boxes.flatten() {
            let _ = Command::new(bin.join("pg_ctl"))
                .arg("-D")
                .arg(left.path().join("data"))
                .args(["-m", "immediate", "stop"])
                .output();
        }
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The `b42` of a release: `up` runs `@UP@` and starts `current/b42d`, `down` stops it and runs
/// `@DOWN@`, `migrate` runs `@MIGRATE@` on the database named, and `install` is the real one.
/// Each call is noted with the build's name and the home.
const B42: &str = r#"#!/bin/sh
echo "@NAME@ $1 $B42_HOME" >>"@CALLS@"
case "$1" in
up)
  # What the deploy sets for itself must not reach the daemon.
  [ -z "$B42_DEPLOY_WORKER" ] || exit 1
  # A test makes herdr unreachable: `up` fails, as the real one does then.
  [ ! -f "$B42_HOME/herdr-broken" ] || { echo "herdr cannot reach a pane it lists" >&2; exit 1; }
  @UP@
  nohup "$B42_HOME/current/b42d" </dev/null >>"$B42_HOME/daemon.log" 2>&1 &
  echo $! >"$B42_HOME/daemon.pid" ;;
down)
  if [ -f "$B42_HOME/daemon.pid" ]; then
    pid=$(cat "$B42_HOME/daemon.pid"); kill "$pid" 2>/dev/null
    while kill -0 "$pid" 2>/dev/null; do sleep 0.1; done
    rm "$B42_HOME/daemon.pid"
  fi
  @DOWN@ ;;
migrate)
  db=$3
  @MIGRATE@ ;;
install)
  exec "$B42_BIN" "$@" ;;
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

/// Healthy in a rehearsal; on the live instance it exits at once.
const EXITS_ON_LIVE: &str = r#"#!/bin/sh
case "$B42_HOME" in */rehearsal) ;; *) echo 'no config' >&2; exit 1 ;; esac
sha=$(basename "$(cd "$(dirname "$0")" && pwd -P)")
while :; do
  psql -qc "insert into daemon_heartbeat (id, at, sha) values (1, now(), '$sha')
    on conflict (id) do update set at = now(), sha = '$sha'"
  sleep 0.3
done
"#;

/// Healthy in a rehearsal; on the live instance it migrates and never beats.
const SILENT_ON_LIVE: &str = r#"#!/bin/sh
db=@DB@
@MIGRATE@
case "$B42_HOME" in */rehearsal) ;; *) exec sleep 600 ;; esac
sha=$(basename "$(cd "$(dirname "$0")" && pwd -P)")
while :; do
  psql -qc "insert into daemon_heartbeat (id, at, sha) values (1, now(), '$sha')
    on conflict (id) do update set at = now(), sha = '$sha'"
  sleep 0.3
done
"#;

/// Healthy; after its migration it runs `note` once, then beats.
fn noting(note: &str) -> String {
    HEALTHY.replace("@MIGRATE@\n", &format!("@MIGRATE@\n{note}\n"))
}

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

/// Each of `parts` is in `text`, after the one before it.
fn assert_in_order(text: &str, parts: &[String]) {
    let mut rest = text;
    for part in parts {
        let at = rest
            .find(part.as_str())
            .unwrap_or_else(|| panic!("no `{part}` (in this order) in:\n{text}"));
        rest = &rest[at + part.len()..];
    }
}

/// The line of each step of a passed rehearsal.
fn passed_steps() -> Vec<String> {
    STEPS
        .iter()
        .map(|step| format!("rehearsal: {step}: passed"))
        .collect()
}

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
        // A rehearsal has no Docker: there the fakes use the database of their environment.
        format!(
            "psql() {{ case \"$B42_HOME\" in */rehearsal) \
             command psql -d \"$B42_DATABASE_URL\" -v ON_ERROR_STOP=1 \"$@\" ;; \
             *) docker exec {} psql -U postgres -v ON_ERROR_STOP=1 -d \"$db\" \"$@\" ;; \
             esac; }}\n",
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
        self.commit_with(name, migrate, b42d, ":", ":")
    }

    /// [`World::commit`] whose `b42` also runs `up` before it starts the daemon and `down`
    /// after it stopped it.
    fn commit_with(&self, name: &str, migrate: &str, b42d: &str, up: &str, down: &str) -> String {
        let psql = self.psql();
        let calls = self.calls_path().display().to_string();
        let fill = |text: &str| {
            text.replace("@DB@", &self.db)
                .replace("@MIGRATE@", migrate)
                .replace("@NAME@", name)
                .replace("@CALLS@", &calls)
        };
        let b42 = fill(
            &B42.replace("#!/bin/sh\n", &format!("#!/bin/sh\n# {name}\n{psql}"))
                .replace("@UP@", up)
                .replace("@DOWN@", down),
        );
        let b42d = fill(&b42d.replace("#!/bin/sh\n", &format!("#!/bin/sh\n{psql}")));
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

    fn calls_path(&self) -> PathBuf {
        self.repo.parent().unwrap().join("calls")
    }

    /// What the releases' scripts noted.
    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.calls_path())
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// The notes of the rehearsal's daemons and `b42`, without their home.
    fn rehearsed(&self) -> Vec<String> {
        let home = format!(" {}", self.settings.home.join("rehearsal").display());
        self.calls()
            .iter()
            .filter_map(|line| line.strip_suffix(&home).map(str::to_owned))
            .collect()
    }

    /// How often the live instance was told to stop.
    fn live_stops(&self) -> usize {
        let end = format!(" down {}", self.settings.home.display());
        self.calls().iter().filter(|l| l.ends_with(&end)).count()
    }

    fn pid(&self) -> String {
        std::fs::read_to_string(self.settings.home.join("daemon.pid")).unwrap()
    }

    /// The logs of all deploys, in the order of their ids.
    fn logs(&self) -> String {
        let mut logs: Vec<PathBuf> = std::fs::read_dir(self.settings.home.join("deploys"))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "log"))
            .collect();
        logs.sort();
        logs.iter()
            .map(|p| std::fs::read_to_string(p).unwrap())
            .collect()
    }

    /// Note every state that a deploy's row takes and every hold that is set.
    async fn watch(&self) {
        self.pool
            .execute(
                "create table seen_states (n serial, state text);
                 create table seen_holds (sha text);
                 create function see_state() returns trigger language plpgsql as
                 $$ begin insert into seen_states (state) values (new.state); return new; end $$;
                 create function see_hold() returns trigger language plpgsql as
                 $$ begin insert into seen_holds values (new.sha); return new; end $$;
                 create trigger see_state after insert or update on deploys
                 for each row execute function see_state();
                 create trigger see_hold after insert or update on deploy_hold
                 for each row execute function see_hold();",
            )
            .await
            .unwrap();
    }

    /// The states the deploys' rows took, a repeated one once.
    async fn states(&self) -> Vec<String> {
        let mut states: Vec<String> =
            sqlx::query_scalar("select state from seen_states order by n")
                .fetch_all(&self.pool)
                .await
                .unwrap();
        states.dedup();
        states
    }

    /// The body of the one Inbox exception.
    async fn exception(&self) -> String {
        let mut bodies: Vec<String> =
            sqlx::query_scalar("select body from inbox_items where kind = 'exception'")
                .fetch_all(&self.pool)
                .await
                .unwrap();
        assert_eq!(bodies.len(), 1, "{bodies:?}");
        bodies.remove(0)
    }

    /// The command that installs `new` by hand with the release of `old`.
    fn install_command(&self, old: &str, new: &str) -> String {
        format!(
            "{}/releases/{old}/b42 install {new}",
            self.settings.home.display()
        )
    }

    /// The containers, running or not, with the label of the live home.
    fn rehearsal_containers(&self) -> String {
        let filter = format!("label=b42.rehearsal={}", self.settings.home.display());
        let out = Command::new("docker")
            .args(["ps", "-a", "--filter", &filter, "--format", "{{.Names}}"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    /// No rehearsal process, folder (with its dump) or container.
    fn assert_no_rehearsal_left(&self) {
        let folder = self.settings.home.join("rehearsal");
        assert!(!folder.exists(), "the rehearsal folder is left");
        assert_eq!(self.rehearsal_containers(), "", "a container is left");
        common::assert_none_left(&folder);
    }

    /// The deploy of `new` was stopped by its rehearsal at `step`: `old`, whose daemon had the
    /// process `pid`, never stopped, no hold was set and the Inbox says what to do.
    async fn assert_blocked(&self, state: State, step: &str, old: &str, new: &str, pid: &str) {
        let log = self.logs();
        assert_eq!(state, State::Failed, "{log}");
        assert_eq!(self.live_stops(), 0, "the live daemon was stopped:\n{log}");
        assert_eq!(self.pid(), pid, "the live daemon was restarted");
        assert_eq!(
            self.scalar("select count(*) from seen_holds").await,
            0,
            "a hold was set"
        );
        self.runs(old).await;
        assert_eq!(self.states().await, ["building", "rehearsing", "failed"]);
        let body = self.exception().await;
        assert!(body.contains(step), "no step `{step}`: {body}");
        assert!(body.contains(&self.install_command(old, new)), "{body}");
        assert!(body.contains("B42_HOME="), "not the default home: {body}");
        assert!(
            body.to_lowercase().contains("skips the rehearsal"),
            "{body}"
        );
        self.assert_no_rehearsal_left();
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
    // Its migration fails where the deploy tries it, on the copy of the live database; the
    // rehearsal, on a copy without rows, does not see that.
    let badmig = w.commit(
        "badmig",
        "echo 'bad migration' >&2; exit 1",
        &HEALTHY.replace("@MIGRATE@", "true"),
    );
    // These two pass the rehearsal and are unhealthy on the live instance only.
    let exits_live = w.commit("exits_live", "true", EXITS_ON_LIVE);
    let silent_live = w.commit("silent_live", &w.migration(9003), SILENT_ON_LIVE);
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

    // A build that exits at once: the rehearsal stops it, the old one is never touched.
    let pid = w.pid();
    assert_eq!(w.deploy(&exits).await, State::Failed);
    assert_eq!(w.pid(), pid, "the live daemon was stopped");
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

    // A build that migrates and never beats: stopped by the rehearsal too.
    assert_eq!(w.deploy(&silent).await, State::Failed);
    assert_eq!(w.pid(), pid, "the live daemon was stopped");
    w.runs(&good).await;
    assert!(!w.table("m9002").await, "the live database was migrated");
    assert_eq!(w.exceptions().await, 2);

    // A build that exits at once on the live instance: back to the old one, no restore.
    assert_eq!(w.deploy(&exits_live).await, State::RolledBack);
    w.runs(&good).await;
    assert_eq!(w.exceptions().await, 3);

    // One that migrates and never beats there: the old one and the dump come back.
    assert_eq!(w.deploy(&silent_live).await, State::RolledBack);
    w.runs(&good).await;
    assert!(!w.table("m9003").await, "the dump is back");
    assert!(w.table("m9001").await);
    assert_eq!(w.exceptions().await, 4);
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
    let Some(container) = container() else { return };
    let mut w = World::new("save", container).await;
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
        && start.elapsed() < Duration::from_secs(90)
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
    assert_in_order(
        &log,
        &["rehearsal: remove: passed".into(), "waiting: ".into()],
    );
    assert!(log.contains("backup: "), "{log}");
    assert_eq!(result, State::Done, "{log}");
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

    // While rehearsing: the leftover goes, and the same commit starts afresh.
    journal(&new, State::Building);
    let path = journal_path(&w.settings.home);
    let mut died: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    died["state"] = "rehearsing".into();
    std::fs::write(&path, serde_json::to_vec(&died).unwrap()).unwrap();
    sqlx::query("insert into deploys (id, sha, prev_sha, state) values (1, $1, $2, 'rehearsing')")
        .bind(&new)
        .bind(&old)
        .execute(&w.pool)
        .await
        .unwrap();
    let folder = w.settings.home.join("rehearsal");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("live.dump"), "rows").unwrap();
    assert_eq!(w.deploy(&new).await, State::Done, "rehearsing");
    w.runs(&new).await;
    w.assert_no_rehearsal_left();
    assert_eq!(
        w.scalar("select count(*) from deploys where id = 1 and state = 'failed'")
            .await,
        1,
        "the dead deploy is given up"
    );
    assert_in_order(
        &w.logs(),
        &[
            "stopped while rehearsing".into(),
            "rehearsal: start old again: passed".into(),
        ],
    );
    back_to_old();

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
        &SILENT_ON_LIVE.replace(
            "exec sleep 600",
            "\
         psql -qc \"update pauses set resumed_at = now(), resumed_by = 'bob', \
         resumed_via = 'board' where resumed_at is null; \
         insert into pauses (paused_at, paused_by, paused_via, note) \
         values (now(), 'carol', 'board', 'after the backup')\"\n\
         exec sleep 600\n",
        ),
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

#[tokio::test]
async fn sys170_a_failed_copy_leaves_the_restored_database_paused() {
    let Some(container) = container() else { return };
    check_failed_copy(World::new("copyfail", container).await, false).await;
}

#[tokio::test]
async fn sys170_a_failed_copy_and_failed_pause_write_keep_the_hold() {
    let Some(container) = container() else { return };
    check_failed_copy(World::new("bothfail", container).await, true).await;
}

async fn check_failed_copy(w: World, refuse_replacement: bool) {
    let old = w.commit("old", "true", HEALTHY);
    // After the backup, the new build makes a pause that the backup's table refuses.
    let new = w.commit(
        "new",
        &w.migration(9001),
        &SILENT_ON_LIVE.replace(
            "exec sleep 600",
            "\
         psql -qc \"alter table pauses drop constraint refuses; \
         insert into pauses (paused_at, paused_by, paused_via, note) \
         values (now(), 'alice', 'cli', 'refused')\"\n\
         exec sleep 600\n",
        ),
    );
    w.install_and_start(&old);
    sqlx::query(if refuse_replacement {
        "alter table pauses add constraint refuses check (false)"
    } else {
        "alter table pauses add constraint refuses check (note is distinct from 'refused')"
    })
    .execute(&w.pool)
    .await
    .unwrap();

    if !refuse_replacement {
        assert_eq!(w.deploy(&new).await, State::RolledBack);
        w.runs(&old).await;
        let note = "the pause could not be carried over by the rollback; check and resume";
        assert_eq!(open_pause(&w.pool).await.unwrap().2.as_deref(), Some(note));
        assert!(w.exception().await.contains(note));
        w.done().await;
        return;
    }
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

/// Demo "A good build is rehearsed, then goes live".
#[tokio::test]
async fn a_good_build_is_rehearsed_then_goes_live() {
    let Some(container) = container() else { return };
    let w = World::new("rehearsed", container).await;
    let old = w.commit("old", "true", HEALTHY);
    let new = w.commit("new", "true", HEALTHY);
    w.install_and_start(&old);
    w.watch().await;

    assert_eq!(w.deploy(&new).await, State::Done, "{}", w.logs());

    w.runs(&new).await;
    assert_eq!(
        w.states().await,
        [
            "building",
            "rehearsing",
            "waiting",
            "backup",
            "trial",
            "switching",
            "checking",
            "done"
        ]
    );
    let mut order = vec!["building: ".to_owned(), "rehearsing: ".to_owned()];
    order.extend(passed_steps());
    order.extend(["waiting: ".to_owned(), "switching: ".to_owned()]);
    assert_in_order(&w.logs(), &order);
    // Every start and stop of the rehearsal comes before the live instance is told to stop.
    let calls = w.calls();
    let stop = format!("old down {}", w.settings.home.display());
    let live_stop = calls.iter().position(|l| *l == stop).expect("a live stop");
    let rehearsal = w.settings.home.join("rehearsal").display().to_string();
    let last = calls
        .iter()
        .rposition(|l| l.ends_with(&rehearsal))
        .expect("no rehearsal ran");
    assert!(last < live_stop, "{calls:#?}");
    assert_eq!(w.exceptions().await, 0);
    w.assert_no_rehearsal_left();
    let dumps: Vec<PathBuf> = std::fs::read_dir(w.settings.home.join("backups"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(dumps.len(), 1, "only the backup: {dumps:?}");
    w.done().await;
}

/// Demo "A build with a migration passes the rehearsal".
#[tokio::test]
async fn a_build_with_a_migration_passes_the_rehearsal_and_goes_live() {
    let Some(container) = container() else { return };
    let w = World::new("rehearsed_mig", container).await;
    let note = |name: &str| {
        noting(&format!(
            "echo \"{name} daemon m=$(psql -Atc \"select to_regclass('m9001') is not null\") \
             $B42_HOME\" >>\"@CALLS@\""
        ))
    };
    let old = w.commit("old", "true", &note("old"));
    let new = w.commit("new", &w.migration(9001), &note("new"));
    w.install_and_start(&old);

    assert_eq!(w.deploy(&new).await, State::Done, "{}", w.logs());

    let daemons: Vec<String> = w
        .rehearsed()
        .into_iter()
        .filter(|l| l.contains(" daemon "))
        .collect();
    assert_eq!(
        daemons,
        ["old daemon m=f", "new daemon m=t", "old daemon m=f"],
        "old, new migrating the copy, old on the restored dump"
    );
    assert_in_order(&w.logs(), &passed_steps());
    w.runs(&new).await;
    assert!(w.table("m9001").await);
    w.assert_no_rehearsal_left();
    w.done().await;
}

/// Demo "A build that starts no daemon never reaches live".
#[tokio::test]
async fn a_build_that_starts_no_daemon_never_reaches_live() {
    let Some(container) = container() else { return };
    let w = World::new("nodaemon", container).await;
    let old = w.commit("old", "true", HEALTHY);
    let new = w.commit_with(
        "new",
        "true",
        HEALTHY,
        "echo 'last-words-of-the-new-build' >>\"$B42_HOME/daemon.log\"; exit 0",
        ":",
    );
    w.install_and_start(&old);
    w.watch().await;
    let pid = w.pid();

    let state = w.deploy(&new).await;

    w.assert_blocked(state, "start new", &old, &new, &pid).await;
    let body = w.exception().await;
    assert!(body.contains("no heartbeat"), "no reason: {body}");
    assert!(
        body.contains("last-words-of-the-new-build"),
        "no last log lines: {body}"
    );
    w.done().await;
}

/// Demo "A rollback that cannot work never reaches live".
#[tokio::test]
async fn a_rollback_that_cannot_work_never_reaches_live() {
    let Some(container) = container() else { return };
    let w = World::new("noback", container).await;
    // The old build starts once, but not again after the new one has run in its home.
    let old = w.commit(
        "old",
        "true",
        &noting("[ ! -f \"$B42_HOME/new-ran\" ] || { echo 'cannot start again' >&2; exit 1; }"),
    );
    let new = w.commit("new", "true", &noting(": >\"$B42_HOME/new-ran\""));
    w.install_and_start(&old);
    w.watch().await;
    let pid = w.pid();

    let state = w.deploy(&new).await;

    w.assert_blocked(state, "start old again", &old, &new, &pid)
        .await;
    let body = w.exception().await;
    assert!(body.contains("cannot start again"), "{body}");
    w.done().await;
}

/// Demo "The rehearsal acts on nothing".
#[tokio::test]
async fn the_rehearsal_of_a_deploy_acts_on_nothing() {
    let child = Child {
        env: vec![("GH_TOKEN", "the-live-token")],
        ..Child::default()
    };
    let Some(container) = container_with(child) else {
        return;
    };
    let w = World::new("inert", container).await;
    let probe = "case \"$B42_HOME\" in */rehearsal)\n\
         n=$(psql -Atc \"select (select count(*) from repos) || ' ' || \
         (select count(*) from step_runs) || ' ' || (select count(*) from queue_entries)\")\n\
         echo \"rows $n $B42_HOME\" >>\"@CALLS@\"\n\
         for p in gh git docker claude codex; do\n\
         if \"$p\" --version >/dev/null 2>&1; then r=ran; else r=refused; fi\n\
         echo \"$p $r $B42_HOME\" >>\"@CALLS@\"\n\
         done\n\
         echo \"token=${GH_TOKEN-unset} $B42_HOME\" >>\"@CALLS@\" ;;\n\
         esac";
    let old = w.commit("old", "true", HEALTHY);
    let new = w.commit("new", "true", &noting(probe));
    w.install_and_start(&old);
    for sql in [
        "insert into repos (name, github) values ('one', 'someone/one')",
        "insert into bugs (repo_id, issue_number, title, state) \
         select id, 7, 'a bug', 'recorded' from repos",
        "insert into step_runs (bug_id, step, input_hash, status) \
         select id, 'reproduce', 'h', 'running' from bugs",
        "insert into queue_entries (repo_id, pr_number, branch, state) \
         select id, 3, 'b', 'queued' from repos",
    ] {
        w.pool.execute(sql).await.unwrap();
    }
    let rows = || async {
        let mut all: Vec<Vec<String>> = Vec::new();
        for table in ["repos", "bugs", "step_runs", "queue_entries"] {
            let sql = format!("select t::text from {table} t order by 1");
            all.push(sqlx::query_scalar(&sql).fetch_all(&w.pool).await.unwrap());
        }
        all
    };
    let before = rows().await;
    // The container of the `running` step run; only the real Docker can have one.
    let step = format!("b42-step-of-a-deploy-test-{}", std::process::id());
    let real = w.container != "the-live";
    let docker = |args: &[&str]| {
        let out = Command::new("docker").args(args).output().unwrap();
        assert!(out.status.success(), "docker {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    if real {
        let image = docker(&["inspect", "-f", "{{.Image}}", &w.container]);
        docker(&[
            "run",
            "-d",
            "--name",
            &step,
            "--entrypoint",
            "sleep",
            &image,
            "600",
        ]);
    }

    // The running step then keeps the deploy from going further than its wait.
    let state = w.deploy(&new).await;

    let still_runs = real.then(|| docker(&["inspect", "-f", "{{.State.Running}}", &step]));
    if real {
        docker(&["rm", "-f", "-v", &step]);
    }
    let log = w.logs();
    assert_eq!(state, State::Failed, "{log}");
    let mut order = passed_steps();
    order.push("still 1 steps running".into());
    assert_in_order(&log, &order);
    let probed: Vec<String> = w
        .rehearsed()
        .into_iter()
        .filter(|l| !l.starts_with("old ") && !l.starts_with("new "))
        .collect();
    assert_eq!(
        probed,
        [
            "rows 0 0 0",
            "gh refused",
            "git refused",
            "docker refused",
            "claude refused",
            "codex refused",
            "token=unset"
        ]
    );
    if let Some(still_runs) = still_runs {
        assert_eq!(still_runs, "true", "the container of the live run");
    }
    // Only the three calls of this test name the live run's container.
    let docker_calls = std::fs::read_to_string(notes().join("docker.args")).unwrap();
    let named = docker_calls.lines().filter(|l| l.contains(&step)).count();
    assert_eq!(named, if real { 3 } else { 0 }, "{docker_calls}");
    assert_eq!(rows().await, before, "the live rows");
    w.done().await;
}

/// Demo "No known password opens the copy": on the copy that a deploy rehearses on. The login
/// from another container is checked in `rehearsal.rs`.
#[tokio::test]
async fn no_known_password_opens_the_copy_a_deploy_rehearses_on() {
    let Some(container) = container() else { return };
    let w = World::new("password", container).await;
    let probe = "case \"$B42_HOME\" in */rehearsal)\n\
         url=$(echo \"$B42_DATABASE_URL\" | sed 's#//[^@]*@#//postgres@#')\n\
         if psql -c 'select 1' >/dev/null 2>&1; then r=opened; else r=refused; fi\n\
         echo \"own $r $B42_HOME\" >>\"@CALLS@\"\n\
         if PGPASSWORD=b42test command psql -w -d \"$url\" -c 'select 1' >/dev/null 2>&1\n\
         then r=opened; else r=refused; fi\n\
         echo \"b42test $r $B42_HOME\" >>\"@CALLS@\"\n\
         if command psql -w -d \"$url\" -c 'select 1' >/dev/null 2>&1\n\
         then r=opened; else r=refused; fi\n\
         echo \"none $r $B42_HOME\" >>\"@CALLS@\" ;;\n\
         esac";
    let old = w.commit("old", "true", HEALTHY);
    let new = w.commit("new", "true", &noting(probe));
    w.install_and_start(&old);

    assert_eq!(w.deploy(&new).await, State::Done, "{}", w.logs());

    let logins: Vec<String> = w
        .rehearsed()
        .into_iter()
        .filter(|l| l.ends_with(" opened") || l.ends_with(" refused"))
        .collect();
    assert_eq!(logins, ["own opened", "b42test refused", "none refused"]);
    let copies: i64 = sqlx::query_scalar("select count(*) from pg_database where datname like $1")
        .bind(format!("{}\\_%", w.db))
        .fetch_one(&w.pool)
        .await
        .unwrap();
    assert_eq!(copies, 0, "test-db holds a copy of live");
    w.assert_no_rehearsal_left();
    w.done().await;
}

/// Demo "A blocked deploy is installed by hand".
#[tokio::test]
async fn a_blocked_deploy_is_installed_by_hand_with_the_command_of_the_inbox_item() {
    let Some(container) = container() else { return };
    let w = World::new("byhand", container).await;
    // The old build cannot restart: its daemon does not start anew, here in the rehearsal.
    let old = w.commit_with(
        "old",
        "true",
        &noting("case \"$B42_HOME\" in */rehearsal) echo 'cannot restart' >&2; exit 1 ;; esac"),
        ":",
        "case \"$B42_HOME\" in */rehearsal) ;; *) db=@DB@; \
         psql -qc 'create table if not exists at_stop ()' ;; esac",
    );
    let new = w.commit("new", "true", HEALTHY);
    w.install_and_start(&old);
    w.watch().await;
    let pid = w.pid();

    let state = w.deploy(&new).await;
    w.assert_blocked(state, "start old", &old, &new, &pid).await;
    let body = w.exception().await;
    assert!(!body.contains("start old again: "), "{body}");
    assert!(!w.table("at_stop").await);

    // The command as the item gives it.
    let install = format!("b42 install {new}");
    let line = body
        .lines()
        .find(|l| l.contains(&install) && l.contains("B42_HOME="))
        .unwrap_or_else(|| panic!("no line with B42_HOME= and `{install}`: {body}"));
    let from = line.find("B42_HOME=").unwrap();
    let to = line.find(&install).unwrap() + install.len();
    let url = std::env::var("B42_TEST_DATABASE_URL").unwrap();
    let (server, _) = url.rsplit_once('/').unwrap();
    let out = Command::new("sh")
        .args(["-c", &line[from..to]])
        .env("B42_BIN", env!("CARGO_BIN_EXE_b42"))
        .env("B42_DATABASE_URL", format!("{server}/{}", w.db))
        .env("B42_DB_CONTAINER", &w.container)
        .env("B42_CONFIG", w.settings.home.join("no-config.toml"))
        .env("XDG_CONFIG_HOME", w.settings.home.join("xdg"))
        .env_remove("B42_HOME")
        .env_remove("B42_DEPLOY_WORKER")
        .env_remove("B42_SUPERVISED")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}: {out:?}", &line[from..to]);

    assert!(w.live_stops() >= 1, "the old build was not stopped");
    w.runs(&new).await;
    let dumps: Vec<PathBuf> = std::fs::read_dir(w.settings.home.join("backups"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(dumps.len(), 1, "{dumps:?}");
    let list = Command::new("docker")
        .args(["exec", "-i", &w.container, "pg_restore", "-l"])
        .stdin(std::fs::File::open(&dumps[0]).unwrap())
        .output()
        .unwrap();
    assert!(list.status.success(), "{list:?}");
    let list = String::from_utf8_lossy(&list.stdout);
    assert!(
        list.contains("at_stop"),
        "the backup was taken before the old build stopped: {list}"
    );
    w.done().await;
}

/// SYS-134: the default home needs no `B42_HOME=` before the command.
#[tokio::test]
async fn the_command_of_a_default_home_has_no_b42_home_before_it() {
    let child = Child {
        own_home: true,
        ..Child::default()
    };
    let Some(container) = container_with(child) else {
        return;
    };
    let mut w = World::new("defaulthome", container).await;
    let user = PathBuf::from(std::env::var_os("HOME").unwrap());
    w.settings.home = user.join(".local/share/bureau42");
    std::fs::create_dir_all(&w.settings.home).unwrap();
    let old = w.commit("old", "true", HEALTHY);
    let new = w.commit_with("new", "true", HEALTHY, "exit 0", ":");
    w.install_and_start(&old);

    assert_eq!(w.deploy(&new).await, State::Failed, "{}", w.logs());

    let body = w.exception().await;
    assert!(body.contains(&w.install_command(&old, &new)), "{body}");
    assert!(!body.contains("B42_HOME="), "{body}");
    w.done().await;
}

/// SYS-134: a rehearsal that cannot make its container counts as failed.
#[tokio::test]
async fn a_rehearsal_without_a_container_ends_the_deploy_as_failed() {
    let Some(container) = container() else { return };
    let w = World::new("nocontainer", container).await;
    let old = w.commit("old", "true", HEALTHY);
    let new = w.commit("new", "true", HEALTHY);
    w.install_and_start(&old);
    w.watch().await;
    let pid = w.pid();
    std::fs::write(notes().join("no-run"), "").unwrap();

    let state = w.deploy(&new).await;

    w.assert_blocked(state, "database", &old, &new, &pid).await;
    w.done().await;
}

/// SYS-134: a rehearsal that finds no herdr counts as failed.
#[tokio::test]
async fn a_rehearsal_without_a_herdr_ends_the_deploy_as_failed() {
    let child = Child {
        no_herdr: true,
        ..Child::default()
    };
    let Some(container) = container_with(child) else {
        return;
    };
    let path = std::env::var_os("PATH").unwrap();
    if std::env::split_paths(&path).any(|dir| dir.join("herdr").exists()) {
        eprintln!("skipped: herdr cannot be hidden");
        return;
    }
    let w = World::new("noherdr", container).await;
    let old = w.commit("old", "true", HEALTHY);
    let new = w.commit("new", "true", HEALTHY);
    w.install_and_start(&old);
    w.watch().await;
    let pid = w.pid();

    let state = w.deploy(&new).await;

    let log = w.logs();
    assert_eq!(state, State::Failed, "{log}");
    assert_eq!(w.live_stops(), 0, "{log}");
    assert_eq!(w.pid(), pid);
    assert_eq!(w.scalar("select count(*) from seen_holds").await, 0);
    w.runs(&old).await;
    let body = w.exception().await;
    assert!(body.contains("herdr"), "{body}");
    assert!(body.contains(&w.install_command(&old, &new)), "{body}");
    w.assert_no_rehearsal_left();
    w.done().await;
}

/// SYS-136: a leftover rehearsal is removed before anything else.
#[tokio::test]
async fn a_leftover_rehearsal_is_removed_before_anything_else() {
    let Some(container) = container() else { return };
    let mut w = World::new("leftover", container).await;
    let old = w.commit("old", "true", HEALTHY);
    let new = w.commit("new", "true", HEALTHY);
    w.install_and_start(&old);
    let folder = w.settings.home.join("rehearsal");
    let leave = || {
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("live.dump"), "rows").unwrap();
    };

    // Before the commit is even looked for.
    leave();
    let unknown = "0000000000000000000000000000000000000000";
    assert!(deploy(&w.settings, Some(unknown), &Quiet).await.is_err());
    assert!(!folder.exists(), "the leftover rehearsal is still there");

    // A build that fails never comes to a rehearsal, and there is no release to install.
    leave();
    w.settings.cargo = "false".into();
    assert_eq!(w.deploy(&new).await, State::Failed);
    assert!(!folder.exists(), "the leftover rehearsal is still there");
    let body = w.exception().await;
    assert!(!body.contains("b42 install"), "{body}");
    w.runs(&old).await;
    w.done().await;
}

/// The story's "Done when": real builds with a real herdr where both are there.
#[tokio::test]
async fn real_builds_are_rehearsed_with_a_real_herdr_where_both_are_there() {
    let Some(container) = container() else { return };
    let w = World::new("real", container).await;
    let old = w.commit("old", "true", HEALTHY);
    let new = w.commit("new", "true", HEALTHY);
    w.install_and_start(&old);
    // A deploy rehearses; the real builds below go through the same rehearsal.
    assert_eq!(w.deploy(&new).await, State::Done, "{}", w.logs());
    assert_in_order(&w.logs(), &passed_steps());

    let stand_in = notes().join("bin");
    let herdr = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .filter(|dir| *dir != stand_in)
        .map(|dir| dir.join("herdr"))
        .find(|p| p.is_file());
    let b42 = PathBuf::from(env!("CARGO_BIN_EXE_b42"));
    let b42d = b42.with_file_name("b42d");
    let Some(herdr) = herdr.filter(|_| b42d.is_file()) else {
        eprintln!("real builds not rehearsed: no herdr, or no b42d beside b42");
        w.done().await;
        return;
    };
    let built = notes().join("built");
    std::fs::create_dir_all(&built).unwrap();
    std::fs::copy(&b42, built.join("b42")).unwrap();
    std::fs::copy(&b42d, built.join("b42d")).unwrap();
    let (a, b) = ("e".repeat(40), "f".repeat(40));
    let home = &w.settings.home;
    release::install(home, &a, &built).unwrap();
    release::install(home, &b, &built).unwrap();
    let live = Target {
        home: home.clone(),
        env: Environment::Deploy(Vec::new()),
        database: w.settings.database.clone(),
        container: w.container.clone(),
        dump: home.join("backups/none.dump"),
        log: home.join("deploys/real.log"),
        deadline: None,
    };
    let lines = std::sync::Mutex::new(Vec::new());
    let log = |line: &str| lines.lock().unwrap().push(line.to_owned());
    let limits = Limits {
        all: Duration::from_secs(90),
        remove: Duration::from_secs(20),
        heartbeat: Duration::from_secs(30),
    };
    let id = i64::from(std::process::id());
    let result = Rehearsal::new(live, id, &a, &b, herdr, Vec::new())
        .run(limits, &log)
        .await;
    let lines = lines.into_inner().unwrap();
    result.unwrap_or_else(|f| panic!("{f:?}\n{lines:#?}"));
    w.assert_no_rehearsal_left();
    w.done().await;
}

#[test]
fn the_readme_tells_of_the_rehearsal_under_deploy() {
    let readme =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md")).unwrap();
    let deploy = readme
        .split_once("\n### Deploy\n")
        .expect("README has a Deploy section")
        .1;
    let deploy = deploy.split("\n### ").next().unwrap();
    let deploy = deploy.split("\n## ").next().unwrap();
    assert!(deploy.to_lowercase().contains("rehearsal"), "{deploy}");
}
