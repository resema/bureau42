//! `b42 deploy` (SYS-64, ADR-0022): build a commit of bureau42's own repository, rehearse it on
//! a second instance (SYS-132, ADR-0058), hold new work, back up the database, try the migrations
//! on a copy, switch, and go back by itself when the new build is unhealthy. It runs outside the
//! daemon.
//!
//! The journal `<home>/deploys/journal.json` is written before each step, so that a run that died
//! is finished or undone by the next. It is a file because a rollback puts the database back; the
//! `deploys` table mirrors it.

use crate::rehearsal::{self, Failure, Limits, Rehearsal};
use crate::release;
use crate::target::{self, Environment, Target};
use anyhow::{Context, Result, anyhow, bail};
use b42_inbox::store::{self as inbox, NewItem};
use b42_inbox::{HerdrNotifier, Notifier};
use b42_store::heartbeat::PASS_EVERY;
use b42_store::hold;
use serde::{Deserialize, Serialize};
use sqlx::postgres::PgConnectOptions;
use sqlx::{Connection, PgConnection, PgPool};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub use b42_store::settings::{CARGO_ENV, CONTAINER_ENV, SELF_REPO_ENV};
pub const DEFAULT_CONTAINER: &str = "bureau42-v2-db-1";
/// Set on the process that does the work, in a session of its own.
pub(crate) const WORKER_ENV: &str = "B42_DEPLOY_WORKER";
/// How many dumps `backups` keeps after a deploy that went live.
const KEEP_DUMPS: usize = 10;
/// How long a whole rehearsal may take (SYS-135), and the last part of it, kept for its removal.
const REHEARSAL_LIMIT: Duration = Duration::from_secs(10 * 60);
const REHEARSAL_REMOVE_LIMIT: Duration = Duration::from_secs(60);

#[derive(clap::Args, Clone)]
pub struct DeployArgs {
    /// The commit to deploy
    #[arg(required_unless_present_any = ["main", "abandon"], conflicts_with = "main")]
    pub sha: Option<String>,
    /// The head of the default branch
    #[arg(long)]
    pub main: bool,
    /// Do not wait for the deploy to end
    #[arg(long)]
    pub detach: bool,
    /// End a deploy whose rollback's start failed, keeping the release and database in place
    #[arg(long, conflicts_with_all = ["sha", "main", "detach"])]
    pub abandon: bool,
}

/// This command again, as the worker in a new session.
pub(crate) fn spawn_worker(detach: bool) -> Result<std::process::Child> {
    use std::os::unix::process::CommandExt;
    let mut worker = Command::new(std::env::current_exe()?);
    worker
        .args(std::env::args_os().skip(1))
        .env(WORKER_ENV, "1")
        .env_remove("B42_SUPERVISED")
        .stdin(Stdio::null());
    if detach {
        worker.stdout(Stdio::null()).stderr(Stdio::null());
    }
    // Safety: `setsid` is async-signal-safe and touches no memory of the parent.
    unsafe {
        worker.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    Ok(worker.spawn()?)
}

/// `b42 deploy`: run the work in a new session, so that stopping the daemon and its herdr does
/// not stop it, and wait for it unless `--detach`.
pub async fn command(args: DeployArgs) -> Result<i32> {
    // It stops and starts nothing, so it needs no session of its own.
    if args.abandon {
        abandon(&Settings::from_env()?).await?;
        return Ok(0);
    }
    if std::env::var_os(WORKER_ENV).is_some() {
        let settings = Settings::from_env()?;
        let notifier = HerdrNotifier::from_env();
        return match deploy(&settings, args.sha.as_deref(), &notifier).await {
            Ok(State::Done) => Ok(0),
            Ok(_) => Ok(1),
            Err(e) => {
                tell_not_started(&settings, &notifier, &format!("{e:#}")).await;
                Err(e)
            }
        };
    }
    let mut child = spawn_worker(args.detach).context("cannot start the deploy")?;
    if args.detach {
        println!(
            "the deploy runs on its own; its log is in {}",
            b42_herdr::home_dir().join("deploys").display()
        );
        return Ok(0);
    }
    Ok(child.wait()?.code().unwrap_or(1))
}

/// A deploy that could not begin has no journal to tell of it, and a detached one no terminal.
async fn tell_not_started(s: &Settings, notifier: &dyn Notifier, why: &str) {
    if read_journal(&s.home).is_ok_and(|j| j.is_some_and(|(j, _)| !j.state.ended())) {
        return;
    }
    let title = "Deploy did not start";
    let item = NewItem {
        kind: "exception".into(),
        subject: "deploy".into(),
        title: title.into(),
        body: why.into(),
        options: vec!["ok".into()],
    };
    if let Ok(pool) = b42_store::connect_with(s.database.clone()).await
        && inbox::add(&pool, &item).await.is_ok()
    {
        notifier.notify("deploy needs you", title);
    }
}

/// Where the commits come from.
#[derive(Debug, Clone)]
pub struct Source {
    pub url: String,
    pub default_branch: String,
}

#[derive(Clone)]
pub struct Settings {
    pub home: PathBuf,
    pub database: PgConnectOptions,
    /// Added to the environment of the releases' `b42` (tests).
    pub env: Vec<(String, String)>,
    pub container: String,
    pub cargo: String,
    /// `None`: the registered repository that `self_repo` names, on GitHub.
    pub source: Option<Source>,
    pub self_repo: Option<String>,
    /// ASSUMPTION: a step takes 20 minutes at most, a queue entry's checks 30.
    pub wait_limit: Duration,
    /// Design Q4: a healthy heartbeat within 2 minutes.
    pub health_limit: Duration,
    pub poll: Duration,
}

/// #198: for the tests of `b42 deploy`, whose daemon runs on when a test ends early. A `home`
/// in the temporary folder that is gone when its settings are dropped was a test's: end what
/// still runs from it. A home that exists, as the live one does, is left alone.
impl Drop for Settings {
    fn drop(&mut self) {
        let temporary = self.home.starts_with(std::env::temp_dir());
        if temporary && matches!(self.home.try_exists(), Ok(false)) {
            kill_left_under(&self.home);
        }
    }
}

/// SIGKILL every process whose command line names something under `home`, and their children.
fn kill_left_under(home: &Path) {
    let Ok(out) = Command::new("ps")
        .args(["-A", "-ww", "-o", "pid=,ppid=,args="])
        .output()
    else {
        return;
    };
    let dir = format!("{}/", home.display());
    let table = String::from_utf8_lossy(&out.stdout);
    let processes: Vec<(i32, i32, &str)> = table
        .lines()
        .filter_map(|line| {
            let (pid, rest) = line.trim().split_once(' ')?;
            let (ppid, args) = rest.trim_start().split_once(' ')?;
            Some((pid.parse().ok()?, ppid.parse().ok()?, args))
        })
        .collect();
    let mut left: Vec<i32> = processes
        .iter()
        .filter(|(_, _, args)| args.contains(&dir))
        .map(|&(pid, _, _)| pid)
        .collect();
    let mut next = 0;
    while let Some(&parent) = left.get(next) {
        for &(pid, ppid, _) in &processes {
            if ppid == parent && !left.contains(&pid) {
                left.push(pid);
            }
        }
        next += 1;
    }
    for pid in left {
        if pid > 1 && pid.unsigned_abs() != std::process::id() {
            // Safety: `kill` takes no pointers.
            unsafe { libc::kill(pid, libc::SIGKILL) };
        }
    }
}

impl Settings {
    pub fn from_env() -> Result<Settings> {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let own = b42_store::settings::deploy()?.with_env(var);
        Ok(Settings {
            home: b42_herdr::home_dir(),
            database: b42_store::database_options()?,
            env: Vec::new(),
            container: own.container.unwrap_or_else(|| DEFAULT_CONTAINER.into()),
            cargo: own.cargo.unwrap_or_else(|| "cargo".into()),
            source: None,
            self_repo: own.self_repo,
            wait_limit: Duration::from_secs(40 * 60),
            health_limit: Duration::from_secs(2 * 60),
            poll: Duration::from_secs(2),
        })
    }
}

/// The states of a deploy, in order. Up to `Trial` nothing that runs was touched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Building the release.
    Building,
    /// Trying the release on a second instance; nothing is held yet.
    Rehearsing,
    /// New work is held; waiting for what runs.
    Waiting,
    /// `pg_dump`, and a restore of it into a database of its own.
    Backup,
    /// The new migrations on that copy.
    Trial,
    /// Stopping, moving `current`, starting.
    Switching,
    /// Waiting for the heartbeat of the new commit.
    Checking,
    /// Going back to the old build and, if a migration ran, the dump.
    RollingBack,
    Done,
    /// Given up before anything that runs was touched.
    Failed,
    RolledBack,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Building => "building",
            State::Rehearsing => "rehearsing",
            State::Waiting => "waiting",
            State::Backup => "backup",
            State::Trial => "trial",
            State::Switching => "switching",
            State::Checking => "checking",
            State::RollingBack => "rolling_back",
            State::Done => "done",
            State::Failed => "failed",
            State::RolledBack => "rolled_back",
        }
    }

    pub fn ended(self) -> bool {
        matches!(self, State::Done | State::Failed | State::RolledBack)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Journal {
    pub id: i64,
    pub sha: String,
    pub prev: String,
    pub state: State,
    #[serde(default)]
    pub reason: String,
    /// The backup to go back to; empty once a rollback has the database back.
    #[serde(default)]
    pub dump: PathBuf,
    /// The migrations of the database when it was dumped.
    #[serde(default)]
    pub versions: String,
    /// The new commit brings a migration.
    #[serde(default)]
    pub migrates: bool,
}

pub fn journal_path(home: &Path) -> PathBuf {
    home.join("deploys").join("journal.json")
}

/// The journal as it is in the file. `by_hand` marks the one of a `b42 install` (ADR-0059); it
/// is not a field of [`Journal`], so that code which builds one still compiles.
#[derive(Serialize, Deserialize)]
struct Stored<J> {
    #[serde(flatten)]
    journal: J,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    by_hand: bool,
}

/// The journal, and whether it is one of an install.
pub(crate) fn read_journal(home: &Path) -> Result<Option<(Journal, bool)>> {
    match std::fs::read(journal_path(home)) {
        Ok(bytes) => {
            let stored: Stored<Journal> =
                serde_json::from_slice(&bytes).context("the journal is not valid")?;
            Ok(Some((stored.journal, stored.by_hand)))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub(crate) fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

/// The last `n` lines of a file.
fn tail(path: &Path, n: usize) -> String {
    let text = std::fs::read(path).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// A deploy, or an install (`by_hand`).
pub(crate) struct Deploy<'a> {
    pub(crate) s: &'a Settings,
    notifier: &'a dyn Notifier,
    pub(crate) j: Journal,
    by_hand: bool,
    /// A release that pruning keeps besides those of the journal.
    pub(crate) spare: Option<String>,
}

/// The live instance of `s`, with no dump and no log yet.
pub(crate) fn target_of(s: &Settings) -> Target {
    Target {
        home: s.home.clone(),
        env: Environment::Deploy(s.env.clone()),
        database: s.database.clone(),
        container: s.container.clone(),
        dump: PathBuf::new(),
        log: PathBuf::new(),
        deadline: None,
    }
}

/// The one deploy at a time; held while the file is open.
pub(crate) fn lock(home: &Path) -> Result<std::fs::File> {
    std::fs::create_dir_all(home.join("deploys"))?;
    let lock = std::fs::File::create(home.join("deploy.lock"))?;
    if lock.try_lock().is_err() {
        bail!("another deploy runs");
    }
    Ok(lock)
}

/// `b42 deploy --abandon` (#243): end a deploy that is stuck in `rolling_back`, once the old
/// release and the database it expects are in place. It lifts the hold and keeps the dump.
pub async fn abandon(s: &Settings) -> Result<()> {
    let _lock = lock(&s.home)?;
    let Some((j, by_hand)) = read_journal(&s.home)?.filter(|(j, _)| !j.state.ended()) else {
        println!("there is no deploy to abandon");
        return Ok(());
    };
    anyhow::ensure!(
        j.state == State::RollingBack,
        "the deploy of {} stopped while {}, not while rolling back: plain `b42 deploy` \
         finishes or undoes it",
        short(&j.sha),
        j.state.as_str()
    );
    let current = release::current_sha(&s.home);
    anyhow::ensure!(
        current.as_ref() == Some(&j.prev),
        "`current` is {}, expected {}: run `b42 deploy {}` again to retry the rollback",
        current.as_deref().map_or("missing", short),
        short(&j.prev),
        short(&j.sha)
    );
    // What `restore_live` takes as back; the old build must not run on other migrations.
    let live = versions(&s.database).await.with_context(|| {
        format!(
            "the live database does not answer: run `b42 deploy {}` again to put the backup back",
            short(&j.sha)
        )
    })?;
    anyhow::ensure!(
        live == j.versions,
        "the database has the migrations [{live}], expected [{}]: run `b42 deploy {}` again to \
         put the backup back",
        j.versions,
        short(&j.sha)
    );
    let notifier = HerdrNotifier::from_env();
    let mut d = Deploy::new(s, &notifier, j, by_hand);
    hold::lift(&d.pool().await?).await?;
    d.j.reason
        .push_str("; the rollback's start failed; ended with `b42 deploy --abandon`");
    d.save(State::RolledBack).await?;
    let live = d.target();
    let since = live.now().await?;
    let limit = s.health_limit.min(PASS_EVERY * 3);
    let daemon = match live.await_beat(&d.j.prev, &since, limit, s.poll).await {
        Ok(()) => "its daemon beats",
        Err(_) => "no heartbeat of its daemon is seen: start it with `b42 up`",
    };
    d.log(&format!(
        "abandoned: {} is in place, the hold is lifted, {daemon}",
        short(&d.j.prev)
    ));
    Ok(())
}

/// Deploy `want` (`None`: the head of the default branch), after finishing or undoing a deploy
/// that died. Returns the state the deploy ended in.
pub async fn deploy(s: &Settings, want: Option<&str>, notifier: &dyn Notifier) -> Result<State> {
    let _lock = lock(&s.home)?;
    let id = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64;
    // A leftover rehearsal goes before anything else (SYS-136). One that will not go must not
    // keep a dead deploy from being finished: the rehearsal of the next one fails on it.
    let mut live = target_of(s);
    live.log = log_path(&s.home, id);
    if let Err(e) = rehearsal::remove(&live).await {
        log_to(
            &live.log,
            &format!("a leftover rehearsal was not removed: {e:#}"),
        );
    }
    if let Some((j, by_hand)) = read_journal(&s.home)?.filter(|(j, _)| !j.state.ended()) {
        let same = want.is_some_and(|w| j.sha.starts_with(w));
        let mut old = Deploy::new(s, notifier, j, by_hand);
        old.log_stopped();
        match old.j.state {
            _ if by_hand => old.finish_by_hand().await?,
            State::Switching | State::Checking => old.go_live().await?,
            State::RollingBack => old.roll_back().await?,
            // Nothing that runs was touched: give it up and start afresh.
            _ => old.give_up("it was interrupted", false).await?,
        }
        if same && old.j.state != State::Failed {
            return Ok(old.j.state);
        }
    }

    let sha = resolve(s, want).await?;
    let prev = release::current_sha(&s.home).with_context(|| {
        format!(
            "no release is installed: {} is missing (README, Deploy)",
            release::current(&s.home).display()
        )
    })?;
    if prev == sha {
        println!("{} runs already", short(&sha));
        return Ok(State::Done);
    }
    let j = Journal {
        id,
        sha,
        prev,
        state: State::Building,
        reason: String::new(),
        dump: PathBuf::new(),
        versions: String::new(),
        migrates: false,
    };
    let mut d = Deploy::new(s, notifier, j, false);
    if let Err(e) = d.build_release().await {
        d.give_up(&format!("{e:#}"), true).await?;
    } else if let Err(failure) = d.rehearse().await {
        d.block(failure).await?;
    } else {
        match d.prepare().await {
            Ok(()) => d.go_live().await?,
            Err(e) => d.give_up(&format!("{e:#}"), true).await?,
        }
    }
    Ok(d.j.state)
}

fn log_path(home: &Path, id: i64) -> PathBuf {
    home.join(format!("deploys/{id}.log"))
}

/// One line into the log of a deploy, and to the terminal.
fn log_to(path: &Path, line: &str) {
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() % 86400);
    let line = format!(
        "{:02}:{:02}:{:02}Z {line}",
        at / 3600,
        at / 60 % 60,
        at % 60
    );
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{line}");
    }
    // The terminal may be gone.
    let _ = writeln!(std::io::stdout(), "{line}");
}

/// The `herdr` on this process's `PATH`, which a rehearsal links.
fn find_herdr() -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join("herdr"))
        .find(|p| p.is_absolute() && p.is_file())
}

/// `path` as one word of a shell command; quoted only where it has to be.
fn shell_word(path: &Path) -> String {
    let text = path.display().to_string();
    let plain = |c: char| c.is_alphanumeric() || "/._-+".contains(c);
    if text.chars().all(plain) {
        text
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

/// The full sha of `want` in the source, fetched into the clone that releases are built from.
async fn resolve(s: &Settings, want: Option<&str>) -> Result<String> {
    let source = match &s.source {
        Some(source) => source.clone(),
        None => {
            let name = s.self_repo.as_deref().with_context(|| {
                format!(
                    "which repository is bureau42's own? Set {SELF_REPO_ENV}, or `self_repo` \
                     under `[deploy]` in ~/.config/bureau42/config.toml"
                )
            })?;
            let pool = b42_store::connect_with(s.database.clone()).await?;
            let row: Option<(String, String)> = sqlx::query_as(
                "select github, default_branch from repos where name = $1 or github = $1",
            )
            .bind(name)
            .fetch_optional(&pool)
            .await?;
            let (github, default_branch) =
                row.with_context(|| format!("no repository {name} is registered"))?;
            Source {
                url: format!("https://github.com/{github}.git"),
                default_branch,
            }
        }
    };
    let src = s.home.join("build/src");
    let git = |dir: &Path, args: &[&str]| -> Result<String> {
        let mut cmd = Command::new("git");
        cmd.args([
            "-c",
            "credential.helper=",
            "-c",
            "credential.helper=!gh auth git-credential",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0");
        let out = b42_gh::limit::git_output(&mut cmd, args.first().unwrap_or(&""), None)?;
        anyhow::ensure!(
            out.status.success(),
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    };
    if !src.join(".git").exists() {
        std::fs::create_dir_all(&src)?;
        git(&src, &["init", "--quiet"])?;
    }
    git(
        &src,
        &[
            "fetch",
            "--quiet",
            "--prune",
            &source.url,
            "+refs/heads/*:refs/remotes/origin/*",
        ],
    )?;
    let rev = match want {
        Some(sha) => format!("{sha}^{{commit}}"),
        None => format!("origin/{}^{{commit}}", source.default_branch),
    };
    git(&src, &["rev-parse", "--verify", "--end-of-options", &rev])
}

impl<'a> Deploy<'a> {
    pub(crate) fn new(
        s: &'a Settings,
        notifier: &'a dyn Notifier,
        j: Journal,
        by_hand: bool,
    ) -> Deploy<'a> {
        Deploy {
            s,
            notifier,
            j,
            by_hand,
            spare: None,
        }
    }

    /// Say that this one died, before it is finished or ended.
    pub(crate) fn log_stopped(&self) {
        let what = if self.by_hand {
            "an install"
        } else {
            "a deploy"
        };
        self.log(&format!(
            "{what} of {} stopped while {}",
            short(&self.j.sha),
            self.j.state.as_str()
        ));
    }

    fn log_path(&self) -> PathBuf {
        log_path(&self.s.home, self.j.id)
    }

    fn log_file(&self) -> Result<std::fs::File> {
        Ok(std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.log_path())?)
    }

    pub(crate) fn log(&self, line: &str) {
        log_to(&self.log_path(), line);
    }

    pub(crate) async fn pool(&self) -> Result<PgPool> {
        b42_store::connect_with(self.options()).await
    }

    pub(crate) fn options(&self) -> PgConnectOptions {
        self.s.database.clone()
    }

    pub(crate) fn database(&self) -> String {
        let o = &self.s.database;
        o.get_database().unwrap_or(o.get_username()).to_owned()
    }

    /// The live instance.
    pub(crate) fn target(&self) -> Target {
        Target {
            dump: self.j.dump.clone(),
            log: self.log_path(),
            ..target_of(self.s)
        }
    }

    /// Write the journal (atomically) and mirror it into `deploys`, as far as the database is
    /// there.
    pub(crate) async fn save(&mut self, state: State) -> Result<()> {
        self.j.state = state;
        let path = journal_path(&self.s.home);
        let new = path.with_extension("new");
        let mut file = std::fs::File::create(&new)?;
        let stored = Stored {
            journal: &self.j,
            by_hand: self.by_hand,
        };
        file.write_all(&serde_json::to_vec_pretty(&stored)?)?;
        file.sync_all()?;
        std::fs::rename(new, path)?;
        self.log(&format!("{}: {}", state.as_str(), short(&self.j.sha)));
        let row = async {
            let pool = self.pool().await?;
            sqlx::query(
                "insert into deploys (id, sha, prev_sha, state, reason, migrates) \
                 values ($1, $2, $3, $4, $5, $6) on conflict (id) do update set \
                 state = excluded.state, reason = excluded.reason, \
                 migrates = excluded.migrates, updated_at = now()",
            )
            .bind(self.j.id)
            .bind(&self.j.sha)
            .bind(&self.j.prev)
            .bind(state.as_str())
            .bind(&self.j.reason)
            .bind(self.j.migrates)
            .execute(&pool)
            .await?;
            anyhow::Ok(())
        };
        if let Err(e) = row.await {
            self.log(&format!("the deploys table was not written: {e:#}"));
        }
        Ok(())
    }

    /// Run a program, its output into the log.
    async fn run(&self, cmd: &mut Command) -> Result<()> {
        target::run(cmd, self.log_file()?, None).await
    }

    /// Build the release, up to where its rehearsal begins.
    async fn build_release(&mut self) -> Result<()> {
        self.save(State::Building).await?;
        self.build().await?;
        self.save(State::Rehearsing).await
    }

    /// Try the release on a second instance. A rehearsal that cannot run has failed (SYS-134).
    async fn rehearse(&self) -> Result<(), Failure> {
        let cannot = |step, reason| Failure {
            step,
            reason,
            last_lines: String::new(),
        };
        let live = self.target();
        rehearsal::remove(&live)
            .await
            .map_err(|e| cannot("remove", format!("{e:#}")))?;
        let herdr =
            find_herdr().ok_or_else(|| cannot("database", "no herdr is on the PATH".into()))?;
        let limits = Limits {
            all: REHEARSAL_LIMIT,
            remove: REHEARSAL_REMOVE_LIMIT,
            heartbeat: self.s.health_limit,
        };
        let path = self.log_path();
        Rehearsal::new(
            live,
            self.j.id,
            &self.j.prev,
            &self.j.sha,
            herdr,
            self.s.env.clone(),
        )
        .run(limits, &|line| log_to(&path, line))
        .await
    }

    /// End a deploy whose rehearsal failed, and say how to install the release all the same.
    async fn block(&mut self, failure: Failure) -> Result<()> {
        let why = format!(
            "the rehearsal failed at `{}`: {}",
            failure.step, failure.reason
        );
        let home = &self.s.home;
        let default = std::env::var_os("HOME")
            .is_some_and(|user| Path::new(&user).join(".local/share/bureau42") == *home);
        let set_home = if default {
            String::new()
        } else {
            format!("B42_HOME={} ", shell_word(home))
        };
        let program = shell_word(&release::dir(home, &self.j.prev).join("b42"));
        let body = format!(
            "{why}\n\nTo install {} by hand, which skips the rehearsal:\n\n\
             {set_home}{program} install {}\n\n{}\n\n{} runs. Log: {}",
            short(&self.j.sha),
            self.j.sha,
            failure.last_lines,
            short(&self.j.prev),
            self.log_path().display()
        );
        self.end_failed(&why, Some(body)).await
    }

    /// Everything between the rehearsal and the switch. An error here leaves what runs
    /// untouched.
    async fn prepare(&mut self) -> Result<()> {
        self.save(State::Waiting).await?;
        hold::set(&self.pool().await?, &self.j.sha).await?;
        self.wait_idle().await?;
        self.save(State::Backup).await?;
        let db = self.database();
        let trial = format!("{db}_try");
        self.dump(&db).await?;
        self.target().restore(&trial).await?;
        self.save(State::Trial).await?;
        let copy = self.options().database(&trial);
        self.j.versions = versions(&copy).await?;
        self.target()
            .b42(
                &release::dir(&self.s.home, &self.j.sha),
                &["migrate", "--database", &trial],
            )
            .await
            .context("the migrations fail on a copy of the database")?;
        self.j.migrates = versions(&copy).await? != self.j.versions;
        self.target().drop_database(&trial).await?;
        Ok(())
    }

    async fn build(&self) -> Result<()> {
        let (home, sha) = (&self.s.home, &self.j.sha);
        if release::installed(home, sha) {
            return Ok(());
        }
        let (src, target) = (home.join("build/src"), home.join("build/target"));
        for args in [
            &["checkout", "--quiet", "--force", "--detach", sha.as_str()][..],
            &["clean", "--quiet", "-fdx"],
        ] {
            self.run(Command::new("git").args(args).current_dir(&src))
                .await?;
        }
        let mut cargo = Command::new(&self.s.cargo);
        cargo
            .args(["build", "--release", "--locked", "-p", "b42", "-p", "b42d"])
            .current_dir(&src)
            .env("CARGO_TARGET_DIR", &target);
        // A toolchain's own cargo finds its rustc next to itself.
        if let Some(bin) = Path::new(&self.s.cargo)
            .parent()
            .filter(|p| p.is_absolute())
        {
            let path = std::env::var("PATH").unwrap_or_default();
            cargo.env("PATH", format!("{}:{path}", bin.display()));
        }
        self.run(&mut cargo).await.context("the build failed")?;
        release::install(home, sha, &target.join("release"))
    }

    /// Wait until no step runs, no lane still has to save a step's result, and no queue entry is
    /// in flight. A daemon that has not been seen for two minutes runs nothing (ASSUMPTION):
    /// what its rows say is stale. A look that gets no connection in time is taken again, until
    /// the wait limit (#423).
    async fn wait_idle(&self) -> Result<()> {
        let pool = self.pool().await?;
        let start = Instant::now();
        loop {
            match self.busy(&pool).await {
                Ok(None) => return Ok(()),
                Ok(Some(busy)) => anyhow::ensure!(
                    start.elapsed() < self.s.wait_limit,
                    "still {busy} after {} min",
                    self.s.wait_limit.as_secs() / 60
                ),
                Err(e)
                    if matches!(e.downcast_ref(), Some(sqlx::Error::PoolTimedOut))
                        && start.elapsed() < self.s.wait_limit =>
                {
                    self.log(&format!("still waiting: {e:#}"));
                }
                Err(e) => return Err(e),
            }
            tokio::time::sleep(self.s.poll).await;
        }
    }

    /// What [`Self::wait_idle`] still waits for, if anything.
    async fn busy(&self, pool: &PgPool) -> Result<Option<String>> {
        let (running, merging): (i64, i64) = sqlx::query_as(
            "select (select count(*) from step_runs where status = 'running'), \
             (select count(*) from queue_entries where state in ('updating', 'checking'))",
        )
        .fetch_one(pool)
        .await?;
        // A run that ended is not done with until its lane has saved the result. A lane
        // marks itself before its run, and so before the hold refuses new ones.
        let unsaved = b42_store::unsaved::any(pool).await?;
        if running == 0 && merging == 0 && !unsaved {
            return Ok(None);
        }
        let beat = b42_store::heartbeat::read(pool).await?;
        if beat.is_none_or(|b| b.age_secs > 120.0) {
            self.log("the daemon does not run: not waiting for its steps");
            return Ok(None);
        }
        Ok(Some(format!(
            "{running} steps running, {merging} queue entries in flight{}",
            if unsaved {
                " and a step's result not saved"
            } else {
                ""
            }
        )))
    }

    pub(crate) async fn dump(&mut self, db: &str) -> Result<()> {
        let dir = self.s.home.join("backups");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}-{}.dump", self.j.id, short(&self.j.prev)));
        let mut live = self.target();
        live.dump = path.clone();
        live.dump(db).await?;
        self.log(&format!("backup: {}", path.display()));
        self.j.dump = path;
        Ok(())
    }

    /// Stop the daemon and its herdr with the old build's `b42`, and wait until it is gone.
    pub(crate) async fn stop(&self) -> Result<()> {
        let old = release::dir(&self.s.home, &self.j.prev);
        self.target().stop(&old).await
    }

    /// Start what `current` points at and wait for a heartbeat of `sha`.
    pub(crate) async fn start(&self, sha: &str) -> Result<()> {
        let live = self.target();
        let since = live.now().await?;
        live.start(&release::current(&self.s.home)).await?;
        live.await_beat(sha, &since, self.s.health_limit, self.s.poll)
            .await
    }

    /// Switch to the new build and check it; go back when it is not healthy. Safe to repeat.
    pub(crate) async fn go_live(&mut self) -> Result<()> {
        // A run that died after the check left a healthy new build: leave it running.
        let switched = release::current_sha(&self.s.home).as_ref() == Some(&self.j.sha);
        let healthy = if switched && self.beats_now().await? {
            Ok(())
        } else {
            self.switch_over().await
        };
        self.finish(healthy).await
    }

    /// Whether the new build beats now, not only did before.
    pub(crate) async fn beats_now(&self) -> Result<bool> {
        let limit = self.s.health_limit.min(PASS_EVERY * 3);
        let live = self.target();
        let since = live.now().await?;
        let beat = live.await_beat(&self.j.sha, &since, limit, self.s.poll);
        Ok(beat.await.is_ok())
    }

    /// Stop, move `current` to the new build, start it and wait for its heartbeat.
    pub(crate) async fn switch_over(&mut self) -> Result<()> {
        self.save(State::Switching).await?;
        self.stop().await?;
        release::switch(&self.s.home, &self.j.sha)?;
        self.save(State::Checking).await?;
        self.start(&self.j.sha.clone()).await
    }

    /// Releases to keep: `shas` and the spare one, each once.
    fn kept<'b>(&'b self, shas: &[&'b str]) -> Vec<&'b str> {
        let mut keep: Vec<&str> = shas.to_vec();
        keep.extend(self.spare.as_deref());
        keep.sort_unstable();
        keep.dedup();
        keep
    }

    /// Done when the new build is healthy, else back to the old one.
    pub(crate) async fn finish(&mut self, healthy: Result<()>) -> Result<()> {
        match healthy {
            Ok(()) => {
                hold::lift(&self.pool().await?).await?;
                self.save(State::Done).await?;
                release::prune(&self.s.home, &self.kept(&[&self.j.sha, &self.j.prev]))?;
                if let Err(e) = prune_dumps(&self.s.home.join("backups")) {
                    self.log(&format!("old dumps were not removed: {e:#}"));
                }
                Ok(())
            }
            Err(e) => {
                self.j.reason = format!("{e:#}");
                self.log(&format!("unhealthy: {}", self.j.reason));
                let daemon = tail(&self.s.home.join("daemon.log"), 15);
                self.log(&format!("the daemon's last errors:\n{daemon}"));
                self.roll_back().await
            }
        }
    }

    /// Back to the old build, and to the dump if a migration ran. Safe to repeat; while the old
    /// build does not come up the state and the hold stay.
    pub(crate) async fn roll_back(&mut self) -> Result<()> {
        self.save(State::RollingBack).await?;
        let back = async {
            self.stop().await?;
            release::switch(&self.s.home, &self.j.prev)?;
            // An empty `dump`: the database is back already. A rollback that resumes after the
            // start failed must not restore over work done since.
            if !self.j.dump.as_os_str().is_empty() {
                self.restore_live().await?;
                self.j.dump = PathBuf::new();
                self.save(State::RollingBack).await?;
            }
            self.start(&self.j.prev.clone()).await
        };
        if let Err(e) = back.await {
            let why = format!("the rollback failed too: {e:#}");
            self.log(&why);
            let ways_out = format!(
                "fix the cause and run `b42 deploy {}` again to retry the rollback, or, once \
                 the old build {} runs by other means, `b42 deploy --abandon`",
                short(&self.j.sha),
                short(&self.j.prev)
            );
            self.raise(&format!("{}; {why}\n\n{ways_out}", self.j.reason))
                .await;
            bail!("{why}; {ways_out}");
        }
        hold::lift(&self.pool().await?).await?;
        self.raise(&self.j.reason.clone()).await;
        self.save(State::RolledBack).await?;
        release::prune(&self.s.home, &self.kept(&[&self.j.prev]))?;
        Ok(())
    }

    /// Put the dump back if the live database's migrations changed. The dump is restored next
    /// to it and the two are renamed, so that nothing is lost: the broken one stays as
    /// `<db>_failed` until the next rollback. The pause goes from that one into the restored one
    /// before it takes the live name; a failed copy requires a replacement pause before the rename.
    async fn restore_live(&mut self) -> Result<()> {
        let db = self.database();
        let (restore, failed) = (format!("{db}_restore"), format!("{db}_failed"));
        let live = self.target();
        // The admin connection is to `template1`, and no database can be created from that while
        // somebody is connected to it: none stays open while the backup restores.
        let mut admin = live.connect_admin().await?;
        let exists: bool =
            sqlx::query_scalar("select exists (select 1 from pg_database where datname = $1)")
                .bind(&db)
                .fetch_one(&mut admin)
                .await?;
        admin.close().await?;
        if exists {
            let now = versions(&self.options()).await;
            if now.is_ok_and(|v| v == self.j.versions) {
                return Ok(());
            }
            self.log("a migration ran: restoring the backup");
            live.restore(&restore).await?;
            live.drop_database(&failed).await?;
        }
        let mut admin = live.connect_admin().await?;
        if exists {
            sqlx::query(
                "select pg_terminate_backend(pid) from pg_stat_activity \
                 where datname = $1 and pid <> pg_backend_pid()",
            )
            .bind(&db)
            .execute(&mut admin)
            .await?;
            sqlx::query(&format!("alter database \"{db}\" rename to \"{failed}\""))
                .execute(&mut admin)
                .await?;
        }
        // Without a live database an earlier run died between the two renames.
        let kept: bool =
            sqlx::query_scalar("select exists (select 1 from pg_database where datname = $1)")
                .bind(&failed)
                .fetch_one(&mut admin)
                .await?;
        if kept && let Err(e) = self.carry_pause(&failed, &restore).await {
            let note = "the pause could not be carried over by the rollback; check and resume";
            let mut conn = PgConnection::connect_with(&self.options().database(&restore)).await?;
            let mut tx = conn.begin().await?;
            sqlx::query("update pauses set resumed_at = now(), resumed_by = 'b42 deploy', resumed_via = 'cli' where resumed_at is null")
                .execute(&mut *tx).await?;
            sqlx::query("insert into pauses (paused_at, paused_by, paused_via, note) values (now(), 'b42 deploy', 'cli', $1)")
                .bind(note).execute(&mut *tx).await
                .with_context(|| format!("could not write a replacement pause after copy failed: {e:#}"))?;
            tx.commit().await?;
            conn.close().await?;
            let why = format!("{note}. A replacement pause is active. Original in {failed}: {e:#}");
            self.log(&why);
            // Into the Inbox item of the rollback.
            self.j.reason = format!("{}; {why}", self.j.reason);
        }
        sqlx::query(&format!("alter database \"{restore}\" rename to \"{db}\""))
            .execute(&mut admin)
            .await?;
        Ok(())
    }

    /// The pauses of the database `from` into the database `to`. Both connections are closed,
    /// so that `to` can be renamed.
    async fn carry_pause(&self, from: &str, to: &str) -> Result<()> {
        let mut from = PgConnection::connect_with(&self.options().database(from)).await?;
        let mut to = PgConnection::connect_with(&self.options().database(to)).await?;
        let carried = b42_store::pause::carry_over(&mut from, &mut to).await;
        from.close().await?;
        to.close().await?;
        carried
    }

    /// Give up before the switch: nothing that runs was touched.
    pub(crate) async fn give_up(&mut self, reason: &str, tell: bool) -> Result<()> {
        let body = tell.then(|| self.exception_body(reason));
        self.end_failed(reason, body).await
    }

    /// [`Deploy::give_up`], with `body` as the text of its Inbox item, if it has one.
    async fn end_failed(&mut self, reason: &str, body: Option<String>) -> Result<()> {
        self.j.reason = reason.to_owned();
        self.log(&format!("given up: {reason}"));
        let trial = format!("{}_try", self.database());
        if let Err(e) = self.target().drop_database(&trial).await {
            self.log(&format!("{trial} was not dropped: {e:#}"));
        }
        hold::lift(&self.pool().await?).await?;
        if let Some(body) = body {
            self.add_exception(body).await;
        }
        self.save(State::Failed).await
    }

    fn exception_body(&self, reason: &str) -> String {
        format!(
            "{reason}\n\n{} runs. Log: {}\n\n{}",
            short(&release::current_sha(&self.s.home).unwrap_or_default()),
            self.log_path().display(),
            tail(&self.log_path(), 30)
        )
    }

    /// The Inbox exception of a deploy that did not end well. Best effort, once.
    pub(crate) async fn raise(&self, reason: &str) {
        self.add_exception(self.exception_body(reason)).await;
    }

    async fn add_exception(&self, body: String) {
        let what = if self.by_hand { "Install" } else { "Deploy" };
        let title = format!("{what} of {} failed", short(&self.j.sha));
        let item = NewItem {
            kind: "exception".into(),
            subject: "deploy".into(),
            body,
            title: title.clone(),
            options: vec!["ok".into()],
        };
        let added = async {
            let pool = self.pool().await?;
            let open: bool = sqlx::query_scalar(
                "select exists (select 1 from inbox_items where title = $1 and answer is null)",
            )
            .bind(&title)
            .fetch_one(&pool)
            .await?;
            if !open {
                inbox::add(&pool, &item).await?;
                self.notifier.notify("deploy needs you", &title);
            }
            anyhow::Ok(())
        };
        if let Err(e) = added.await {
            self.log(&format!("no Inbox item: {e:#}"));
        }
    }
}

/// Keep the last [`KEEP_DUMPS`] dumps; their names start with the deploy's time.
fn prune_dumps(dir: &Path) -> Result<()> {
    let mut dumps: Vec<PathBuf> = std::fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "dump"))
        .collect();
    dumps.sort();
    for old in &dumps[..dumps.len().saturating_sub(KEEP_DUMPS)] {
        std::fs::remove_file(old)?;
    }
    Ok(())
}

/// The migrations a database has, as one string.
pub(crate) async fn versions(options: &PgConnectOptions) -> Result<String> {
    let mut c = PgConnection::connect_with(options).await?;
    sqlx::query_scalar(
        "select coalesce(string_agg(version::text, ',' order by version), '') \
         from _sqlx_migrations where success",
    )
    .fetch_one(&mut c)
    .await
    .map_err(|e| anyhow!(e))
}
