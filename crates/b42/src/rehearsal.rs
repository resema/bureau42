//! The second instance a deploy is rehearsed on (arc42 05, 07, 08, ADR-0058): it cannot act,
//! and nothing of it is left when it is removed.

use crate::release;
use crate::target::{self, Environment, Target};
use anyhow::{Context, Result};
use sqlx::Connection;
use sqlx::postgres::PgConnectOptions;
use std::fs::Permissions;
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// The rehearsal folder in the live home.
const FOLDER: &str = "rehearsal";
/// The settings file in the rehearsal folder.
const SETTINGS: &str = "config.toml";
/// The label of the rehearsal's container; its value is the live home.
const LABEL: &str = "b42.rehearsal";
/// The programs a rehearsal refuses.
const STAND_INS: [&str; 6] = ["gh", "git", "docker", "claude", "codex", "security"];
/// What of the fixed environment list comes from the host.
const FROM_HOST: [&str; 6] = ["USER", "LOGNAME", "TERM", "LANG", "TZ", "TMPDIR"];
const PGDATA: &str = "/var/lib/postgresql/data";
/// How long a new container has until it takes logins.
const LOGIN_LIMIT: Duration = Duration::from_secs(60);
/// `remove` has a time of its own.
const REMOVE_LIMIT: Duration = Duration::from_secs(120);
/// How long the look for what a failed `remove` left may take.
const LIST_LIMIT: Duration = Duration::from_secs(10);
/// How often a heartbeat is looked for.
const POLL: Duration = Duration::from_millis(500);
/// How many lines of each log a failure keeps.
const LAST_LINES: usize = 20;

/// One rehearsal of the deploy `id`, of the builds `old` and `new`.
pub struct Rehearsal {
    live: Target,
    id: i64,
    old: String,
    new: String,
    herdr: PathBuf,
    added: Vec<(String, String)>,
}

impl Rehearsal {
    /// `live` is the live instance; `herdr` the program to link; `added` the variables that
    /// follow the fixed environment list.
    pub fn new(
        live: Target,
        id: i64,
        old: &str,
        new: &str,
        herdr: PathBuf,
        added: Vec<(String, String)>,
    ) -> Rehearsal {
        Rehearsal {
            live,
            id,
            old: old.to_owned(),
            new: new.to_owned(),
            herdr,
            added,
        }
    }

    /// Make `<home>/rehearsal` and what it holds; returns its path.
    pub fn folder(&self) -> Result<PathBuf> {
        let folder = self.live.home.join(FOLDER);
        anyhow::ensure!(
            !folder.is_symlink(),
            "{} is a link, not the rehearsal folder",
            folder.display()
        );
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&folder)?;
        std::fs::set_permissions(&folder, Permissions::from_mode(0o700))?;
        for dir in ["releases", "herdr/herdr", "user", "bin", "runs"] {
            std::fs::create_dir_all(folder.join(dir))?;
        }
        for sha in [&self.old, &self.new] {
            release::install(&folder, sha, &release::dir(&self.live.home, sha))?;
        }
        copy_herdr_config(&self.live.home, &folder)?;
        // Empty: no settings. It has to be there, as the agent table fails on a named file
        // that is missing.
        let settings = folder.join(SETTINGS);
        remove_if_there(&settings)?;
        std::fs::write(settings, "")?;

        let bin = folder.join("bin");
        for name in STAND_INS {
            let path = bin.join(name);
            remove_if_there(&path)?;
            std::fs::write(
                &path,
                format!("#!/bin/sh\necho 'a rehearsal refuses {name}' >&2\nexit 1\n"),
            )?;
            std::fs::set_permissions(&path, Permissions::from_mode(0o755))?;
        }
        anyhow::ensure!(
            self.herdr.is_absolute(),
            "not a full path to herdr: {}",
            self.herdr.display()
        );
        let link = bin.join("herdr");
        remove_if_there(&link)?;
        std::os::unix::fs::symlink(&self.herdr, link)?;
        Ok(folder)
    }

    /// The environment of every process of the rehearsal.
    pub fn environment(&self, database_url: &str) -> Vec<(String, String)> {
        let mut list = fixed_environment(&self.live.home.join(FOLDER), database_url);
        list.extend(self.added.iter().cloned());
        list
    }

    /// Step `database`: the folder and the container; returns the rehearsal's target.
    pub async fn database(&self) -> Result<Target> {
        let folder = self.folder()?;
        let deadline = self.live.deadline;
        let log = || self.live.log_file();

        let mut inspect = Command::new("docker");
        inspect.args(["inspect", "-f", "{{.Image}}", &self.live.container]);
        let image = target::output(&mut inspect, log()?, deadline)
            .await
            .context("the image of the live database's container is not known")?;

        let name = format!("b42-rehearsal-{}", self.id);
        let user = self.live.database.get_username();
        let password = random_password()?;
        let mut run = Command::new("docker");
        run.args(["run", "-d", "--name", &name])
            .arg("--label")
            .arg(format!("{LABEL}={}", self.live.home.display()))
            .args(["--tmpfs", PGDATA, "-p", "127.0.0.1::5432"])
            .arg("-e")
            .arg(format!("PGDATA={PGDATA}"))
            .arg("-e")
            .arg(format!("POSTGRES_USER={user}"))
            // By name only: the value is not on the command line.
            .args(["-e", "POSTGRES_PASSWORD", image.trim()])
            .env("POSTGRES_PASSWORD", &password);
        target::run(&mut run, log()?, deadline).await?;

        let mut port = Command::new("docker");
        port.args(["port", &name, "5432/tcp"]);
        let published = target::output(&mut port, log()?, deadline).await?;
        let port: u16 = published
            .lines()
            .next()
            .and_then(|line| line.rsplit_once(':'))
            .and_then(|(_, port)| port.trim().parse().ok())
            .with_context(|| format!("no port of {name}: {published}"))?;

        let db = database_name(&self.live.database);
        let database = b42_store::connections::named(
            PgConnectOptions::new_without_pgpass()
                .host("127.0.0.1")
                .port(port)
                .username(user)
                .password(&password)
                .database(db),
        );
        let url = format!(
            "postgres://{}:{password}@127.0.0.1:{port}/{}",
            encoded(user),
            encoded(db)
        );
        let second = Target {
            env: Environment::Only(self.environment(&url)),
            database,
            container: name,
            dump: folder.join("live.dump"),
            log: self.live.log.clone(),
            deadline,
            home: folder,
        };
        check_apart(&self.live, &second)?;
        second.await_login(LOGIN_LIMIT).await?;
        Ok(second)
    }

    /// Step `dump`: the live database into the dump of `second`.
    pub async fn dump(&self, second: &Target) -> Result<()> {
        check_apart(&self.live, second)?;
        // Made for the owner's user only, before a row is in it.
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&second.dump)?;
        std::fs::set_permissions(&second.dump, Permissions::from_mode(0o600))?;
        let mut live = self.live.clone();
        live.dump = second.dump.clone();
        live.dump(database_name(&self.live.database)).await
    }

    /// Step `restore`: the dump into the database of `second`.
    pub async fn restore(&self, second: &Target) -> Result<()> {
        check_apart(&self.live, second)?;
        second.restore(database_name(&self.live.database)).await
    }

    /// Step `empty`: no rows but the migrations'.
    pub async fn empty(&self, second: &Target) -> Result<()> {
        check_apart(&self.live, second)?;
        second
            .bounded(async {
                let mut c = sqlx::PgConnection::connect_with(&second.database).await?;
                let tables: Option<String> = sqlx::query_scalar(
                    "select string_agg(format('%I.%I', schemaname, tablename), ', ') \
                     from pg_tables \
                     where schemaname not in ('pg_catalog', 'information_schema') \
                     and tablename <> '_sqlx_migrations'",
                )
                .fetch_one(&mut c)
                .await?;
                if let Some(tables) = tables {
                    sqlx::query(&format!("truncate table {tables}"))
                        .execute(&mut c)
                        .await?;
                }
                Ok(())
            })
            .await
    }
}

/// The times of a whole rehearsal.
pub struct Limits {
    /// All of it, `remove` too.
    pub all: Duration,
    /// The last part of `all`, kept for `remove`.
    pub remove: Duration,
    /// Each heartbeat.
    pub heartbeat: Duration,
}

/// Why a rehearsal did not pass.
#[derive(Debug)]
pub struct Failure {
    /// The name of the step that failed.
    pub step: &'static str,
    pub reason: String,
    /// The last lines of the rehearsal's `daemon.log` and herdr `server.log`.
    pub last_lines: String,
}

impl Rehearsal {
    /// Every step of arc42 06, `remove` after every end. `log` takes the lines of the log.
    pub async fn run(&self, limits: Limits, log: &(dyn Fn(&str) + Sync)) -> Result<(), Failure> {
        // The steps end where the time kept for `remove` begins.
        let until = Instant::now() + limits.all.saturating_sub(limits.remove);
        let mut step = "database";
        let passed = self
            .ending_at(until)
            .steps(limits.heartbeat, &mut step, log)
            .await;

        // Read before `remove` takes the files.
        let last_lines = last_lines(&self.live.home.join(FOLDER));
        let mut failure = passed.err().map(|e| Failure {
            step,
            reason: format!("{e:#}"),
            last_lines: last_lines.clone(),
        });
        if let Some(f) = &failure {
            log(&format!("rehearsal: {}: failed: {}", f.step, f.reason));
            log(&f.last_lines);
        }

        match remove_within(&self.live, limits.remove).await {
            Ok(()) => log("rehearsal: remove: passed"),
            Err(e) => {
                let reason = format!("{e:#}; left: {}", left(&self.live).await);
                log(&format!("rehearsal: remove: failed: {reason}"));
                match &mut failure {
                    // The step that failed first stays the one that is told.
                    Some(f) => f.reason = format!("{}; remove failed: {reason}", f.reason),
                    None => {
                        log(&last_lines);
                        failure = Some(Failure {
                            step: "remove",
                            reason,
                            last_lines,
                        });
                    }
                }
            }
        }
        failure.map_or(Ok(()), Err)
    }

    /// This rehearsal with `until` as the deadline of its steps, or the live target's if that
    /// is sooner.
    fn ending_at(&self, until: Instant) -> Rehearsal {
        let mut live = self.live.clone();
        live.deadline = Some(live.deadline.map_or(until, |at| at.min(until)));
        Rehearsal::new(
            live,
            self.id,
            &self.old,
            &self.new,
            self.herdr.clone(),
            self.added.clone(),
        )
    }

    /// The steps before `remove`; `step` is the one that runs.
    async fn steps(
        &self,
        heartbeat: Duration,
        step: &mut &'static str,
        log: &(dyn Fn(&str) + Sync),
    ) -> Result<()> {
        let mut next = |name: &'static str| {
            log(&format!("rehearsal: {step}: passed"));
            *step = name;
        };
        let second = self.database().await?;
        next("dump");
        self.dump(&second).await?;
        next("restore");
        self.restore(&second).await?;
        next("empty");
        self.empty(&second).await?;
        // Both stops are the old build's, as in a rollback.
        let old = release::dir(&second.home, &self.old);
        next("start old");
        start(&second, &self.old, heartbeat).await?;
        next("stop old");
        second.stop(&old).await?;
        next("start new");
        let before = migrations(&second).await?;
        start(&second, &self.new, heartbeat).await?;
        next("stop new");
        second.stop(&old).await?;
        next("start old again");
        if migrations(&second).await? != before {
            self.restore(&second).await?;
            self.empty(&second).await?;
        }
        start(&second, &self.old, heartbeat).await?;
        // The last one has no next step to report it.
        next("remove");
        Ok(())
    }
}

/// Point `current` of `second` at `sha`, `b42 up`, and wait for its heartbeat.
async fn start(second: &Target, sha: &str, heartbeat: Duration) -> Result<()> {
    release::switch(&second.home, sha)?;
    let since = second.now().await?;
    second.start(&release::current(&second.home)).await?;
    second.await_beat(sha, &since, heartbeat, POLL).await
}

/// The migrations the database of `second` has, as one string.
async fn migrations(second: &Target) -> Result<String> {
    second
        .bounded(async {
            let mut c = sqlx::PgConnection::connect_with(&second.database).await?;
            Ok(sqlx::query_scalar(
                "select coalesce(string_agg(version::text, ',' order by version), '') \
                 from _sqlx_migrations",
            )
            .fetch_one(&mut c)
            .await?)
        })
        .await
}

/// The last lines of the logs of the rehearsal in `folder`.
fn last_lines(folder: &Path) -> String {
    let tail = |name: &str| {
        // A link in place of the folder does not lead to the rehearsal's logs.
        let text = if folder.is_symlink() {
            Vec::new()
        } else {
            std::fs::read(folder.join(name)).unwrap_or_default()
        };
        let text = String::from_utf8_lossy(&text);
        let lines: Vec<&str> = text.lines().collect();
        lines[lines.len().saturating_sub(LAST_LINES)..].join("\n")
    };
    format!(
        "daemon.log:\n{}\nherdr server.log:\n{}",
        tail("daemon.log"),
        tail("herdr/server.log")
    )
}

/// What a failed `remove` left of the rehearsal: its containers and its folder.
async fn left(live: &Target) -> String {
    let label = format!("label={LABEL}={}", live.home.display());
    let mut list = Command::new("docker");
    list.args(["ps", "-a", "--filter", &label, "--format", "{{.Names}}"]);
    let found = async {
        let deadline = Some(Instant::now() + LIST_LIMIT);
        target::output(&mut list, live.log_file()?, deadline).await
    };
    let mut left: Vec<String> = match found.await {
        Ok(names) => names
            .split_whitespace()
            .map(|name| format!("container {name}"))
            .collect(),
        Err(_) => vec![format!("containers unknown (look for {label})")],
    };
    let folder = live.home.join(FOLDER);
    if folder.exists() || folder.is_symlink() {
        left.push(folder.display().to_string());
    }
    left.join(", ")
}

/// An error when the home, herdr directory or database of `second` are the live ones.
pub fn check_apart(live: &Target, second: &Target) -> Result<()> {
    anyhow::ensure!(
        resolved(&live.home) != resolved(&second.home),
        "the rehearsal has the live home"
    );
    anyhow::ensure!(
        resolved(&live.home.join("herdr")) != resolved(&second.home.join("herdr")),
        "the rehearsal has the live herdr directory"
    );
    anyhow::ensure!(
        place(&live.database) != place(&second.database),
        "the rehearsal has the live database"
    );
    Ok(())
}

/// Step `remove`: what is there of the rehearsal of the live instance's home.
pub async fn remove(live: &Target) -> Result<()> {
    remove_within(live, REMOVE_LIMIT).await
}

/// [`remove`] with `limit` as its time.
async fn remove_within(live: &Target, limit: Duration) -> Result<()> {
    let folder = live.home.join(FOLDER);
    // No password is known here, and nothing that only stops needs the database.
    let nowhere = "postgres://postgres@127.0.0.1:1/none";
    let mut second = live.clone();
    second.home = folder.clone();
    second.env = Environment::Only(fixed_environment(&folder, nowhere));
    second.deadline = Some(Instant::now() + limit);
    if let Some(dir) = second.log.parent() {
        std::fs::create_dir_all(dir)?;
    }

    // A link in place of the folder is only unlinked: what it leads to is not the rehearsal.
    let there = folder.is_dir() && !folder.is_symlink();
    let stopped = if there {
        stop(live, &second).await
    } else {
        Ok(())
    };
    // The containers go even when something would not stop.
    let removed = remove_containers(live, &second).await;
    stopped.context("the rehearsal did not stop")?;
    removed.context("the rehearsal's container was not removed")?;

    if there {
        std::fs::remove_dir_all(&folder)
            .with_context(|| format!("cannot remove {}", folder.display()))?;
    } else {
        remove_if_there(&folder)?;
    }
    Ok(())
}

/// Stop the daemon and the herdr of the rehearsal `second`.
async fn stop(live: &Target, second: &Target) -> Result<()> {
    let folder = &second.home;
    let herdr_dir = folder.join("herdr");
    anyhow::ensure!(
        resolved(&herdr_dir) != resolved(&live.home.join("herdr")),
        "{} is the live herdr directory",
        herdr_dir.display()
    );
    let current = release::current(folder);
    if current.join("b42").is_file() {
        // A release that cannot stop must not keep the leftover: herdr is stopped below, and
        // the daemon lock says whether that was enough.
        // Half the time at most: one that hangs leaves time for herdr and the container.
        let mut down = second.clone();
        down.deadline = second.deadline.map(|at| {
            let now = Instant::now();
            now + at.saturating_duration_since(now) / 2
        });
        if let Err(e) = down.b42(&current, &["down"]).await {
            use std::io::Write;
            writeln!(second.log_file()?, "rehearsal: b42 down: {e:#}")?;
        }
    }
    stop_herdr(second).await?;
    second.await_daemon_gone().await
}

/// `herdr server stop` for a leftover that may have no release to do it.
async fn stop_herdr(second: &Target) -> Result<()> {
    let program = second.home.join("bin/herdr");
    let dir = second.home.join("herdr");
    if !program.exists() || !dir.join("herdr/herdr.sock").exists() {
        return Ok(());
    }
    let command = |args: [&str; 2]| {
        let mut c = Command::new(&program);
        c.args(args).env_clear();
        if let Environment::Only(list) = &second.env {
            c.envs(list.iter().map(|(k, v)| (k, v)));
        }
        c.env("XDG_CONFIG_HOME", &dir);
        c
    };
    let stop = &mut command(["server", "stop"]);
    let Err(e) = target::run(stop, second.log_file()?, second.deadline).await else {
        return Ok(());
    };
    // A socket left by a server that died is nothing to stop.
    let list = &mut command(["workspace", "list"]);
    match target::run(list, second.log_file()?, second.deadline).await {
        Ok(()) => Err(e),
        Err(_) => Ok(()),
    }
}

/// Remove every container with the label of the live home.
async fn remove_containers(live: &Target, second: &Target) -> Result<()> {
    let mut list = Command::new("docker");
    list.args(["ps", "-aq", "--filter"])
        .arg(format!("label={LABEL}={}", live.home.display()));
    let found = target::output(&mut list, second.log_file()?, second.deadline).await?;
    let ids: Vec<&str> = found.split_whitespace().collect();
    if ids.is_empty() {
        return Ok(());
    }
    let mut rm = Command::new("docker");
    rm.args(["rm", "-f", "-v"]).args(ids);
    target::run(&mut rm, second.log_file()?, second.deadline).await
}

/// The fixed environment list of the rehearsal in `folder` (arc42 05). It is built here only,
/// and nothing of the deploy's environment but [`FROM_HOST`] gets into it.
fn fixed_environment(folder: &Path, database_url: &str) -> Vec<(String, String)> {
    let at = |path: &str| folder.join(path).display().to_string();
    let home = folder.display().to_string();
    let mut list: Vec<(String, String)> = [
        ("HOME", at("user")),
        ("PATH", format!("{}:/usr/bin:/bin", at("bin"))),
        ("SHELL", "/bin/sh".into()),
        ("B42_HOME", home.clone()),
        ("B42_RUNS_DIR", at("runs")),
        // Made empty by `folder`.
        ("B42_CONFIG", at(SETTINGS)),
        // Neither of these two is ever made.
        ("GH_CONFIG_DIR", at("no-gh")),
        ("DOCKER_HOST", format!("unix://{}", at("no-docker.sock"))),
        ("B42_REPO_DIR", home),
        ("B42_DATABASE_URL", database_url.into()),
        ("B42_USAGE_CLAUDE", at("bin/claude")),
    ]
    .map(|(k, v)| (k.to_owned(), v))
    .into();
    for name in FROM_HOST {
        if let Ok(value) = std::env::var(name) {
            list.push((name.to_owned(), value));
        }
    }
    list
}

/// The live herdr config, if there is one, and nothing else of that directory.
fn copy_herdr_config(live_home: &Path, folder: &Path) -> Result<()> {
    let from = live_home.join("herdr/herdr/config.toml");
    let to = folder.join("herdr/herdr/config.toml");
    // Copying a file onto itself would empty it.
    anyhow::ensure!(
        resolved(&live_home.join("herdr/herdr")) != resolved(&folder.join("herdr/herdr")),
        "the rehearsal has the live herdr directory"
    );
    remove_if_there(&to)?;
    if from.exists() {
        std::fs::copy(&from, &to).context("cannot copy the herdr config")?;
    }
    Ok(())
}

fn remove_if_there(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// `path` with its links followed, as far as it is there.
fn resolved(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn database_name(options: &PgConnectOptions) -> &str {
    options.get_database().unwrap_or(options.get_username())
}

/// Which database `options` lead to: host, port and name.
fn place(options: &PgConnectOptions) -> (&str, u16, &str) {
    let host = match options.get_host() {
        "localhost" | "::1" => "127.0.0.1",
        host => host,
    };
    (host, options.get_port(), database_name(options))
}

/// 32 hex digits from the system's random source; they need no escaping in a URL.
fn random_password() -> Result<String> {
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// `text` as a part of a URL.
fn encoded(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}
