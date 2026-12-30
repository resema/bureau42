//! `b42 install <sha>` (SYS-137, ADR-0059): a built release installed by hand.
//!
//! It uses the journal of a deploy, marked `by_hand`, and its start, rollback and restore code.
//! While it stops the old release and backs up, the journal says `switching`.

use crate::deploy::{self, Deploy, Journal, Settings, State, WORKER_ENV, short};
use crate::{rehearsal, release};
use anyhow::{Context, Result, bail};
use b42_inbox::{HerdrNotifier, Notifier};
use b42_store::hold;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(clap::Args, Clone)]
pub struct InstallArgs {
    /// The commit of a built release: the name of its folder in `releases`
    pub sha: String,
}

/// `b42 install`: run the work in a session of its own, so that stopping the daemon and its
/// herdr does not stop it, and wait for it.
pub async fn command(args: InstallArgs) -> Result<i32> {
    if std::env::var_os(WORKER_ENV).is_some() {
        let settings = Settings::from_env()?;
        let state = install(&settings, &args.sha, &HerdrNotifier::from_env()).await?;
        return Ok(if state == State::Done { 0 } else { 1 });
    }
    let mut child = deploy::spawn_worker(false).context("cannot start the install")?;
    Ok(child.wait()?.code().unwrap_or(1))
}

/// Install the built release `sha`, after ending a deploy or install that died. Returns the
/// state the install ended in.
pub async fn install(s: &Settings, sha: &str, notifier: &dyn Notifier) -> Result<State> {
    let _lock = deploy::lock(&s.home)?;
    anyhow::ensure!(
        release::installed(&s.home, sha),
        "no release {} is built: {} has no `b42` and `b42d`",
        short(sha),
        release::dir(&s.home, sha).display()
    );
    let id = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64;
    let mut live = deploy::target_of(s);
    live.log = s.home.join(format!("deploys/{id}.log"));
    rehearsal::remove(&live).await?;

    if let Some((j, by_hand)) = deploy::read_journal(&s.home)?.filter(|(j, _)| !j.state.ended()) {
        let mut old = Deploy::new(s, notifier, j, by_hand);
        // Ending the dead one must not prune the release this install is for.
        old.spare = Some(sha.to_owned());
        old.log_stopped();
        if by_hand {
            old.finish_by_hand().await?;
        } else {
            old.end_before_install().await?;
        }
    }

    let prev = release::current_sha(&s.home).with_context(|| {
        format!(
            "no release is installed: {} is missing (README, Deploy)",
            release::current(&s.home).display()
        )
    })?;
    let j = Journal {
        id,
        sha: sha.to_owned(),
        prev,
        state: State::Switching,
        reason: String::new(),
        dump: PathBuf::new(),
        versions: String::new(),
        migrates: false,
    };
    let mut d = Deploy::new(s, notifier, j, true);
    d.install_from_stop().await?;
    Ok(d.j.state)
}

impl Deploy<'_> {
    /// Go on with an install that died (ADR-0059 "Crash points").
    pub(crate) async fn finish_by_hand(&mut self) -> Result<()> {
        let switched = release::current_sha(&self.s.home).as_ref() == Some(&self.j.sha);
        match self.j.state {
            // Without a backup in the journal `current` has not moved, also when `sha` is the
            // running commit.
            State::Switching if !switched || self.j.dump.as_os_str().is_empty() => {
                self.install_from_stop().await
            }
            State::RollingBack => self.roll_back().await,
            _ => self.go_live().await,
        }
    }

    /// End a dead deploy before an install (ADR-0059 "An unfinished deploy").
    async fn end_before_install(&mut self) -> Result<()> {
        let switched = release::current_sha(&self.s.home).as_ref() == Some(&self.j.sha);
        match self.j.state {
            State::Switching | State::Checking if switched && self.beats_now().await? => {
                self.finish(Ok(())).await
            }
            State::Switching if !switched => self.give_up("it was interrupted", false).await,
            State::Switching | State::Checking => {
                self.j.reason = "it was interrupted and its build does not beat".into();
                self.roll_back().await
            }
            State::RollingBack => self.roll_back().await,
            _ => self.give_up("it was interrupted", false).await,
        }
    }

    /// Hold, journal, stop, back up, switch and check. Safe to repeat while `current` is old.
    async fn install_from_stop(&mut self) -> Result<()> {
        hold::set(&self.pool().await?, &self.j.sha).await?;
        // A backup of a run that died is taken anew.
        self.j.dump = PathBuf::new();
        self.save(State::Switching).await?;
        match self.stop_and_back_up().await {
            Ok(()) => {
                let healthy = self.switch_over().await;
                self.finish(healthy).await
            }
            Err(e) => self.start_old(&format!("{e:#}")).await,
        }
    }

    /// Stop, then back up what the old release left, and restore the backup once.
    async fn stop_and_back_up(&mut self) -> Result<()> {
        self.stop().await?;
        self.j.versions = deploy::versions(&self.options()).await?;
        let db = self.database();
        let trial = format!("{db}_try");
        self.dump(&db).await?;
        self.target().restore(&trial).await?;
        self.target().drop_database(&trial).await
    }

    /// The backup failed: `current` has not moved. Start the old release and lift the hold;
    /// while it does not come up the hold and the journal stay.
    async fn start_old(&mut self, why: &str) -> Result<()> {
        let reason = format!("the backup failed: {why}");
        self.log(&reason);
        // The journal names no backup that was not restored.
        self.j.dump = PathBuf::new();
        if let Err(e) = self.start(&self.j.prev.clone()).await {
            let why = format!(
                "{reason}; the old release did not start either: {e:#}; fix the cause and run \
                 `b42 install {}` again",
                self.j.sha
            );
            self.raise(&why).await;
            bail!("{why}");
        }
        self.give_up(&reason, true).await
    }
}
