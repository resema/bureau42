//! SYS-132, SYS-135 (arc42 05 "A target"): one target carries stop, start, heartbeat, dump
//! and restore. Releases are small shell scripts; `docker` is a fake put first on `PATH` of a
//! child run of this test binary. No herdr, no Docker, no live system.

use b42::target::{Environment, Target};
use sqlx::postgres::PgConnectOptions;
use sqlx::{Connection, Executor, PgConnection};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// Set on the child run that has the fake `docker` or the deploy's variables.
const CHILD: &str = "B42_TARGET_TEST_CHILD";

fn script(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn database_url() -> String {
    std::env::var("B42_TEST_DATABASE_URL").expect("B42_TEST_DATABASE_URL")
}

fn base_options() -> PgConnectOptions {
    database_url().parse().unwrap()
}

/// A target in `root`, with no deadline and nothing in its environment.
fn target(root: &Path, database: PgConnectOptions) -> Target {
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    Target {
        home,
        env: Environment::Only(Vec::new()),
        database,
        container: "the-container".into(),
        dump: root.join("the.dump"),
        log: root.join("the.log"),
        deadline: None,
    }
}

/// A release folder under `root` whose `b42` is `body`.
fn release(root: &Path, body: &str) -> PathBuf {
    let dir = root.join("release");
    script(&dir.join("b42"), &format!("#!/bin/sh\n{body}\n"));
    dir
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// The lines of an `env` output, without the names that the shell sets by itself.
fn seen(path: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|l| {
            !["PWD=", "OLDPWD=", "SHLVL=", "_="]
                .iter()
                .any(|own| l.starts_with(own))
        })
        .map(str::to_owned)
        .collect()
}

/// Run the test `name` again in a process with `env` added; it must pass there.
fn in_child(name: &str, env: &[(&str, String)]) {
    let out = Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD, "1")
        .envs(env.iter().map(|(k, v)| (k, v)))
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn is_child() -> bool {
    std::env::var_os(CHILD).is_some()
}

/// Run the test `name` again with `docker` being `body`; `$FAKE` is a folder for what it notes.
fn with_fake_docker(name: &str, body: &str) {
    let root = tempfile::tempdir().unwrap();
    script(
        &root.path().join("bin/docker"),
        &format!("#!/bin/sh\n{body}\n"),
    );
    let path = format!(
        "{}:{}",
        root.path().join("bin").display(),
        std::env::var("PATH").unwrap()
    );
    in_child(
        name,
        &[
            ("PATH", path),
            ("FAKE", root.path().display().to_string()),
            ("DEPLOYS_OWN", "kept".into()),
        ],
    );
}

/// A script that hangs, with a child of its own, both deaf to SIGTERM. While one lives, its
/// file in `dir` grows. Both end by themselves after 30 s, so a failed test leaves nothing.
fn hang(dir: &str) -> String {
    let beat = |file: &str| {
        format!(
            "i=0; while [ $i -lt 300 ]; do echo . >>\"{dir}/{file}\"; sleep 0.1; i=$((i+1)); done"
        )
    };
    format!("trap '' TERM\n( {} ) &\n{}", beat("child"), beat("parent"))
}

/// Both processes of [`hang`] ran, and neither runs now. Removes their files.
async fn assert_gone(dir: &Path) {
    let size = |file: &str| std::fs::metadata(dir.join(file)).map_or(0, |m| m.len());
    tokio::time::sleep(Duration::from_millis(300)).await;
    let before = (size("parent"), size("child"));
    assert!(before.0 > 0 && before.1 > 0, "both ran: {before:?}");
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!((size("parent"), size("child")), before, "still running");
    std::fs::remove_file(dir.join("parent")).unwrap();
    std::fs::remove_file(dir.join("child")).unwrap();
}

const DEADLINE: Duration = Duration::from_secs(2);

/// It ended at the deadline: not long before it and not long after.
fn assert_at_deadline(started: Instant) {
    let took = started.elapsed();
    assert!(
        took >= DEADLINE - Duration::from_millis(200) && took < DEADLINE + Duration::from_secs(5),
        "took {took:?} with a deadline of {DEADLINE:?}"
    );
}

#[tokio::test]
async fn sys135_b42_with_the_empty_base_sees_only_the_listed_variables() {
    let root = tempfile::tempdir().unwrap();
    let out = root.path().display().to_string();
    let release = release(root.path(), &format!("/usr/bin/env >\"{out}/env-$1\""));
    let mut t = target(root.path(), base_options());
    t.env = Environment::Only(pairs(&[
        ("B42_HOME", "/rehearsal"),
        ("ONE", "1 and = more"),
    ]));

    t.start(&release).await.unwrap();
    t.stop(&release).await.unwrap();

    let want: BTreeSet<String> = ["B42_HOME=/rehearsal", "ONE=1 and = more"]
        .map(String::from)
        .into();
    assert_eq!(seen(&root.path().join("env-up")), want);
    assert_eq!(seen(&root.path().join("env-down")), want);
}

#[tokio::test]
async fn sys135_b42_with_the_deploys_base_sees_the_deploys_environment() {
    const NAME: &str = "sys135_b42_with_the_deploys_base_sees_the_deploys_environment";
    if !is_child() {
        return in_child(
            NAME,
            &[
                ("DEPLOYS_OWN", "kept".into()),
                ("B42_DEPLOY_WORKER", "1".into()),
            ],
        );
    }
    let root = tempfile::tempdir().unwrap();
    let out = root.path().display().to_string();
    let release = release(
        root.path(),
        &format!("/usr/bin/env >\"{out}/env-$1\"\necho \"says $1\"\necho \"warns $1\" >&2"),
    );
    let mut t = target(root.path(), base_options());
    t.env = Environment::Deploy(pairs(&[("ADDED", "yes")]));

    t.start(&release).await.unwrap();

    let env = seen(&root.path().join("env-up"));
    for line in [
        "DEPLOYS_OWN=kept".to_owned(),
        "ADDED=yes".to_owned(),
        format!("B42_HOME={}", t.home.display()),
    ] {
        assert!(env.contains(&line), "{line} is missing: {env:?}");
    }
    assert!(
        !env.iter().any(|l| l.starts_with("B42_DEPLOY_WORKER=")),
        "a daemon's deploys must start afresh"
    );
    let log = std::fs::read_to_string(&t.log).unwrap();
    assert!(log.contains("says up") && log.contains("warns up"), "{log}");
}

#[tokio::test]
async fn sys135_stop_waits_until_the_daemon_is_gone() {
    let root = tempfile::tempdir().unwrap();
    let release = release(root.path(), "exit 0");
    let t = target(root.path(), base_options());
    let lock = std::fs::File::create(t.home.join("daemon.lock")).unwrap();
    lock.try_lock().unwrap();
    let daemon = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(1));
        lock.unlock().unwrap();
    });

    let started = Instant::now();
    t.stop(&release).await.unwrap();

    assert!(started.elapsed() >= Duration::from_millis(900));
    daemon.join().unwrap();
}

#[tokio::test]
async fn sys135_without_a_deadline_a_slow_command_runs_to_its_end() {
    let root = tempfile::tempdir().unwrap();
    let done = root.path().join("done");
    let release = release(
        root.path(),
        &format!("sleep 3; echo ok >\"{}\"", done.display()),
    );
    let t = target(root.path(), base_options());

    t.start(&release).await.unwrap();

    assert!(done.exists());
}

#[tokio::test]
async fn sys132_a_hung_command_and_its_child_are_gone_at_the_deadline() {
    let root = tempfile::tempdir().unwrap();
    let release = release(root.path(), &hang(&root.path().display().to_string()));
    let mut t = target(root.path(), base_options());

    for command in ["up", "down"] {
        let started = Instant::now();
        t.deadline = Some(started + DEADLINE);
        let result = match command {
            "up" => t.start(&release).await,
            _ => t.stop(&release).await,
        };
        assert!(result.is_err(), "`{command}` was killed");
        assert_at_deadline(started);
        assert_gone(root.path()).await;
    }
}

#[tokio::test]
async fn sys132_a_hung_dump_or_restore_is_gone_at_the_deadline() {
    const NAME: &str = "sys132_a_hung_dump_or_restore_is_gone_at_the_deadline";
    if !is_child() {
        return with_fake_docker(NAME, &hang("$FAKE"));
    }
    let fake = PathBuf::from(std::env::var("FAKE").unwrap());
    let root = tempfile::tempdir().unwrap();
    let mut t = target(root.path(), base_options());
    let db = format!("b42_target_hung_{}", std::process::id());

    let started = Instant::now();
    t.deadline = Some(started + DEADLINE);
    assert!(t.dump("some_db").await.is_err(), "pg_dump was killed");
    assert_at_deadline(started);
    assert_gone(&fake).await;

    std::fs::write(&t.dump, "a dump").unwrap();
    let started = Instant::now();
    t.deadline = Some(started + DEADLINE);
    let restored = t.restore(&db).await;
    let mut admin = PgConnection::connect(&database_url()).await.unwrap();
    admin
        .execute(format!("drop database if exists {db} with (force)").as_str())
        .await
        .unwrap();
    assert!(restored.is_err(), "pg_restore was killed");
    assert_at_deadline(started);
    assert_gone(&fake).await;
}

#[tokio::test]
async fn sys135_docker_keeps_the_deploys_environment_for_dump_and_restore() {
    const NAME: &str = "sys135_docker_keeps_the_deploys_environment_for_dump_and_restore";
    // It notes its arguments and environment; `pg_dump` writes a dump, `pg_restore` reads one.
    const DOCKER: &str = r#"case "$4" in
pg_dump) tool=pg_dump ;;
pg_restore) tool=pg_restore ;;
*) exit 9 ;;
esac
echo "$*" >"$FAKE/$tool.args"
/usr/bin/env >"$FAKE/$tool.env"
if [ $tool = pg_dump ]; then printf 'the dump'; else cat >"$FAKE/restored"; fi"#;
    if !is_child() {
        return with_fake_docker(NAME, DOCKER);
    }
    let fake = PathBuf::from(std::env::var("FAKE").unwrap());
    let root = tempfile::tempdir().unwrap();
    let options = base_options();
    let user = options.get_username().to_owned();
    let mut t = target(root.path(), options);
    t.env = Environment::Only(pairs(&[("ONLY_FOR_B42", "1")]));
    let db = format!("b42_target_restore_{}", std::process::id());

    t.dump("some_db").await.unwrap();
    assert_eq!(std::fs::read_to_string(&t.dump).unwrap(), "the dump");
    let restored = t.restore(&db).await;

    let mut admin = PgConnection::connect(&database_url()).await.unwrap();
    let exists: bool =
        sqlx::query_scalar("select exists (select 1 from pg_database where datname = $1)")
            .bind(&db)
            .fetch_one(&mut admin)
            .await
            .unwrap();
    admin
        .execute(format!("drop database if exists {db} with (force)").as_str())
        .await
        .unwrap();
    restored.unwrap();
    assert!(exists, "the database {db} was not created");
    let note = |file: &str| std::fs::read_to_string(fake.join(file)).unwrap();
    assert_eq!(note("restored"), "the dump");
    assert_eq!(
        note("pg_dump.args").trim(),
        format!("exec -i the-container pg_dump -U {user} -Fc some_db")
    );
    assert_eq!(
        note("pg_restore.args").trim(),
        format!("exec -i the-container pg_restore -U {user} --exit-on-error -d {db}")
    );
    for tool in ["pg_dump.env", "pg_restore.env"] {
        let env = seen(&fake.join(tool));
        assert!(env.contains("DEPLOYS_OWN=kept"), "{env:?}");
        assert!(!env.contains("ONLY_FOR_B42=1"), "{env:?}");
    }
}

#[tokio::test]
async fn sys135_a_heartbeat_of_the_commit_after_the_time_given_is_awaited() {
    let schema = b42_testdb::TestSchema::create("target_beat").await;
    let mut c = PgConnection::connect(&schema.url).await.unwrap();
    c.execute("create table daemon_heartbeat (id int primary key, at timestamptz, sha text)")
        .await
        .unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut t = target(root.path(), schema.url.parse().unwrap());
    let poll = Duration::from_millis(100);

    let since = t.now().await.unwrap();
    c.execute("insert into daemon_heartbeat values (1, clock_timestamp(), 'abc')")
        .await
        .unwrap();
    t.await_beat("abc", &since, Duration::from_secs(5), poll)
        .await
        .unwrap();

    // Another commit, and a beat from before the time given, do not count.
    let short = Duration::from_secs(1);
    assert!(t.await_beat("def", &since, short, poll).await.is_err());
    let later = t.now().await.unwrap();
    assert!(t.await_beat("abc", &later, short, poll).await.is_err());

    // The deadline ends the wait before the limit does.
    let started = Instant::now();
    t.deadline = Some(started + DEADLINE);
    let waited = t.await_beat("def", &since, Duration::from_secs(20), poll);
    assert!(waited.await.is_err());
    assert_at_deadline(started);
}

/// A server that takes the connection and never answers.
#[tokio::test]
async fn sys132_a_database_that_does_not_answer_ends_every_call_at_the_deadline() {
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let options = PgConnectOptions::new()
        .host("127.0.0.1")
        .port(silent.local_addr().unwrap().port())
        .username("nobody")
        .database("nothing");
    let root = tempfile::tempdir().unwrap();
    let mut t = target(root.path(), options);
    std::fs::write(&t.dump, "a dump").unwrap();

    for call in ["now", "await_beat", "restore"] {
        let started = Instant::now();
        t.deadline = Some(started + DEADLINE);
        let ended = tokio::time::timeout(Duration::from_secs(15), async {
            match call {
                "now" => t.now().await.map(drop),
                "await_beat" => {
                    let limit = Duration::from_secs(60);
                    let poll = Duration::from_millis(100);
                    t.await_beat("abc", "2000-01-01", limit, poll).await
                }
                _ => t.restore("never").await,
            }
        })
        .await;
        assert!(
            ended
                .unwrap_or_else(|_| panic!("{call} did not end"))
                .is_err(),
            "{call}"
        );
        assert_at_deadline(started);
    }
}

#[tokio::test]
async fn sys132_a_query_that_waits_for_a_lock_ends_at_the_deadline() {
    let schema = b42_testdb::TestSchema::create("target_lock").await;
    let mut holder = PgConnection::connect(&schema.url).await.unwrap();
    holder
        .execute("create table daemon_heartbeat (id int primary key, at timestamptz, sha text)")
        .await
        .unwrap();
    holder
        .execute("begin; lock table daemon_heartbeat in access exclusive mode")
        .await
        .unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut t = target(root.path(), schema.url.parse().unwrap());

    let started = Instant::now();
    t.deadline = Some(started + DEADLINE);
    let limit = Duration::from_secs(60);
    let poll = Duration::from_millis(100);
    let ended = tokio::time::timeout(
        Duration::from_secs(15),
        t.await_beat("abc", "2000-01-01", limit, poll),
    )
    .await;

    assert!(ended.expect("the query did not end").is_err());
    assert_at_deadline(started);
    holder.execute("rollback").await.unwrap();
}
