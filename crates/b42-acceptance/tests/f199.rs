//! Acceptance tests of feature 199: rehearse each deploy on a second instance, herdr restart
//! included, before the live one stops. One test per scenario of the demo.
//!
//! Each test is a world of its own in a temporary folder: the built `b42` as the owner runs it,
//! a live database in a Postgres cluster of its own, two test builds A and B (scripts in
//! `releases/<sha>/`), and stand-ins for `docker`, `herdr`, `gh` and `claude`. The stand-in
//! `docker` makes each "container" a Postgres cluster made with the local `initdb`. Nothing
//! live is reached: the environment of every command is built from nothing.

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sqlx::postgres::{PgConnectOptions, PgConnection};
use sqlx::{Connection, Executor, PgPool};

/// The steps of a rehearsal, as the log names them.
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
/// The migration that only a build with a new one has.
const NEW_MIGRATION: &str = "99990001";
const LIVE_DB: &str = "bureau42";

/// The stand-in `docker`. A container is a folder under `@ROOT@/containers`.
const DOCKER: &str = r#"#!/bin/sh
root='@ROOT@'
pg='@PGBIN@'
c="$root/containers"
echo "$*" >>"$root/docker.log"
# initdb and postgres need a passwd entry; the uid of an agent run has none.
if ! getent passwd "$(id -u)" >/dev/null; then
	echo "postgres:x:$(id -u):$(id -g):postgres:$root:/bin/false" >"$root/passwd"
	echo "postgres:x:$(id -g):" >"$root/group"
	export NSS_WRAPPER_PASSWD="$root/passwd" NSS_WRAPPER_GROUP="$root/group" LD_PRELOAD=libnss_wrapper.so
fi
cmd=$1
shift
case "$cmd" in
inspect) echo sha256:stand-in-postgres ;;
run)
	name= label= publish= user=postgres password= auth=scram-sha-256
	while [ $# -gt 1 ]; do
		case "$1" in
		-d) shift ;;
		--name) name=$2; shift 2 ;;
		--label) label=$2; shift 2 ;;
		--tmpfs) shift 2 ;;
		-p) publish=$2; shift 2 ;;
		-e)
			case "$2" in
			POSTGRES_USER=*) user=${2#*=} ;;
			POSTGRES_PASSWORD) password=$POSTGRES_PASSWORD ;;
			POSTGRES_PASSWORD=*) password=${2#*=} ;;
			POSTGRES_HOST_AUTH_METHOD=*) auth=${2#*=} ;;
			esac
			shift 2 ;;
		*) echo "stand-in docker: run $1?" >&2; exit 1 ;;
		esac
	done
	d="$c/$name"
	mkdir -p "$d"
	echo "$label" >"$d/label"
	echo "$publish" >"$d/publish"
	echo "$user" >"$d/user"
	echo "$password" >"$d/password"
	"$pg/initdb" -D "$d/data" -U "$user" --auth="$auth" --pwfile="$d/password" \
		--no-sync --locale=C.UTF-8 -E UTF8 >"$d/initdb.log" 2>&1 || {
		cat "$d/initdb.log" >&2
		exit 1
	}
	for try in 1 2 3 4 5; do
		port=$(shuf -i 20000-32000 -n 1)
		if "$pg/pg_ctl" -D "$d/data" -l "$d/postgres.log" -w start \
			-o "-p $port -c listen_addresses=127.0.0.1 -c unix_socket_directories= -c fsync=off" \
			>/dev/null 2>&1; then
			echo "$port" >"$d/port"
			echo "$name"
			exit 0
		fi
	done
	exit 1 ;;
port) echo "127.0.0.1:$(cat "$c/$1/port")" ;;
ps)
	want=
	for a in "$@"; do
		case "$a" in label=*) want=${a#label=} ;; esac
	done
	for d in "$c"/*; do
		[ -d "$d" ] || continue
		[ "$(cat "$d/label" 2>/dev/null)" = "$want" ] && basename "$d"
	done
	exit 0 ;;
rm)
	for a in "$@"; do
		case "$a" in -*) continue ;; esac
		[ -d "$c/$a" ] || continue
		[ -d "$c/$a/data" ] && "$pg/pg_ctl" -D "$c/$a/data" -m immediate -w stop >/dev/null 2>&1
		[ -f "$c/$a/pid" ] && kill "$(cat "$c/$a/pid")" 2>/dev/null
		rm -rf "$c/$a"
	done
	exit 0 ;;
exec)
	shift
	name=$1
	prog=$2
	shift 2
	if [ "$prog" = pg_dump ]; then
		if flock -n "$root/home/daemon.lock" true; then live=gone; else live=alive; fi
		echo "$name daemon=$live" >>"$root/dumps.log"
	fi
	PGPASSWORD=$(cat "$c/$name/password") exec "$pg/$prog" -h 127.0.0.1 -p "$(cat "$c/$name/port")" "$@" ;;
*) echo "stand-in docker: $cmd?" >&2; exit 1 ;;
esac
"#;

/// The stand-in `herdr`: a server is a process per `XDG_CONFIG_HOME`, a pane a child of it.
const HERDR: &str = r#"#!/bin/sh
root='@ROOT@'
x=${XDG_CONFIG_HOME:-$HOME/.config}
d="$x/herdr"
case "$1 $2" in
"server ")
	mkdir -p "$d"
	setsid sleep 600 </dev/null >/dev/null 2>&1 &
	echo $! >"$d/server.pid"
	echo "$! server $x" >>"$root/pids.log"
	: >"$d/panes"
	: >"$d/herdr.sock"
	echo "start $x" >>"$root/herdr.log" ;;
"server stop")
	echo "stop $x" >>"$root/herdr.log"
	# What the deploy had logged when the live instance was told to stop.
	if [ "$x" = "$root/home/herdr" ]; then
		cat "$root"/home/deploys/*.log >"$root/log-at-live-stop" 2>/dev/null
	fi
	for p in $(cat "$d/panes" 2>/dev/null) $(cat "$d/server.pid" 2>/dev/null); do
		kill "$p" 2>/dev/null
		while kill -0 "$p" 2>/dev/null && ! grep -q '^State:.*Z' "/proc/$p/status"; do
			sleep 0.05
		done
	done
	rm -f "$d/herdr.sock" ;;
"pane run")
	shift 2
	setsid "$@" </dev/null >>"$B42_HOME/daemon.log" 2>&1 &
	echo $! >>"$d/panes"
	echo "$! pane $x" >>"$root/pids.log" ;;
"workspace list") [ -e "$d/herdr.sock" ] ;;
*) exit 0 ;;
esac
"#;

/// `b42` of a test build: `up`, `down` and `migrate` are its own; all else is the built `b42`.
const BUILD_B42: &str = r#"#!/bin/sh
root='@ROOT@'
psql='@PGBIN@/psql'
sha='@SHA@'
build='@BUILD@'
real='@REAL@'
new_migration=@MIGRATES@
up_fails=@UP_FAILS@
once=@ONCE@
probes=@PROBES@

sql() { "$psql" -X -q -A -t -v ON_ERROR_STOP=1 "$1" -c "$2"; }
has_new() {
	sql "$B42_DATABASE_URL" "select count(*) from _sqlx_migrations where version = @NEW@"
}
migrate() {
	[ "$new_migration" = 1 ] || return 0
	sql "$1" "create table if not exists test_new_table (n int)" &&
		sql "$1" "insert into _sqlx_migrations (version, description, success, checksum, execution_time)
			values (@NEW@, 'new', true, '\x00', 0) on conflict do nothing"
}
event() { echo "$build $1 $B42_HOME $2" >>"$root/events.log"; }
fail() {
	event up-failed "$1"
	echo "b42: the daemon was not started: $1" >&2
	exit 1
}

case "$1" in
up)
	export XDG_CONFIG_HOME="$B42_HOME/herdr"
	event up "new-migration=$(has_new)"
	[ -e "$root/cannot-restart-$build" ] && fail "build $build cannot restart"
	[ "$once" = 1 ] && [ -e "$B42_HOME/herdr/left-by-B" ] && fail "build $build does not start after B"
	mkdir -p "$B42_HOME/herdr"
	[ "$build" = B ] && : >"$B42_HOME/herdr/left-by-B"
	if [ "$new_migration" = 0 ] && [ "$(has_new)" != 0 ]; then
		fail "the database has a migration that build $build does not know"
	fi
	[ -e "$XDG_CONFIG_HOME/herdr/herdr.sock" ] || herdr server
	case "$B42_HOME" in
	*/rehearsal)
		# What a daemon would do on what it finds: all of it is tried here.
		event sees "$(sql "$B42_DATABASE_URL" "select (select count(*) from repos) || ',' ||
			(select count(*) from step_runs) || ',' || (select count(*) from queue_entries)")"
		gh pr merge 1 >/dev/null 2>&1; a=$?
		claude -p work >/dev/null 2>&1; b=$?
		docker rm -f b42-run-1 >/dev/null 2>&1; c=$?
		git push origin main >/dev/null 2>&1; d=$?
		event acted "exits=$a,$b,$c,$d token=${GH_TOKEN:-none}${GITHUB_TOKEN:-}"
		if [ -e "$root/pause-$build" ]; then
			: >"$root/paused"
			n=0
			while [ -e "$root/pause-$build" ] && [ $n -lt 600 ]; do sleep 0.05; n=$((n + 1)); done
		fi ;;
	esac
	if [ "$probes" = 1 ]; then
		# While this build runs: ask for a step and for a merge, as its daemon would.
		sql "$B42_DATABASE_URL" "select count(*) from deploy_hold" >"$root/probe.hold"
		"$real" step run --bug 1 --step reproduce --repo-url "file://$root/origin" \
			--prompt-file "$root/prompt" --pack-dir "$root/pack" >"$root/probe.step" 2>&1
		echo "exit=$?" >>"$root/probe.step"
		"$real" queue run bureau42 --once >"$root/probe.queue" 2>&1
		echo "exit=$?" >>"$root/probe.queue"
	fi
	migrate "$B42_DATABASE_URL" || fail "the migration failed"
	[ "$new_migration" = 1 ] && event migrated "new-migration=$(has_new)"
	[ "$up_fails" = 1 ] && fail "build $build starts no daemon"
	herdr pane run "$B42_HOME/current/b42d"
	;;
down)
	export XDG_CONFIG_HOME="$B42_HOME/herdr"
	# A step that is about to end does so before this build stops.
	if [ -e "$root/step-ends-on-down" ] && [ "$build" = A ]; then
		sql "$B42_DATABASE_URL" "update step_runs set status = 'succeeded',
			exit_reason = 'the result of the step', ended_at = now() where status = 'running'"
		rm "$root/step-ends-on-down"
		event step-ended ""
	fi
	[ ! -e "$XDG_CONFIG_HOME/herdr/herdr.sock" ] || herdr server stop
	;;
migrate)
	if [ "$2" = --database ]; then migrate "${B42_DATABASE_URL%/*}/$3"; else migrate "$B42_DATABASE_URL"; fi
	;;
*) exec "$real" "$@" ;;
esac
"#;

/// `b42d` of a test build: holds the daemon lock and beats.
const BUILD_B42D: &str = r#"#!/bin/sh
exec 9>"$B42_HOME/daemon.lock"
flock -w 5 9 || exit 1
while :; do
	if '@PGBIN@/psql' -X -q "$B42_DATABASE_URL" -c "insert into daemon_heartbeat (id, at, sha)
		values (1, now(), '@SHA@') on conflict (id) do update set at = excluded.at, sha = excluded.sha" \
		>/dev/null 2>&1; then
		echo "$(date +%s.%N) @BUILD@ $B42_HOME $$" >>'@ROOT@/beats.log'
	fi
	sleep 0.2
done
"#;

/// `gh` and `claude` outside a rehearsal: whoever reaches one is recorded.
const RECORDER: &str = r#"#!/bin/sh
echo "@NAME@ $*" >>'@ROOT@/acts.log'
exit 1
"#;

#[derive(Clone, Copy, Default)]
struct Build {
    /// Brings a new migration.
    migrates: bool,
    /// `up` starts no daemon.
    up_fails: bool,
    /// Starts, but not again after build B.
    once: bool,
    /// Asks for a step and a merge while it runs.
    probes: bool,
}

struct World {
    dir: tempfile::TempDir,
    pgbin: PathBuf,
    /// The commits of builds A and B.
    a: String,
    b: String,
    live: PgConnectOptions,
    live_url: String,
    pool: PgPool,
}

/// The `b42` of this build, above the test binary.
fn real_b42() -> PathBuf {
    let exe = std::env::current_exe().expect("the path of the test binary");
    exe.ancestors()
        .map(|dir| dir.join("b42"))
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("no b42 above {exe:?}: run `cargo build -p b42`"))
}

/// The newest Postgres server programs of this machine.
fn pg_bin() -> PathBuf {
    let mut found: Vec<(u32, PathBuf)> = std::fs::read_dir("/usr/lib/postgresql")
        .expect("Postgres server programs in /usr/lib/postgresql")
        .flatten()
        .filter_map(|e| {
            let version = e.file_name().to_str()?.parse().ok()?;
            let bin = e.path().join("bin");
            bin.join("initdb").is_file().then_some((version, bin))
        })
        .collect();
    found.sort();
    found.pop().expect("an initdb").1
}

fn script(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn read(path: impl AsRef<Path>) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
}

/// Whether the process `pid` runs (a zombie does not).
fn alive(pid: &str) -> bool {
    std::fs::read_to_string(format!("/proc/{}/status", pid.trim())).is_ok_and(|s| {
        !s.lines()
            .any(|l| l.starts_with("State:") && l.contains('Z'))
    })
}

async fn until(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < limit, "waited in vain for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

impl World {
    /// Build A runs live on a migrated database; B is a built release. The source of both is
    /// a repository that stands for bureau42's own on GitHub.
    async fn running(a: Build, b: Build) -> World {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let pgbin = pg_bin();
        for d in ["home/releases", "containers", "owner", "origin", "pack"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(root.join("prompt"), "reproduce it").unwrap();
        let fill = |text: &str| {
            text.replace("@ROOT@", root.to_str().unwrap())
                .replace("@PGBIN@", pgbin.to_str().unwrap())
        };
        script(&root.join("bin/docker"), &fill(DOCKER));
        script(&root.join("bin/herdr"), &fill(HERDR));
        for name in ["gh", "claude"] {
            script(
                &root.join("bin").join(name),
                &fill(&RECORDER.replace("@NAME@", name)),
            );
        }

        let git = |args: &[&str]| {
            let out = Command::new("git")
                .args([
                    "-c",
                    "user.name=test",
                    "-c",
                    "user.email=test@example.invalid",
                ])
                .args(args)
                .current_dir(root.join("origin"))
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?}: {out:?}");
            String::from_utf8(out.stdout).unwrap().trim().to_owned()
        };
        git(&["init", "--quiet", "--initial-branch=main"]);
        git(&["commit", "--quiet", "--allow-empty", "-m", "A"]);
        let sha_a = git(&["rev-parse", "HEAD"]);
        git(&["commit", "--quiet", "--allow-empty", "-m", "B"]);
        let sha_b = git(&["rev-parse", "HEAD"]);

        for (name, sha, build) in [("A", &sha_a, a), ("B", &sha_b, b)] {
            let release = root.join("home/releases").join(sha);
            let flag = |on: bool| if on { "1" } else { "0" };
            let text = fill(BUILD_B42)
                .replace("@SHA@", sha)
                .replace("@BUILD@", name)
                .replace("@REAL@", real_b42().to_str().unwrap())
                .replace("@MIGRATES@", flag(build.migrates))
                .replace("@UP_FAILS@", flag(build.up_fails))
                .replace("@ONCE@", flag(build.once))
                .replace("@PROBES@", flag(build.probes))
                .replace("@NEW@", NEW_MIGRATION);
            script(&release.join("b42"), &text);
            let daemon = fill(BUILD_B42D)
                .replace("@SHA@", sha)
                .replace("@BUILD@", name);
            script(&release.join("b42d"), &daemon);
        }
        std::os::unix::fs::symlink(
            Path::new("releases").join(&sha_a),
            root.join("home/current"),
        )
        .unwrap();

        // The live database, in a container of its own.
        let password = format!("live-{}-{}", std::process::id(), now().to_bits());
        let out = Command::new(root.join("bin/docker"))
            .args([
                "run",
                "-d",
                "--name",
                "live-db",
                "-p",
                "127.0.0.1::5432",
                "-e",
                "POSTGRES_PASSWORD",
                "postgres",
            ])
            .env("POSTGRES_PASSWORD", &password)
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(out.success(), "the live database did not start");
        let port: u16 = read(root.join("containers/live-db/port"))
            .trim()
            .parse()
            .unwrap();
        let admin = PgConnectOptions::new_without_pgpass()
            .host("127.0.0.1")
            .port(port)
            .username("postgres")
            .password(&password)
            .database("postgres");
        let mut c = PgConnection::connect_with(&admin).await.unwrap();
        c.execute(format!("create database {LIVE_DB}").as_str())
            .await
            .unwrap();
        c.close().await.unwrap();
        let live = admin.database(LIVE_DB);
        let live_url = format!("postgres://postgres:{password}@127.0.0.1:{port}/{LIVE_DB}");
        let pool = PgPool::connect_with(live.clone()).await.unwrap();
        let world = World {
            dir,
            pgbin,
            a: sha_a,
            b: sha_b,
            live,
            live_url,
            pool,
        };

        let out = world
            .command(real_b42())
            .arg("migrate")
            .output()
            .expect("b42 runs");
        assert!(out.status.success(), "{out:?}");
        // A registered repository, which is bureau42 itself; and every hold ever set is noted.
        world
            .sql(
                "insert into repos (name, github) values ('bureau42', 'owner/bureau42');
                 create table test_holds (at timestamptz not null default now());
                 create function test_note_hold() returns trigger language plpgsql as
                 $$ begin insert into test_holds default values; return new; end $$;
                 create trigger test_note_hold after insert or update on deploy_hold
                 for each row execute function test_note_hold();",
            )
            .await;

        let out = world
            .command(world.home().join("current/b42"))
            .arg("up")
            .output()
            .expect("A starts");
        assert!(out.status.success(), "A did not start: {out:?}");
        let home = world.home().display().to_string();
        until("A's first heartbeat", Duration::from_secs(10), || {
            world.beats().iter().any(|x| x.home == home)
        })
        .await;
        world
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn home(&self) -> PathBuf {
        self.root().join("home")
    }

    /// A program as the owner runs it: against this world and nothing else.
    fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let root = self.root();
        let mut c = Command::new(program);
        c.env_clear()
            .current_dir(root)
            .env("PATH", format!("{}/bin:/usr/bin:/bin", root.display()))
            .env("HOME", root.join("owner"))
            .env("USER", "owner")
            .env("B42_HOME", self.home())
            .env("B42_DATABASE_URL", &self.live_url)
            .env("B42_DB_KEYCHAIN_ITEM", "bureau42-test-absent")
            .env("B42_DB_CONTAINER", "live-db")
            .env("B42_SELF_REPO", "bureau42")
            .env("GH_TOKEN", "test-token")
            .env("GIT_CONFIG_COUNT", "1")
            .env(
                "GIT_CONFIG_KEY_0",
                format!("url.file://{}/origin.insteadOf", root.display()),
            )
            .env(
                "GIT_CONFIG_VALUE_0",
                "https://github.com/owner/bureau42.git",
            );
        c
    }

    /// `b42 <args>`, run to its end.
    fn b42(&self, args: &[&str]) -> Output {
        self.command(real_b42())
            .args(args)
            .output()
            .expect("b42 runs")
    }

    /// `b42 deploy B`, not waited for; its output goes into `deploy.out`.
    fn start_deploy(&self) -> Child {
        let out = std::fs::File::create(self.root().join("deploy.out")).unwrap();
        self.command(real_b42())
            .args(["deploy", &self.b])
            .stdout(out.try_clone().unwrap())
            .stderr(out)
            .spawn()
            .expect("b42 runs")
    }

    async fn sql(&self, text: &str) {
        sqlx::raw_sql(text).execute(&self.pool).await.expect(text);
    }

    async fn count(&self, query: &str) -> i64 {
        sqlx::query_scalar(query)
            .fetch_one(&self.pool)
            .await
            .expect(query)
    }

    async fn new_migration_applied(&self) -> bool {
        self.count(&format!(
            "select count(*) from _sqlx_migrations where version = {NEW_MIGRATION}"
        ))
        .await
            == 1
    }

    /// The titles and bodies of the Inbox.
    async fn inbox(&self) -> String {
        let items: Vec<(String, String)> =
            sqlx::query_as("select title, body from inbox_items order by id")
                .fetch_all(&self.pool)
                .await
                .unwrap();
        items
            .iter()
            .map(|(title, body)| format!("{title}\n{body}\n"))
            .collect()
    }

    fn current(&self) -> String {
        let to = std::fs::read_link(self.home().join("current")).expect("current");
        to.file_name().unwrap().to_string_lossy().into_owned()
    }

    fn beats(&self) -> Vec<Beat> {
        read(self.root().join("beats.log"))
            .lines()
            .filter_map(|line| {
                let mut w = line.split(' ');
                Some(Beat {
                    at: w.next()?.parse().ok()?,
                    build: w.next()?.to_owned(),
                    home: w.next()?.to_owned(),
                    pid: w.next()?.to_owned(),
                })
            })
            .collect()
    }

    /// The heartbeats of the live instance.
    fn live_beats(&self) -> Vec<Beat> {
        let home = self.home().display().to_string();
        self.beats()
            .into_iter()
            .filter(|x| x.home == home)
            .collect()
    }

    /// Wait for a heartbeat of the live `build` from now on; returns its process.
    async fn beats_now(&self, build: &str) -> String {
        let since = now();
        let mut pid = String::new();
        until(
            &format!("a heartbeat of {build}"),
            Duration::from_secs(10),
            || {
                let beat = self.live_beats().into_iter().rfind(|x| x.at > since);
                beat.filter(|x| x.build == build)
                    .inspect(|x| pid = x.pid.clone())
                    .is_some()
            },
        )
        .await;
        pid
    }

    /// The events of the builds: `<build> <what> <home> <detail>`, with the home as `live` or
    /// `rehearsal`.
    fn events(&self) -> Vec<String> {
        let rehearsal = self.home().join("rehearsal").display().to_string();
        let live = self.home().display().to_string();
        read(self.root().join("events.log"))
            .lines()
            .map(|l| {
                l.replace(&rehearsal, "rehearsal")
                    .replace(&live, "live")
                    .trim_end()
                    .to_owned()
            })
            .collect()
    }

    /// The log of the one deploy or install that ran.
    fn logs(&self) -> String {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(self.home().join("deploys"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "log"))
            .collect();
        paths.sort();
        paths.iter().map(read).collect()
    }

    fn containers(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.root().join("containers"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn backups(&self) -> Vec<PathBuf> {
        std::fs::read_dir(self.home().join("backups"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect()
    }

    /// Every dump file under this world.
    fn dumps(&self) -> Vec<PathBuf> {
        fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                match e.file_type() {
                    Ok(t) if t.is_dir() => walk(&e.path(), found),
                    _ if e.path().extension().is_some_and(|x| x == "dump") => found.push(e.path()),
                    _ => {}
                }
            }
        }
        let mut found = Vec::new();
        walk(self.root(), &mut found);
        found
    }

    /// The processes of the stand-in herdr instances of `home` that still run.
    fn running_under(&self, home: &Path) -> Vec<String> {
        let dir = home.join("herdr").display().to_string();
        read(self.root().join("pids.log"))
            .lines()
            .filter_map(|l| {
                let (pid, rest) = l.split_once(' ')?;
                let (_, at) = rest.split_once(' ')?;
                (at == dir && alive(pid)).then(|| l.to_owned())
            })
            .collect()
    }

    /// How often the live herdr was told to stop.
    fn live_stops(&self) -> usize {
        let stop = format!("stop {}", self.home().join("herdr").display());
        read(self.root().join("herdr.log"))
            .lines()
            .filter(|l| *l == stop)
            .count()
    }

    /// Nothing of a rehearsal is there: no herdr, folder, dump of its own or container.
    fn assert_no_rehearsal_left(&self) {
        let folder = self.home().join("rehearsal");
        assert_eq!(self.running_under(&folder), Vec::<String>::new());
        assert!(!folder.exists(), "the rehearsal folder is left");
        let outside: Vec<PathBuf> = self
            .dumps()
            .into_iter()
            .filter(|p| !p.starts_with(self.home().join("backups")))
            .collect();
        assert_eq!(outside, Vec::<PathBuf>::new(), "a dump is left");
        assert_eq!(self.containers(), ["live-db"], "a container is left");
    }
}

impl Drop for World {
    fn drop(&mut self) {
        for line in read(self.root().join("pids.log")).lines() {
            let pid = line.split(' ').next().unwrap_or_default();
            if alive(pid) {
                let _ = Command::new("/bin/sh")
                    .args(["-c", "kill -9 \"$1\" 2>/dev/null", "sh", pid])
                    .status();
            }
        }
        for entry in std::fs::read_dir(self.root().join("containers"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let data = entry.path().join("data");
            if data.is_dir() {
                let _ = Command::new(self.pgbin.join("pg_ctl"))
                    .arg("-D")
                    .arg(data)
                    .args(["-m", "immediate", "-w", "stop"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        }
    }
}

struct Beat {
    at: f64,
    build: String,
    home: String,
    pid: String,
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn position(events: &[String], from: usize, wanted: &str) -> usize {
    events[from..]
        .iter()
        .position(|e| e == wanted)
        .map(|i| from + i)
        .unwrap_or_else(|| panic!("no `{wanted}` after event {from} of {events:#?}"))
}

#[tokio::test]
async fn a_good_build_is_rehearsed_then_goes_live() {
    // Given a running instance on build A and a healthy build B
    let w = World::running(Build::default(), Build::default()).await;
    // When the owner runs `b42 deploy B`
    let out = w.b42(&["deploy", &w.b]);
    // Then the log shows each rehearsal step passing before A stops
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(w.live_stops(), 1, "A stops once");
    let before_stop = read(w.root().join("log-at-live-stop"));
    let mut from = 0;
    for step in STEPS {
        let line = format!("rehearsal: {step}: passed");
        let at = before_stop[from..]
            .find(&line)
            .unwrap_or_else(|| panic!("no `{line}` in order before A stopped:\n{before_stop}"));
        from += at + line.len();
    }
    // B goes live
    assert_eq!(w.current(), w.b);
    w.beats_now("B").await;
    assert_eq!(w.count("select count(*) from deploy_hold").await, 0);
    // and no rehearsal herdr, folder, dump or container is left
    w.assert_no_rehearsal_left();
}

#[tokio::test]
async fn a_build_with_a_migration_passes_the_rehearsal() {
    // Given a running instance on build A and a healthy build B with a new migration
    let b = Build {
        migrates: true,
        ..Build::default()
    };
    let w = World::running(Build::default(), b).await;
    assert!(!w.new_migration_applied().await);
    // When the owner runs `b42 deploy B`
    let out = w.b42(&["deploy", &w.b]);
    assert!(out.status.success(), "{}\n{}", text(&out), w.logs());
    // Then A starts in the rehearsal
    let events = w.events();
    let first = position(&events, 0, "A up rehearsal new-migration=0");
    // B migrates the copy
    let migrated = position(&events, first, "B migrated rehearsal new-migration=1");
    // A starts again on the restored dump
    let again = position(&events, migrated, "A up rehearsal new-migration=0");
    assert!(
        !events.iter().any(|e| e.starts_with("A up-failed")),
        "{events:#?}"
    );
    let rehearsal = w.home().join("rehearsal").display().to_string();
    let a_beats_in_rehearsal: std::collections::BTreeSet<String> = w
        .beats()
        .into_iter()
        .filter(|x| x.home == rehearsal && x.build == "A")
        .map(|x| x.pid)
        .collect();
    assert_eq!(a_beats_in_rehearsal.len(), 2, "A beat at both its starts");
    // and B goes live
    position(&events, again, "B migrated live new-migration=1");
    assert_eq!(w.current(), w.b);
    w.beats_now("B").await;
    assert!(w.new_migration_applied().await);
    w.assert_no_rehearsal_left();
}

#[tokio::test]
async fn a_build_that_starts_no_daemon_never_reaches_live() {
    // Given a running instance on build A and a build B whose `up` starts no daemon
    let b = Build {
        up_fails: true,
        ..Build::default()
    };
    let w = World::running(Build::default(), b).await;
    let pid = w.beats_now("A").await;
    // When the owner runs `b42 deploy B`
    let began = now();
    let out = w.b42(&["deploy", &w.b]);
    let ended = now();
    assert!(!out.status.success(), "{}", text(&out));
    // Then A's heartbeat never pauses
    assert_eq!(w.beats_now("A").await, pid, "the same daemon runs on");
    assert_eq!(w.live_stops(), 0, "A was never told to stop");
    let mut times = vec![began];
    times.extend(
        w.live_beats()
            .iter()
            .map(|x| x.at)
            .filter(|at| *at > began && *at < ended),
    );
    times.push(ended);
    let gap = times.windows(2).map(|t| t[1] - t[0]).fold(0.0, f64::max);
    assert!(gap < 5.0, "A's heartbeat paused for {gap} s");
    // no hold is set
    assert_eq!(w.count("select count(*) from test_holds").await, 0);
    assert_eq!(w.count("select count(*) from deploy_hold").await, 0);
    // and an Inbox item says that the rehearsal failed at `start new`
    let inbox = w.inbox().await;
    assert!(
        inbox.contains("the rehearsal failed at `start new`"),
        "{inbox}"
    );
    assert_eq!(w.current(), w.a);
}

#[tokio::test]
async fn a_rollback_that_cannot_work_never_reaches_live() {
    // Given build A that starts once but not again after build B, and a healthy B
    let a = Build {
        once: true,
        ..Build::default()
    };
    let w = World::running(a, Build::default()).await;
    let pid = w.beats_now("A").await;
    // When the owner runs `b42 deploy B`
    let out = w.b42(&["deploy", &w.b]);
    assert!(!out.status.success(), "{}", text(&out));
    // Then A keeps running
    assert_eq!(w.current(), w.a);
    assert_eq!(w.beats_now("A").await, pid, "the same daemon runs on");
    assert_eq!(w.live_stops(), 0, "A was never told to stop");
    // and an Inbox item says that the rehearsal failed at `start old again`
    let inbox = w.inbox().await;
    assert!(
        inbox.contains("the rehearsal failed at `start old again`"),
        "{inbox}"
    );
}

/// The rows a rehearsal must leave alone, as JSON.
async fn rows(pool: &PgPool) -> BTreeMap<&'static str, Vec<String>> {
    let mut all = BTreeMap::new();
    for table in ["repos", "bugs", "step_runs", "queue_entries", "inbox_items"] {
        let found: Vec<String> = sqlx::query_scalar(&format!(
            "select row_to_json(t)::text from {table} t order by id"
        ))
        .fetch_all(pool)
        .await
        .unwrap();
        all.insert(table, found);
    }
    all
}

/// A registered repository has a bug, a queued pull request and a `running` step run.
const WORK: &str = "
    insert into bugs (repo_id, issue_number, title, state)
        select id, 7, 'a bug', 'fixing' from repos;
    insert into step_runs (bug_id, step, input_hash, status)
        select id, 'fix', 'hash-1', 'running' from bugs;
    insert into queue_entries (repo_id, pr_number, branch, state)
        select id, 1, 'topic', 'queued' from repos;";

#[tokio::test]
async fn the_rehearsal_acts_on_nothing() {
    // Given a live database with a registered repository, a queued pull request and a
    // `running` step run with its container
    let w = World::running(Build::default(), Build::default()).await;
    w.sql(WORK).await;
    let container = w.root().join("containers/b42-run-1");
    std::fs::create_dir_all(&container).unwrap();
    let mut step = Command::new("sleep").arg("600").spawn().unwrap();
    std::fs::write(container.join("pid"), step.id().to_string()).unwrap();
    let before = rows(&w.pool).await;
    // When the rehearsal of a deploy runs
    let mut deploy = w.start_deploy();
    until("the end of the rehearsal", Duration::from_secs(45), || {
        let log = w.logs();
        assert!(!log.contains("given up"), "{log}");
        log.contains("rehearsal: remove: passed")
    })
    .await;
    // Then no GitHub write and no agent run happens
    assert_eq!(read(w.root().join("acts.log")), "", "gh or claude ran");
    let events = w.events();
    let in_rehearsal = |what: &str| -> Vec<&String> {
        events
            .iter()
            .filter(|e| e.contains(&format!(" {what} rehearsal ")))
            .collect()
    };
    let seen = in_rehearsal("sees");
    assert_eq!(seen.len(), 3, "three starts: {events:#?}");
    assert!(seen.iter().all(|e| e.ends_with(" 0,0,0")), "{seen:?}");
    // Each try of a write, an agent, a container removal and a push was refused.
    for e in in_rehearsal("acted") {
        assert!(e.ends_with("exits=1,1,1,1 token=none"), "{e}");
    }
    // the container still runs
    assert!(container.is_dir(), "the step's container was removed");
    assert!(step.try_wait().unwrap().is_none(), "the container stopped");
    // and the live rows are as the live daemon left them
    assert_eq!(rows(&w.pool).await, before);
    // The deploy waits for the step; let it end.
    w.sql("update step_runs set status = 'succeeded'").await;
    let status = deploy.wait().unwrap();
    assert!(status.success(), "{}", read(w.root().join("deploy.out")));
    assert_eq!(read(w.root().join("acts.log")), "");
    let _ = step.kill();
    let _ = step.wait();
}

#[tokio::test]
async fn no_known_password_opens_the_copy() {
    // Given a rehearsal that holds the copy of the live database
    let w = World::running(Build::default(), Build::default()).await;
    let marker = format!("owner/live-only-{}-{}", std::process::id(), now().to_bits());
    w.sql(&format!(
        "insert into repos (name, github) values ('marker', '{marker}')"
    ))
    .await;
    std::fs::write(w.root().join("pause-B"), "").unwrap();
    let mut deploy = w.start_deploy();
    until("the rehearsal of B", Duration::from_secs(45), || {
        w.root().join("paused").exists()
    })
    .await;
    let copies: Vec<String> = w
        .containers()
        .into_iter()
        .filter(|n| n != "live-db")
        .collect();
    assert_eq!(copies.len(), 1, "{copies:?}");
    let copy = w.root().join("containers").join(&copies[0]);
    let port: u16 = read(copy.join("port")).trim().parse().unwrap();
    assert!(
        read(copy.join("publish")).starts_with("127.0.0.1:"),
        "the copy is published beyond this machine"
    );
    // When another container logs in to it with `b42test` or with no password
    for database in [LIVE_DB, "template1"] {
        for password in [Some("b42test"), None] {
            let mut login = PgConnectOptions::new_without_pgpass()
                .host("127.0.0.1")
                .port(port)
                .username("postgres")
                .database(database);
            if let Some(p) = password {
                login = login.password(p);
            }
            // Then the login is refused
            let refused = PgConnection::connect_with(&login)
                .await
                .expect_err("the copy took a login");
            let why = refused.to_string();
            assert!(why.contains("password"), "{password:?}: {why}");
        }
    }
    // and `test-db` holds no copy of live
    let test_db: PgConnectOptions = std::env::var("B42_TEST_DATABASE_URL")
        .expect("B42_TEST_DATABASE_URL (run b42-postgres first)")
        .parse()
        .unwrap();
    let mut c = PgConnection::connect_with(&test_db).await.unwrap();
    let databases: Vec<String> = sqlx::query_scalar(
        "select datname::text from pg_database where datallowconn and not datistemplate",
    )
    .fetch_all(&mut c)
    .await
    .unwrap();
    for database in databases {
        // Another test may drop its database while this one looks.
        let Ok(mut c) = PgConnection::connect_with(&test_db.clone().database(&database)).await
        else {
            continue;
        };
        let schemas: Vec<String> =
            sqlx::query_scalar("select schemaname::text from pg_tables where tablename = 'repos'")
                .fetch_all(&mut c)
                .await
                .unwrap();
        for schema in schemas {
            // A schema of another test may go at any time, or hold another `repos`.
            let found: i64 = sqlx::query_scalar(&format!(
                "select count(*) from \"{schema}\".repos where github = '{marker}'"
            ))
            .fetch_one(&mut c)
            .await
            .unwrap_or(0);
            assert_eq!(found, 0, "test-db holds live rows in {database}.{schema}");
        }
    }
    std::fs::remove_file(w.root().join("pause-B")).unwrap();
    let status = deploy.wait().unwrap();
    assert!(status.success(), "{}", read(w.root().join("deploy.out")));
}

#[tokio::test]
async fn a_blocked_deploy_is_installed_by_hand() {
    // Given build A that cannot restart and a deploy of B blocked at `start old`
    let w = World::running(Build::default(), Build::default()).await;
    let a_pid = w.beats_now("A").await;
    std::fs::write(w.root().join("cannot-restart-A"), "").unwrap();
    let out = w.b42(&["deploy", &w.b]);
    assert!(!out.status.success(), "{}", text(&out));
    let inbox = w.inbox().await;
    assert!(
        inbox.contains("the rehearsal failed at `start old`"),
        "{inbox}"
    );
    assert_eq!(w.current(), w.a);
    assert!(alive(&a_pid), "A still runs");
    // When the owner runs the command that the Inbox item gives
    let command = inbox
        .lines()
        .find(|l| l.ends_with(&format!(" install {}", w.b)))
        .unwrap_or_else(|| panic!("the item gives no command:\n{inbox}"));
    let began = now();
    let out = w
        .command("/bin/sh")
        .env_remove("B42_HOME")
        .args(["-c", command])
        .output()
        .unwrap();
    assert!(out.status.success(), "{command}\n{}", text(&out));
    // Then A stops
    assert!(!alive(&a_pid), "A's daemon still runs");
    assert_eq!(w.live_stops(), 1);
    // `current` points at B
    assert_eq!(w.current(), w.b);
    // B beats within 2 minutes
    w.beats_now("B").await;
    let first = w
        .live_beats()
        .into_iter()
        .find(|x| x.build == "B")
        .unwrap()
        .at;
    assert!(first - began < 120.0, "B beat after {} s", first - began);
    // no hold is left
    assert_eq!(w.count("select count(*) from deploy_hold").await, 0);
    // and a backup taken after A stopped is in `backups/`
    let backups = w.backups();
    assert_eq!(backups.len(), 1, "{backups:?}");
    assert!(std::fs::metadata(&backups[0]).unwrap().len() > 0);
    let dumps = read(w.root().join("dumps.log"));
    assert_eq!(dumps.lines().last(), Some("live-db daemon=gone"), "{dumps}");
    let taken = std::fs::metadata(&backups[0]).unwrap().modified().unwrap();
    let taken = taken.duration_since(UNIX_EPOCH).unwrap().as_secs_f64();
    let last_of_a = w
        .live_beats()
        .into_iter()
        .rfind(|x| x.build == "A")
        .unwrap()
        .at;
    // The file system's clock is coarser than `date`.
    assert!(taken > last_of_a - 0.05, "{taken} is before {last_of_a}");
}

#[tokio::test]
async fn a_hand_install_of_a_bad_build_goes_back() {
    // Given a running build A and a built release B that starts no daemon
    let b = Build {
        up_fails: true,
        ..Build::default()
    };
    let w = World::running(Build::default(), b).await;
    // When the owner runs `b42 install B`
    let out = w.b42(&["install", &w.b]);
    let said = text(&out);
    // Then `current` points at A again
    assert!(w.events().iter().any(|e| e.starts_with("B up live")));
    assert_eq!(w.current(), w.a);
    // A beats
    w.beats_now("A").await;
    // and the command fails and says why
    assert!(!out.status.success(), "{said}");
    assert!(said.contains("unhealthy: b42 up failed"), "{said}");
    assert_eq!(w.count("select count(*) from deploy_hold").await, 0);
}

#[tokio::test]
async fn going_back_after_a_migration_loses_no_work() {
    // Given build A with a step about to end, and a release B that migrates the database but
    // never beats
    let b = Build {
        migrates: true,
        up_fails: true,
        probes: true,
        ..Build::default()
    };
    let w = World::running(Build::default(), b).await;
    w.sql(WORK).await;
    std::fs::write(w.root().join("step-ends-on-down"), "").unwrap();
    // When the owner runs `b42 install B` and the step ends before A stops
    let out = w.b42(&["install", &w.b]);
    let said = text(&out);
    assert!(!out.status.success(), "{said}");
    let events = w.events();
    let ended = position(&events, 0, "A step-ended live");
    let migrated = position(&events, ended, "B migrated live new-migration=1");
    position(&events, migrated, "A up live new-migration=0");
    // Then A beats again
    assert_eq!(w.current(), w.a);
    w.beats_now("A").await;
    assert!(!w.new_migration_applied().await, "the backup is back");
    // with the step's result still there
    let result: (String, Option<String>) =
        sqlx::query_as("select status, exit_reason from step_runs where input_hash = 'hash-1'")
            .fetch_one(&PgPool::connect_with(w.live.clone()).await.unwrap())
            .await
            .unwrap();
    assert_eq!(
        result,
        (
            "succeeded".to_owned(),
            Some("the result of the step".to_owned())
        )
    );
    // no step or merge started while B ran
    assert_eq!(read(w.root().join("probe.hold")).trim(), "1");
    let step = read(w.root().join("probe.step"));
    assert!(
        step.contains("holds new steps") && step.contains("exit=3"),
        "{step}"
    );
    let merge = read(w.root().join("probe.queue"));
    assert!(merge.contains("exit=0"), "{merge}");
    assert_eq!(
        read(w.root().join("acts.log")),
        "",
        "a merge reached GitHub"
    );
    let pool = PgPool::connect_with(w.live.clone()).await.unwrap();
    let (steps, entry): (i64, String) = sqlx::query_as(
        "select (select count(*) from step_runs), (select state from queue_entries)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((steps, entry.as_str()), (1, "queued"));
    // and no hold is left
    let holds: i64 = sqlx::query_scalar("select count(*) from deploy_hold")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(holds, 0);
}
