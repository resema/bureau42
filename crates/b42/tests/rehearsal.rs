//! SYS-131, SYS-133, SYS-136 (ADR-0058): the second instance of a rehearsal cannot act and
//! nothing of it is left. Releases and `herdr` are small shell scripts. No live system.
//!
//! The tests of the container need Docker: the "live" database is one of its own in the
//! container of the test database, `$B42_TEST_DB_CONTAINER`, else compose's `test-db`.
//! Without it they say so and pass.

use b42::rehearsal::{Rehearsal, check_apart, remove};
use b42::release;
use b42::target::{Environment, Target};
use sqlx::postgres::PgConnectOptions;
use sqlx::{Connection, Executor, PgConnection};
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Set on the child run that has a `docker` of its own or the variables of a deploy.
const CHILD: &str = "B42_REHEARSAL_TEST_CHILD";

const OLD: &str = "1111111111111111111111111111111111111111";
const NEW: &str = "2222222222222222222222222222222222222222";
const HERDR_CONFIG: &str = "# the live herdr config\nprefix = \"ctrl+a\"\n";
const PGDATA: &str = "/var/lib/postgresql/data";
const STAND_INS: [&str; 6] = ["gh", "git", "docker", "claude", "codex", "security"];

fn script(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// An instance in `root/home` as a deploy finds it: both releases built, a herdr config with a
/// session and a socket beside it, and a folder for the deploy log. Returns its target.
fn instance(root: &Path, database: PgConnectOptions, container: &str) -> Target {
    let home = root.join("home");
    for sha in [OLD, NEW] {
        let built = root.join("built").join(sha);
        script(&built.join("b42"), &format!("#!/bin/sh\n# b42 {sha}\n"));
        script(&built.join("b42d"), &format!("#!/bin/sh\n# b42d {sha}\n"));
        release::install(&home, sha, &built).unwrap();
    }
    release::switch(&home, OLD).unwrap();
    let herdr = home.join("herdr/herdr");
    std::fs::create_dir_all(herdr.join("sessions")).unwrap();
    std::fs::write(herdr.join("config.toml"), HERDR_CONFIG).unwrap();
    std::fs::write(herdr.join("session.json"), "{}").unwrap();
    std::fs::write(herdr.join("sessions/one.json"), "{}").unwrap();
    std::fs::write(herdr.join("herdr.sock"), "").unwrap();
    std::fs::create_dir_all(home.join("deploys")).unwrap();
    Target {
        log: home.join("deploys/1.log"),
        dump: home.join("backups/none.dump"),
        home,
        env: Environment::Deploy(Vec::new()),
        database,
        container: container.into(),
        deadline: None,
    }
}

/// Options of a database that no test here connects to.
fn unreached() -> PgConnectOptions {
    "postgres://postgres:unused@127.0.0.1:5432/bureau42"
        .parse()
        .unwrap()
}

/// The `herdr` to link: a script in `root`.
fn herdr(root: &Path) -> PathBuf {
    let path = root.join("the-herdr");
    script(&path, "#!/bin/sh\nexit 0\n");
    path
}

fn rehearsal(root: &Path, live: Target, id: i64, added: &[(&str, &str)]) -> Rehearsal {
    Rehearsal::new(live, id, OLD, NEW, herdr(root), pairs(added))
}

/// Every file under `dir`, links not followed.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            found.extend(files(&entry.path()));
        } else if kind.is_file() {
            found.push(entry.path());
        }
    }
    found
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
fn with_docker(name: &str, body: &str, more: &[(&str, String)]) {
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
    let mut env = vec![("PATH", path), ("FAKE", root.path().display().to_string())];
    env.extend(more.iter().cloned());
    in_child(name, &env);
}

#[test]
fn the_folder_is_private_and_holds_releases_herdr_config_home_bin_and_runs() {
    let root = tempfile::tempdir().unwrap();
    let live = instance(root.path(), unreached(), "none");
    let home = live.home.clone();

    let folder = rehearsal(root.path(), live, 1, &[]).folder().unwrap();

    assert_eq!(folder, home.join("rehearsal"));
    assert_eq!(mode(&folder), 0o700);
    for sha in [OLD, NEW] {
        for program in ["b42", "b42d"] {
            let copy = folder.join("releases").join(sha).join(program);
            assert!(
                std::fs::symlink_metadata(&copy).unwrap().is_file(),
                "{} is a copy",
                copy.display()
            );
            assert_eq!(
                std::fs::read_to_string(&copy).unwrap(),
                format!("#!/bin/sh\n# {program} {sha}\n")
            );
            assert_ne!(mode(&copy) & 0o100, 0, "{} runs", copy.display());
        }
    }
    let config = folder.join("herdr/herdr/config.toml");
    assert!(std::fs::symlink_metadata(&config).unwrap().is_file());
    assert_eq!(std::fs::read_to_string(&config).unwrap(), HERDR_CONFIG);
    for not_copied in ["session.json", "sessions/one.json", "herdr.sock"] {
        let path = folder.join("herdr/herdr").join(not_copied);
        assert!(!path.exists(), "{not_copied} was copied");
    }
    for dir in ["user", "bin", "runs"] {
        assert!(folder.join(dir).is_dir(), "{dir} is missing");
    }
}

#[test]
fn bin_holds_refusing_stand_ins_and_a_link_to_the_given_herdr() {
    let root = tempfile::tempdir().unwrap();
    let live = instance(root.path(), unreached(), "none");

    let folder = rehearsal(root.path(), live, 1, &[]).folder().unwrap();

    for name in STAND_INS {
        let out = Command::new(folder.join("bin").join(name))
            .arg("--version")
            .env_clear()
            .output()
            .unwrap();
        assert!(!out.status.success(), "{name} must fail");
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
        .to_lowercase();
        assert!(
            said.contains("rehears") && said.contains("refus"),
            "{name} says: {said}"
        );
    }
    assert_eq!(
        std::fs::read_link(folder.join("bin/herdr")).unwrap(),
        root.path().join("the-herdr")
    );
    let names: BTreeSet<String> = std::fs::read_dir(folder.join("bin"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    let mut want: BTreeSet<String> = STAND_INS.map(String::from).into();
    want.insert("herdr".into());
    assert_eq!(names, want);
}

#[test]
fn processes_get_the_fixed_environment_list_with_added_variables_after_it() {
    const NAME: &str = "processes_get_the_fixed_environment_list_with_added_variables_after_it";
    // What the deploy has and the rehearsal must not get, or must set for itself.
    const DEPLOYS: [&str; 14] = [
        "B42_HOME",
        "B42_RUNS_DIR",
        "B42_CONFIG",
        "B42_REPO_DIR",
        "B42_DATABASE_URL",
        "B42_SELF_REPO",
        "GH_CONFIG_DIR",
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "ANTHROPIC_API_KEY",
        "DOCKER_HOST",
        "HERDR_SOCKET_PATH",
        "XDG_CONFIG_HOME",
        "A_SECRET",
    ];
    // Of the fixed list, what a process has from the host.
    const HOSTS: [&str; 6] = ["USER", "LOGNAME", "TERM", "LANG", "TZ", "TMPDIR"];
    if !is_child() {
        let host = tempfile::tempdir().unwrap();
        let mut env: Vec<(&str, String)> = DEPLOYS
            .iter()
            .map(|name| (*name, format!("/live/{name}")))
            .collect();
        env.extend([
            ("HOME", host.path().display().to_string()),
            ("TMPDIR", host.path().display().to_string()),
            ("USER", "someone".into()),
            ("LOGNAME", "someone".into()),
            ("TERM", "xterm".into()),
            ("LANG", "C.UTF-8".into()),
            ("TZ", "UTC".into()),
        ]);
        return in_child(NAME, &env);
    }
    let root = tempfile::tempdir().unwrap();
    let live = instance(root.path(), unreached(), "none");
    let folder = live.home.join("rehearsal");
    let added = [("ADDED", "1 and = more"), ("SHELL", "/added/last")];
    let url = "postgres://postgres:pw@127.0.0.1:1/bureau42";

    let list = rehearsal(root.path(), live, 1, &added).environment(url);

    assert!(list.len() > added.len(), "{list:?}");
    let (fixed, after) = list.split_at(list.len() - added.len());
    assert_eq!(after, pairs(&added), "added variables come after the list");
    let env: BTreeMap<&str, &str> = fixed
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    assert_eq!(env.len(), fixed.len(), "a name twice: {fixed:?}");

    let mut names: BTreeSet<&str> = [
        "HOME",
        "PATH",
        "SHELL",
        "B42_HOME",
        "B42_RUNS_DIR",
        "B42_CONFIG",
        "B42_REPO_DIR",
        "B42_DATABASE_URL",
        "GH_CONFIG_DIR",
        "DOCKER_HOST",
        "B42_USAGE_CLAUDE",
    ]
    .into();
    names.extend(HOSTS);
    assert_eq!(env.keys().copied().collect::<BTreeSet<_>>(), names);

    let at = |path: &str| folder.join(path).display().to_string();
    assert_eq!(env["HOME"], at("user"));
    assert_eq!(env["PATH"], format!("{}:/usr/bin:/bin", at("bin")));
    assert_eq!(env["SHELL"], "/bin/sh");
    assert_eq!(env["B42_HOME"], folder.display().to_string());
    assert_eq!(env["B42_RUNS_DIR"], at("runs"));
    assert_eq!(env["B42_REPO_DIR"], folder.display().to_string());
    assert_eq!(env["B42_DATABASE_URL"], url);
    assert_eq!(env["B42_USAGE_CLAUDE"], at("bin/claude"));
    assert_ne!(env["B42_CONFIG"], "/live/B42_CONFIG");
    assert!(!env["B42_CONFIG"].is_empty());
    assert!(!Path::new(env["B42_CONFIG"]).exists());
    let gh = env["GH_CONFIG_DIR"];
    assert_ne!(gh, "/live/GH_CONFIG_DIR");
    assert!(
        std::fs::read_dir(gh).map_or(true, |mut entries| entries.next().is_none()),
        "GH_CONFIG_DIR {gh} holds something"
    );
    let docker = env["DOCKER_HOST"];
    assert_ne!(docker, "/live/DOCKER_HOST");
    assert!(!docker.is_empty());
    if let Some(socket) = docker.strip_prefix("unix://") {
        assert!(!Path::new(socket).exists(), "DOCKER_HOST {docker}");
    }
}

#[test]
fn a_rehearsal_fails_when_home_herdr_directory_or_database_are_the_live_ones() {
    let root = tempfile::tempdir().unwrap();
    let live = instance(root.path(), unreached(), "none");
    let mut second = live.clone();
    second.home = live.home.join("rehearsal");
    std::fs::create_dir_all(second.home.join("herdr")).unwrap();
    second.database = unreached().port(5999);
    check_apart(&live, &second).expect("another home, herdr directory and database");

    let mut same_home = second.clone();
    same_home.home = live.home.clone();
    assert!(check_apart(&live, &same_home).is_err(), "the live home");

    let mut linked_home = second.clone();
    linked_home.home = root.path().join("linked-home");
    std::os::unix::fs::symlink(&live.home, &linked_home.home).unwrap();
    assert!(
        check_apart(&live, &linked_home).is_err(),
        "a link to the live home"
    );

    let mut linked_herdr = second.clone();
    linked_herdr.home = root.path().join("linked-herdr");
    std::fs::create_dir_all(&linked_herdr.home).unwrap();
    std::os::unix::fs::symlink(live.home.join("herdr"), linked_herdr.home.join("herdr")).unwrap();
    assert!(
        check_apart(&live, &linked_herdr).is_err(),
        "the live herdr directory"
    );

    let mut same_database = second.clone();
    same_database.database = live.database.clone();
    assert!(
        check_apart(&live, &same_database).is_err(),
        "the live database"
    );
}

/// A rehearsal folder holding the parts given, with a `herdr` and releases that note their
/// calls in `out`.
fn leftover(home: &Path, out: &Path, parts: &[&str]) {
    let folder = home.join("rehearsal");
    std::fs::create_dir_all(&folder).unwrap();
    let out = out.display();
    for part in parts {
        match *part {
            "dump" => std::fs::write(folder.join("live.dump"), "rows").unwrap(),
            "releases" | "current" => {
                for sha in [OLD, NEW] {
                    script(
                        &folder.join("releases").join(sha).join("b42"),
                        &format!(
                            "#!/bin/sh\necho \"$1 $B42_HOME\" >>\"{out}/b42.calls\"\n\
                             /usr/bin/env >\"{out}/env-$1\"\n"
                        ),
                    );
                    script(
                        &folder.join("releases").join(sha).join("b42d"),
                        "#!/bin/sh\n",
                    );
                }
                if *part == "current" {
                    release::switch(&folder, OLD).unwrap();
                }
            }
            "herdr" => {
                let real = home.parent().unwrap().join("the-herdr");
                script(
                    &real,
                    &format!(
                        "#!/bin/sh\necho \"XDG=$XDG_CONFIG_HOME SOCK=${{HERDR_SOCKET_PATH-unset}} \
                         TOKEN=${{GH_TOKEN-unset}} :: $*\" >>\"{out}/herdr.calls\"\n\
                         [ \"$1 $2\" != \"server stop\" ] || \
                         /bin/rm -f \"$XDG_CONFIG_HOME/herdr/herdr.sock\"\n"
                    ),
                );
                std::fs::create_dir_all(folder.join("bin")).unwrap();
                std::os::unix::fs::symlink(&real, folder.join("bin/herdr")).unwrap();
                std::fs::create_dir_all(folder.join("herdr/herdr")).unwrap();
                std::fs::write(folder.join("herdr/herdr/herdr.sock"), "").unwrap();
            }
            other => panic!("unknown part {other}"),
        }
    }
}

/// The instance beside its leftovers is as [`instance`] made it.
fn assert_untouched(home: &Path) {
    for sha in [OLD, NEW] {
        assert!(release::installed(home, sha), "the live release {sha}");
    }
    assert_eq!(release::current_sha(home).as_deref(), Some(OLD));
    for file in ["config.toml", "session.json", "herdr.sock"] {
        assert!(home.join("herdr/herdr").join(file).exists(), "live {file}");
    }
}

#[tokio::test]
async fn remove_works_on_any_part_of_a_leftover() {
    const NAME: &str = "remove_works_on_any_part_of_a_leftover";
    if !is_child() {
        // A Docker with no container of any label.
        return with_docker(NAME, "exit 0", &[]);
    }
    let root = tempfile::tempdir().unwrap();
    let live = instance(root.path(), unreached(), "none");
    let folder = live.home.join("rehearsal");

    remove(&live).await.expect("nothing is left");
    for parts in [
        &[][..],
        &["dump"],
        &["releases"],
        &["herdr"],
        &["releases", "current", "dump"],
    ] {
        leftover(&live.home, root.path(), parts);
        remove(&live)
            .await
            .unwrap_or_else(|e| panic!("{parts:?}: {e:#}"));
        assert!(!folder.exists(), "{parts:?}: the folder is left");
        assert_untouched(&live.home);
    }
    assert!(
        root.path().join("the-herdr").exists(),
        "the linked herdr is not removed"
    );
    remove(&live).await.expect("a second remove");
}

#[tokio::test]
async fn remove_stops_the_daemon_and_herdr_of_a_leftover() {
    const NAME: &str = "remove_stops_the_daemon_and_herdr_of_a_leftover";
    if !is_child() {
        return with_docker(
            NAME,
            "exit 0",
            &[
                ("GH_TOKEN", "the-token".into()),
                ("HERDR_SOCKET_PATH", "/the/owners.sock".into()),
            ],
        );
    }
    let root = tempfile::tempdir().unwrap();
    let live = instance(root.path(), unreached(), "none");
    let folder = live.home.join("rehearsal");
    leftover(&live.home, root.path(), &["releases", "current", "herdr"]);

    remove(&live).await.unwrap();

    let note = |file: &str| std::fs::read_to_string(root.path().join(file)).unwrap_or_default();
    let b42 = note("b42.calls");
    let down = format!("down {}", folder.display());
    assert!(b42.lines().any(|l| l == down), "no `{down}` in: {b42}");
    assert!(
        b42.lines().all(|l| l == down),
        "only the rehearsal is stopped: {b42}"
    );
    let env = note("env-down");
    assert!(!env.contains("the-token"), "{env}");
    assert!(!env.contains("/the/owners.sock"), "{env}");

    let herdr = note("herdr.calls");
    let own = format!(
        "XDG={} SOCK=unset TOKEN=unset :: ",
        folder.join("herdr").display()
    );
    assert!(
        herdr.lines().any(|l| l == format!("{own}server stop")),
        "herdr was not stopped: {herdr}"
    );
    assert!(
        herdr.lines().all(|l| l.starts_with(&own)),
        "another herdr was called: {herdr}"
    );
    assert!(!folder.exists());
    assert_untouched(&live.home);
}

// From here on: with Docker.

/// The container of the test database, if Docker has it.
fn test_container() -> Option<String> {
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

fn docker(args: &[&str]) -> Output {
    Command::new("docker").args(args).output().unwrap()
}

/// The output of a `docker` command that must succeed.
fn docker_says(args: &[&str]) -> String {
    let out = docker(args);
    assert!(
        out.status.success(),
        "docker {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn inspect(container: &str, format: &str) -> String {
    docker_says(&["inspect", "-f", format, container])
}

/// The containers, running or not, with the label of `home`.
fn labelled(home: &Path) -> Vec<String> {
    let filter = format!("label=b42.rehearsal={}", home.display());
    docker_says(&["ps", "-a", "--filter", &filter, "--format", "{{.Names}}"])
        .lines()
        .map(str::to_owned)
        .collect()
}

/// An id that no other test run uses, as the container is named after it.
fn deploy_id(n: i64) -> i64 {
    i64::from(std::process::id()) * 100 + n
}

/// The "live" instance with a database of its own. Dropping it removes the database and every
/// container with the label of its home, also when a test fails.
struct Live {
    target: Target,
    db: String,
    user: String,
    dir: tempfile::TempDir,
}

impl Drop for Live {
    fn drop(&mut self) {
        let filter = format!("label=b42.rehearsal={}", self.target.home.display());
        if let Ok(out) = Command::new("docker")
            .args(["ps", "-aq", "--filter", &filter])
            .output()
        {
            for id in String::from_utf8_lossy(&out.stdout).split_whitespace() {
                let _ = Command::new("docker").args(["rm", "-f", "-v", id]).output();
            }
        }
        let drop = format!("drop database if exists {} with (force)", self.db);
        let _ = Command::new("docker")
            .args(["exec", &self.target.container, "psql", "-U", &self.user])
            .args(["-d", "template1", "-c", &drop])
            .output();
    }
}

impl Live {
    async fn new(tag: &str, container: &str) -> Live {
        let base = std::env::var("B42_TEST_DATABASE_URL").expect("B42_TEST_DATABASE_URL");
        let admin: PgConnectOptions = base.parse().unwrap();
        let db = format!("b42_rehearsal_{tag}_{}", std::process::id());
        let mut c = PgConnection::connect_with(&admin).await.unwrap();
        c.execute(format!("create database {db}").as_str())
            .await
            .unwrap();
        let root = tempfile::tempdir().unwrap();
        let target = instance(root.path(), admin.clone().database(&db), container);
        let live = Live {
            target,
            db,
            user: admin.get_username().to_owned(),
            dir: root,
        };
        live.seed().await;
        live
    }

    /// A registered repository, a queued pull request, a `running` step run, and rows that
    /// refer to each other in a schema of another name.
    async fn seed(&self) {
        let pool = b42_store::connect_with(self.target.database.clone())
            .await
            .unwrap();
        b42_store::migrate(&pool).await.unwrap();
        for sql in [
            "insert into repos (name, github) values ('one', 'someone/one')",
            "insert into bugs (repo_id, issue_number, title, state) \
             select id, 7, 'a bug', 'recorded' from repos",
            "insert into step_runs (bug_id, step, input_hash, status) \
             select id, 'reproduce', 'h', 'running' from bugs",
            "insert into queue_entries (repo_id, pr_number, branch, state) \
             select id, 3, 'b', 'queued' from repos",
            "create schema other",
            "create table other.parent (id int generated always as identity primary key)",
            "create table other.child (parent int not null references other.parent)",
            "insert into other.parent default values",
            "insert into other.child select id from other.parent",
        ] {
            pool.execute(sql).await.unwrap();
        }
        pool.close().await;
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn rehearsal(&self, id: i64) -> Rehearsal {
        rehearsal(self.root(), self.target.clone(), id, &[("ADDED", "yes")])
    }
}

/// Every table that is not the server's own, with its rows.
async fn rows(database: &PgConnectOptions) -> BTreeMap<String, Vec<String>> {
    let mut c = PgConnection::connect_with(database).await.unwrap();
    let tables: Vec<(String, String)> = sqlx::query_as(
        "select schemaname::text, tablename::text from pg_tables \
         where schemaname not in ('pg_catalog', 'information_schema')",
    )
    .fetch_all(&mut c)
    .await
    .unwrap();
    let mut all = BTreeMap::new();
    for (schema, table) in tables {
        let sql = format!("select t::text from \"{schema}\".\"{table}\" t order by 1");
        let found: Vec<String> = sqlx::query_scalar(&sql).fetch_all(&mut c).await.unwrap();
        all.insert(format!("{schema}.{table}"), found);
    }
    all
}

/// The password that the container of the rehearsal was made with.
fn password(container: &str) -> String {
    inspect(container, "{{range .Config.Env}}{{println .}}{{end}}")
        .lines()
        .find_map(|l| l.strip_prefix("POSTGRES_PASSWORD="))
        .expect("POSTGRES_PASSWORD in the environment of the container")
        .to_owned()
}

fn url_of(second: &Target) -> String {
    let Environment::Only(list) = &second.env else {
        panic!("the rehearsal starts from an empty environment");
    };
    list.iter()
        .find(|(k, _)| k == "B42_DATABASE_URL")
        .expect("B42_DATABASE_URL")
        .1
        .clone()
}

#[tokio::test]
async fn database_makes_the_folder_and_a_container_of_its_own() {
    let root = tempfile::tempdir().unwrap();
    // Without Docker this is as far as the test goes.
    let probe = instance(root.path(), unreached(), "none");
    rehearsal(root.path(), probe, 0, &[]).folder().unwrap();
    let Some(container) = test_container() else {
        return;
    };
    let live = Live::new("database", &container).await;
    let home = live.target.home.clone();
    let id = deploy_id(1);
    let r = live.rehearsal(id);

    let second = r.database().await.unwrap();

    let name = format!("b42-rehearsal-{id}");
    let folder = home.join("rehearsal");
    assert_eq!(second.container, name);
    assert_eq!(second.home, folder);
    assert_eq!(second.dump, folder.join("live.dump"));
    assert_eq!(second.log, live.target.log);
    assert_eq!(mode(&folder), 0o700);
    assert!(folder.join("releases").join(NEW).join("b42").is_file());
    let url = url_of(&second);
    let Environment::Only(list) = &second.env else {
        unreachable!();
    };
    assert_eq!(list, &r.environment(&url));

    assert_eq!(labelled(&home), std::slice::from_ref(&name));
    assert_eq!(
        inspect(&name, "{{.Image}}"),
        inspect(&container, "{{.Image}}"),
        "the image of the live database's container"
    );
    let memory = inspect(
        &name,
        "{{json .HostConfig.Tmpfs}}{{json .HostConfig.Mounts}}",
    );
    assert!(
        memory.contains(PGDATA) || memory.contains("tmpfs"),
        "the data is not in memory: {memory}"
    );
    let mounts = inspect(
        &name,
        "{{range .Mounts}}{{.Type}} {{println .Destination}}{{end}}",
    );
    assert!(!mounts.contains("volume "), "{mounts}");
    let ports: serde_json::Value =
        serde_json::from_str(&inspect(&name, "{{json .NetworkSettings.Ports}}")).unwrap();
    let published: Vec<(&str, &str)> = ports
        .as_object()
        .unwrap()
        .values()
        .filter_map(|v| v.as_array())
        .flatten()
        .map(|b| {
            (
                b["HostIp"].as_str().unwrap(),
                b["HostPort"].as_str().unwrap(),
            )
        })
        .collect();
    let port = second.database.get_port().to_string();
    assert_eq!(published, [("127.0.0.1", port.as_str())]);
    assert_eq!(second.database.get_host(), "127.0.0.1");
    assert_eq!(second.database.get_database(), Some(live.db.as_str()));

    // It takes logins over TCP when the step is done.
    let admin = second.database.clone().database("template1");
    PgConnection::connect_with(&admin).await.unwrap();
}

#[tokio::test]
async fn the_password_is_random_passed_by_name_only_and_in_no_file_or_log() {
    const NAME: &str = "the_password_is_random_passed_by_name_only_and_in_no_file_or_log";
    let root = tempfile::tempdir().unwrap();
    if !is_child() {
        let probe = instance(root.path(), unreached(), "none");
        rehearsal(root.path(), probe, 0, &[]).folder().unwrap();
        if test_container().is_none() {
            return;
        }
        // The real Docker, with every command line noted.
        let real = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|dir| dir.join("docker"))
            .find(|p| p.is_file())
            .expect("docker on PATH");
        let body = format!(
            "printf '%s\\n' \"$*\" >>\"$FAKE/docker.args\"\nexec \"{}\" \"$@\"",
            real.display()
        );
        return with_docker(NAME, &body, &[]);
    }
    let container = test_container().unwrap();
    let mut passwords = Vec::new();
    for n in [2, 3] {
        let live = Live::new(&format!("password{n}"), &container).await;
        let r = live.rehearsal(deploy_id(n));
        let second = r.database().await.unwrap();
        r.dump(&second).await.unwrap();
        r.restore(&second).await.unwrap();
        r.empty(&second).await.unwrap();

        let password = password(&second.container);
        assert!(password.len() >= 16, "a short password");
        assert_ne!(password, "b42test");
        assert!(url_of(&second).contains(&password));
        for file in files(&live.target.home) {
            let text = String::from_utf8_lossy(&std::fs::read(&file).unwrap()).into_owned();
            assert!(!text.contains(&password), "in {}", file.display());
        }
        assert!(live.target.home.join("rehearsal/live.dump").is_file());
        let noted = Path::new(&std::env::var("FAKE").unwrap()).join("docker.args");
        let commands = std::fs::read_to_string(noted).unwrap();
        assert!(commands.contains("run "), "{commands}");
        assert!(
            !commands.contains(&password),
            "the password is on a command line"
        );
        passwords.push(password);
    }
    assert_ne!(passwords[0], passwords[1], "a new password each time");
}

#[tokio::test]
async fn no_known_password_opens_the_copy_from_another_container() {
    let root = tempfile::tempdir().unwrap();
    let probe = instance(root.path(), unreached(), "none");
    rehearsal(root.path(), probe, 0, &[]).folder().unwrap();
    let Some(container) = test_container() else {
        return;
    };
    let live = Live::new("known", &container).await;
    let r = live.rehearsal(deploy_id(4));
    let second = r.database().await.unwrap();
    r.dump(&second).await.unwrap();
    r.restore(&second).await.unwrap();

    let name = second.container.as_str();
    let image = inspect(name, "{{.Image}}");
    let network = inspect(
        name,
        "{{range $k, $v := .NetworkSettings.Networks}}{{println $k}}{{end}}",
    );
    let network = network.lines().next().unwrap();
    let address = inspect(
        name,
        "{{range .NetworkSettings.Networks}}{{println .IPAddress}}{{end}}",
    );
    let address = address.lines().next().unwrap();
    let user = second.database.get_username();
    let db = second.database.get_database().unwrap_or(user);
    let login = |password: Option<&str>| {
        let mut c = Command::new("docker");
        c.args(["run", "--rm", "--network", network]);
        if let Some(password) = password {
            c.args(["-e", "PGPASSWORD"]).env("PGPASSWORD", password);
        }
        c.args([&image, "psql", "-w", "-h", address, "-U", user, "-d", db])
            .args(["-c", "select 1"])
            .output()
            .unwrap()
    };

    let right = login(Some(&password(name)));
    assert!(right.status.success(), "the control login: {right:?}");
    for (password, why) in [
        (Some("b42test"), "password authentication failed"),
        (None, "no password supplied"),
    ] {
        let out = login(password);
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{password:?} opened the copy");
        assert!(said.contains(why), "{password:?}: {said}");
    }
}

#[tokio::test]
async fn dump_restore_and_empty_leave_an_empty_copy_and_the_live_rows_as_before() {
    let root = tempfile::tempdir().unwrap();
    let probe = instance(root.path(), unreached(), "none");
    rehearsal(root.path(), probe, 0, &[]).folder().unwrap();
    let Some(container) = test_container() else {
        return;
    };
    let live = Live::new("steps", &container).await;
    let before = rows(&live.target.database).await;
    for table in ["public.repos", "public.step_runs", "other.child"] {
        assert!(!before[table].is_empty(), "{table} was not seeded");
    }
    let r = live.rehearsal(deploy_id(5));
    let second = r.database().await.unwrap();

    r.dump(&second).await.unwrap();
    assert_eq!(mode(&second.dump), 0o600);
    assert!(std::fs::metadata(&second.dump).unwrap().len() > 0);

    r.restore(&second).await.unwrap();
    let options = second.database.clone().database(&live.db);
    assert_eq!(rows(&options).await, before, "restored under the live name");

    r.empty(&second).await.unwrap();
    let after = rows(&options).await;
    assert_eq!(
        after.keys().collect::<Vec<_>>(),
        before.keys().collect::<Vec<_>>()
    );
    for (table, found) in &after {
        if table.ends_with("._sqlx_migrations") {
            assert_eq!(found, &before[table]);
            assert!(!found.is_empty());
        } else {
            assert!(found.is_empty(), "{table} holds {found:?}");
        }
    }
    let url: PgConnectOptions = url_of(&second).parse().unwrap();
    assert_eq!(url.get_database(), Some(live.db.as_str()));
    assert_eq!(url.get_port(), second.database.get_port());

    assert_eq!(rows(&live.target.database).await, before, "live rows");
    let mut c = PgConnection::connect_with(&live.target.database)
        .await
        .unwrap();
    let copies: i64 = sqlx::query_scalar("select count(*) from pg_database where datname like $1")
        .bind(format!("{}\\_%", live.db))
        .fetch_one(&mut c)
        .await
        .unwrap();
    assert_eq!(copies, 0, "test-db holds a copy of live");
}

#[tokio::test]
async fn remove_leaves_no_container_and_no_folder_and_leaves_another_homes_alone() {
    let root = tempfile::tempdir().unwrap();
    let probe = instance(root.path(), unreached(), "none");
    rehearsal(root.path(), probe, 0, &[]).folder().unwrap();
    let Some(container) = test_container() else {
        return;
    };
    let one = Live::new("remove_one", &container).await;
    let other = Live::new("remove_other", &container).await;
    let mine = one.rehearsal(deploy_id(6));
    let second = mine.database().await.unwrap();
    mine.dump(&second).await.unwrap();
    let theirs = other.rehearsal(deploy_id(7)).database().await.unwrap();

    remove(&one.target).await.unwrap();

    assert_eq!(labelled(&one.target.home), Vec::<String>::new());
    assert!(!one.target.home.join("rehearsal").exists());
    assert!(!second.dump.exists());
    assert_untouched(&one.target.home);
    assert_eq!(
        labelled(&other.target.home),
        std::slice::from_ref(&theirs.container)
    );
    assert_eq!(inspect(&theirs.container, "{{.State.Running}}"), "true");
    assert!(theirs.home.join("releases").is_dir());
    assert_eq!(inspect(&container, "{{.State.Running}}"), "true");

    // A leftover of a container alone.
    std::fs::remove_dir_all(&theirs.home).unwrap();
    remove(&other.target).await.unwrap();
    assert_eq!(labelled(&other.target.home), Vec::<String>::new());
}
