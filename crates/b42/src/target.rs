//! One instance of bureau42 and what a deploy does to it (arc42 05 "A target"): stop,
//! start, heartbeat, dump and restore. What differs between instances is data.

use crate::deploy::{WORKER_ENV, short};
use anyhow::{Context, Result};
use sqlx::postgres::PgConnectOptions;
use sqlx::{Connection, PgConnection};
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// The environment of the release's `b42`. Docker commands keep the deploy's own.
#[derive(Debug, Clone)]
pub enum Environment {
    /// The deploy's, plus these.
    Deploy(Vec<(String, String)>),
    /// Empty, plus these and nothing else.
    Only(Vec<(String, String)>),
}

#[derive(Debug, Clone)]
pub struct Target {
    pub home: PathBuf,
    pub env: Environment,
    pub database: PgConnectOptions,
    /// Where `pg_dump` and `pg_restore` run.
    pub container: String,
    /// The path of the dump.
    pub dump: PathBuf,
    /// Commands write their output here.
    pub log: PathBuf,
    /// When it passes, commands are killed and database calls end.
    pub deadline: Option<Instant>,
}

impl Target {
    /// `<release>/b42 down`, then wait until the daemon is gone.
    pub async fn stop(&self, release: &Path) -> Result<()> {
        self.b42(release, &["down"]).await?;
        self.await_daemon_gone().await
    }

    /// Wait until no daemon of this home holds `daemon.lock`.
    pub(crate) async fn await_daemon_gone(&self) -> Result<()> {
        let lock = std::fs::File::create(self.home.join("daemon.lock"))?;
        let start = Instant::now();
        while lock.try_lock().is_err() {
            anyhow::ensure!(
                start.elapsed() < Duration::from_secs(60) && !self.expired(),
                "the daemon did not stop"
            );
            self.pause(Duration::from_millis(200)).await;
        }
        lock.unlock()?;
        Ok(())
    }

    /// `<release>/b42 up`.
    pub async fn start(&self, release: &Path) -> Result<()> {
        self.b42(release, &["up"]).await
    }

    /// The database's time, as text.
    pub async fn now(&self) -> Result<String> {
        self.bounded(async {
            Ok(sqlx::query_scalar("select clock_timestamp()::text")
                .fetch_one(&mut self.connect_admin().await?)
                .await?)
        })
        .await
    }

    /// Wait up to `limit` for a heartbeat of `sha` written after `since`.
    pub async fn await_beat(
        &self,
        sha: &str,
        since: &str,
        limit: Duration,
        poll: Duration,
    ) -> Result<()> {
        let start = Instant::now();
        loop {
            if self.beats(sha, since).await {
                return Ok(());
            }
            anyhow::ensure!(
                !self.expired(),
                "no heartbeat of {} by the deadline",
                short(sha)
            );
            anyhow::ensure!(
                start.elapsed() < limit,
                "no heartbeat of {} within {} s",
                short(sha),
                limit.as_secs()
            );
            self.pause(poll).await;
        }
    }

    /// Wait up to `limit` until the database takes a login over TCP.
    pub(crate) async fn await_login(&self, limit: Duration) -> Result<()> {
        let start = Instant::now();
        loop {
            // A port that is published but not served yet may never answer.
            let attempt = tokio::time::timeout(Duration::from_secs(5), self.connect_admin());
            if let Ok(Ok(Ok(_))) = self.bounded(async { Ok(attempt.await) }).await {
                return Ok(());
            }
            anyhow::ensure!(
                !self.expired() && start.elapsed() < limit,
                "the database of {} takes no login",
                self.container
            );
            self.pause(Duration::from_millis(200)).await;
        }
    }

    /// `pg_dump` of the database `db` into `self.dump`.
    pub async fn dump(&self, db: &str) -> Result<()> {
        let mut pg_dump = self.docker("pg_dump");
        pg_dump
            .args(["-Fc", db])
            .stdin(Stdio::null())
            .stdout(std::fs::File::create(&self.dump)?)
            .stderr(self.log_file()?);
        let status = finish(&mut pg_dump, "docker", self.deadline).await?;
        anyhow::ensure!(status.success(), "pg_dump failed: {status}");
        Ok(())
    }

    /// A new database `name` with `self.dump` in it.
    pub async fn restore(&self, name: &str) -> Result<()> {
        self.drop_database(name).await?;
        self.bounded(async {
            sqlx::query(&format!("create database \"{name}\" template template0"))
                .execute(&mut self.connect_admin().await?)
                .await?;
            Ok(())
        })
        .await?;
        let log = self.log_file()?;
        let mut pg_restore = self.docker("pg_restore");
        pg_restore
            .args(["--exit-on-error", "-d", name])
            .stdin(std::fs::File::open(&self.dump)?)
            .stdout(log.try_clone()?)
            .stderr(log);
        let status = finish(&mut pg_restore, "docker", self.deadline).await?;
        anyhow::ensure!(status.success(), "the backup does not restore: {status}");
        Ok(())
    }

    pub(crate) async fn drop_database(&self, name: &str) -> Result<()> {
        self.bounded(async {
            sqlx::query(&format!("drop database if exists \"{name}\" with (force)"))
                .execute(&mut self.connect_admin().await?)
                .await?;
            Ok(())
        })
        .await
    }

    /// A connection that is not to the instance's database, to create and rename databases.
    pub(crate) async fn connect_admin(&self) -> Result<PgConnection> {
        let options = self.database.clone().database("template1");
        Ok(PgConnection::connect_with(&options).await?)
    }

    /// Run the `b42` of `release`, its output into the log.
    pub(crate) async fn b42(&self, release: &Path, args: &[&str]) -> Result<()> {
        let mut c = Command::new(release.join("b42"));
        c.args(args);
        match &self.env {
            // `up` hands its environment to the daemon, whose deploys must start afresh.
            Environment::Deploy(added) => c
                .env_remove(WORKER_ENV)
                .env("B42_HOME", &self.home)
                .envs(added.iter().map(|(k, v)| (k, v))),
            Environment::Only(list) => c.env_clear().envs(list.iter().map(|(k, v)| (k, v))),
        };
        run(&mut c, self.log_file()?, self.deadline).await
    }

    /// Whether the daemon of `sha` wrote a heartbeat after `since`. A database that does not
    /// answer, or has no such column yet, is a no.
    async fn beats(&self, sha: &str, since: &str) -> bool {
        let found = self.bounded(async {
            let mut c = PgConnection::connect_with(&self.database).await?;
            let found: bool = sqlx::query_scalar(
                "select exists (select 1 from daemon_heartbeat \
                 where sha = $1 and at > $2::timestamptz)",
            )
            .bind(sha)
            .bind(since)
            .fetch_one(&mut c)
            .await?;
            Ok(found)
        });
        found.await.unwrap_or(false)
    }

    fn docker(&self, program: &str) -> Command {
        let mut c = Command::new("docker");
        c.args(["exec", "-i", &self.container, program, "-U"])
            .arg(self.database.get_username());
        c
    }

    pub(crate) fn log_file(&self) -> Result<std::fs::File> {
        Ok(std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log)?)
    }

    fn expired(&self) -> bool {
        self.deadline.is_some_and(|at| Instant::now() >= at)
    }

    /// Sleep for `time`, but not past the deadline.
    async fn pause(&self, time: Duration) {
        let time = self.deadline.map_or(time, |at| {
            time.min(at.saturating_duration_since(Instant::now()))
        });
        tokio::time::sleep(time).await;
    }

    /// A database call, ended at the deadline.
    pub(crate) async fn bounded<T>(&self, call: impl Future<Output = Result<T>>) -> Result<T> {
        match self.deadline {
            None => call.await,
            Some(at) => tokio::time::timeout_at(at.into(), call)
                .await
                .context("the database did not answer by the deadline")?,
        }
    }
}

/// Run a program, its output into `log`; it must succeed.
pub(crate) async fn run(
    cmd: &mut Command,
    log: std::fs::File,
    deadline: Option<Instant>,
) -> Result<()> {
    // Not `{cmd:?}`: that shows the environment.
    let name = program(cmd);
    cmd.stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    let status = finish(cmd, &name, deadline).await?;
    anyhow::ensure!(status.success(), "{name} failed: {status}");
    Ok(())
}

/// Run a program that must succeed and return what it prints; its errors go into `log`.
pub(crate) async fn output(
    cmd: &mut Command,
    log: std::fs::File,
    deadline: Option<Instant>,
) -> Result<String> {
    let name = program(cmd);
    // A file, not a pipe: nothing has to read it while the program runs.
    let mut out = tempfile::tempfile()?;
    cmd.stdin(Stdio::null())
        .stdout(out.try_clone()?)
        .stderr(log);
    let status = finish(cmd, &name, deadline).await?;
    anyhow::ensure!(status.success(), "{name} failed: {status}");
    out.rewind()?;
    let mut text = String::new();
    out.read_to_string(&mut text)?;
    Ok(text)
}

/// Wait for a program to end. With a deadline it runs in a process group of its own, which is
/// killed when the deadline passes.
async fn finish(cmd: &mut Command, name: &str, deadline: Option<Instant>) -> Result<ExitStatus> {
    use std::os::unix::process::CommandExt;
    let cannot = || format!("cannot run {name}");
    let Some(at) = deadline else {
        return cmd.status().with_context(cannot);
    };
    anyhow::ensure!(
        Instant::now() < at,
        "{name} not started: the deadline passed"
    );
    let mut child = cmd.process_group(0).spawn().with_context(cannot)?;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        let left = at.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        tokio::time::sleep(left.min(Duration::from_millis(50))).await;
    }
    // Safety: `kill` touches no memory. The child is not reaped yet, so its id is still its own.
    unsafe {
        libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL);
    }
    child.wait()?;
    anyhow::bail!("{name} was killed at the deadline")
}

fn program(cmd: &Command) -> String {
    let name = Path::new(cmd.get_program())
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    match cmd.get_args().next() {
        Some(a) => format!("{name} {}", a.to_string_lossy()),
        None => name,
    }
}
