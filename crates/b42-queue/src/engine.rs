//! The queue runner: one per repository, oldest entry first.

use crate::cmd::ExitError;
use crate::forge::*;
use crate::migrations;
use crate::protect;
use anyhow::Result;
use b42_bug::ci_outage;
use b42_bug::policy::Policy;
use b42_inbox::store::{self, NewItem};
use sqlx::{Connection, PgPool};
use std::collections::BTreeSet;
use std::time::Duration;
use tokio::time::{Instant, sleep};

/// Renumberings of one entry in one run: more means something else is wrong.
const MAX_RENUMBERINGS: u32 = 2;

/// Advisory lock per repository: the first key is a hash of the schema (so
/// two databases or test schemas on one server do not share locks), the second
/// is the repo id.
const LOCK_KEY: &str = "hashtext(current_schema() || ':queue'), $1";

/// An SQL condition that is true while a run holds the repository whose id is
/// the column `repo_id`: the lock of [`LOCK_KEY`] as `pg_locks` shows it.
pub fn run_holds(repo_id: &str) -> String {
    format!(
        "exists(select 1 from pg_locks l where l.locktype = 'advisory' and l.granted \
         and l.database = (select oid from pg_database where datname = current_database()) \
         and l.classid = hashtext(current_schema() || ':queue')::oid \
         and l.objid = {repo_id}::int::oid and l.objsubid = 2)"
    )
}

#[derive(Debug, Clone)]
pub struct RunOpts {
    /// Pause between two looks at the checks.
    pub poll: Duration,
    /// Give up on pending checks after this long.
    pub timeout: Duration,
}

impl Default for RunOpts {
    fn default() -> Self {
        RunOpts {
            poll: Duration::from_secs(15),
            timeout: Duration::from_secs(30 * 60),
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct RunReport {
    pub merged: u32,
    pub failed: u32,
    /// Entries that now wait for the owner (SYS-62).
    pub asked: u32,
}

enum Outcome {
    Merged(String),
    Failed(String),
    /// The entry stays `queued` until the owner answers its Inbox item.
    Asked,
    /// Skip this entry for the rest of this run (undo or missing CI).
    Deferred,
}

struct Repo {
    id: i64,
    name: String,
    github: String,
    default_branch: String,
}

/// Process the queue of repo `name` until it is empty (SYS-6). Errors with an
/// `ExitError` of code 5 when another run holds the repository.
pub async fn run_repo<F: QueueForge>(
    pool: &PgPool,
    forge: &F,
    name: &str,
    opts: &RunOpts,
) -> Result<RunReport> {
    let row: Option<(i64, String, String)> =
        sqlx::query_as("select id, github, default_branch from repos where name = $1")
            .bind(name)
            .fetch_optional(pool)
            .await?;
    let Some((repo_id, github, default_branch)) = row else {
        return Err(ExitError::new(2, format!("no repository named {name}")).into());
    };

    let mut lock = pool.acquire().await?;
    let got: bool = sqlx::query_scalar(&format!("select pg_try_advisory_lock({LOCK_KEY})"))
        .bind(repo_id as i32)
        .fetch_one(&mut *lock)
        .await?;
    if !got {
        return Err(ExitError::new(5, format!("a run is already running for {name}")).into());
    }
    // Out of the pool: a run waits for CI, and the pool is small (#423).
    let mut lock = lock.detach();
    let repo = Repo {
        id: repo_id,
        name: name.to_owned(),
        github,
        default_branch,
    };
    let result = run_locked(pool, forge, &repo, opts).await;
    // Unlock first, so that the lock is free when this returns. A connection that fails here
    // is closed or dropped, which releases the lock too.
    let _ = sqlx::query(&format!("select pg_advisory_unlock({LOCK_KEY})"))
        .bind(repo_id as i32)
        .execute(&mut lock)
        .await;
    let _ = lock.close().await;
    result
}

async fn run_locked<F: QueueForge>(
    pool: &PgPool,
    forge: &F,
    repo: &Repo,
    opts: &RunOpts,
) -> Result<RunReport> {
    recover(pool, forge, repo).await?;
    let mut report = RunReport::default();
    let mut deferred: Vec<i64> = Vec::new();
    loop {
        let next: Option<(i64, i32)> = sqlx::query_as(
            "select e.id, e.pr_number from queue_entries e
             left join inbox_items i on i.id = e.ask_item_id
             where e.repo_id = $1 and e.state = 'queued'
               and (e.ask_item_id is null or i.answer is not null)
               and e.id <> all($2)
             order by e.id limit 1",
        )
        .bind(repo.id)
        .bind(&deferred)
        .fetch_optional(pool)
        .await?;
        let Some((id, pr)) = next else {
            return Ok(report);
        };
        if blocked(pool, id).await? {
            deferred.push(id);
            continue;
        }
        if !claim(pool, id).await? {
            return Ok(report);
        }
        match process(pool, forge, repo, id, pr, opts).await? {
            Outcome::Merged(sha) => {
                sqlx::query(
                    "update queue_entries set state = 'merged', merged_sha = $2,
                     detail = '', updated_at = now() where id = $1",
                )
                .bind(id)
                .bind(sha)
                .execute(pool)
                .await?;
                report.merged += 1;
            }
            Outcome::Failed(detail) => {
                set_state(pool, id, "failed", &detail).await?;
                report.failed += 1;
            }
            Outcome::Asked => report.asked += 1,
            Outcome::Deferred => deferred.push(id),
        }
    }
}

/// Match the records that own this entry, including a question on its PR.
/// A revert has its own entry and can therefore proceed during the undo.
async fn blocked(pool: &PgPool, id: i64) -> Result<bool> {
    Ok(sqlx::query_scalar(
        "select e.state = 'cancelled' or exists (
           select 1 from auto_undos u join auto_decisions d on d.number = u.decision
           where u.state in ('requested','reverting') and d.thing in (
             select 'bug ' || id from bugs where queue_entry_id = e.id
             union all select 'feature ' || id from features where queue_entry_id = e.id
             union all select 'story ' || feature_id || '/' || story_id
                       from stories where queue_entry_id = e.id
             union all select 'acceptance ' || feature_id from accepts where queue_entry_id = e.id
             union all select 'question ' || repo_id || '#' || pr_number || ' ' || path || ' ' || q_id
                       from decision_items where repo_id = e.repo_id and pr_number = e.pr_number
           )
         ) from queue_entries e where e.id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await?)
}

async fn set_state(pool: &PgPool, id: i64, state: &str, detail: &str) -> Result<()> {
    sqlx::query(
        "update queue_entries set state = $2, detail = $3, updated_at = now() where id = $1 and state <> 'cancelled'",
    )
    .bind(id)
    .bind(state)
    .bind(detail)
    .execute(pool)
    .await?;
    Ok(())
}

/// Put the entry in flight; false while a deploy holds new merges (SYS-64) or the owner has
/// paused.
async fn claim(pool: &PgPool, id: i64) -> Result<bool> {
    let mut tx = pool.begin().await?;
    b42_store::hold::lock(&mut tx).await?;
    if b42_store::hold::held(&mut *tx).await?.is_some()
        || b42_store::pause::current(&mut *tx).await?.is_some()
    {
        return Ok(false);
    }
    sqlx::query("update queue_entries set state = 'updating', updated_at = now() where id = $1 and state = 'queued'")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(true)
}

/// SYS-14: an entry left in flight is merged if GitHub says so, else requeued.
async fn recover<F: QueueForge>(pool: &PgPool, forge: &F, repo: &Repo) -> Result<()> {
    let github = &repo.github;
    // A pull request merged or closed by hand while its entry waits for the owner.
    let waiting: Vec<(i64, i32)> = sqlx::query_as(
        "select e.id, e.pr_number from queue_entries e
         join inbox_items i on i.id = e.ask_item_id
         where e.repo_id = $1 and e.state = 'queued' and i.answer is null order by e.id",
    )
    .bind(repo.id)
    .fetch_all(pool)
    .await?;
    for (id, pr) in waiting {
        match forge.pr(github, pr).await?.state {
            PrState::Merged { sha } => {
                sqlx::query(
                    "update queue_entries set state = 'merged', merged_sha = $2,
                     detail = 'merged by hand', updated_at = now() where id = $1",
                )
                .bind(id)
                .bind(sha)
                .execute(pool)
                .await?;
            }
            PrState::Closed => set_state(pool, id, "failed", "pull request is closed").await?,
            PrState::Open => continue,
        }
        protect::withdraw(pool, id, "the pull request was merged or closed").await?;
    }
    let stuck: Vec<(i64, i32)> = sqlx::query_as(
        "select id, pr_number from queue_entries
         where repo_id = $1 and state in ('updating', 'checking') order by id",
    )
    .bind(repo.id)
    .fetch_all(pool)
    .await?;
    for (id, pr) in stuck {
        match forge.pr(github, pr).await?.state {
            PrState::Merged { sha } => {
                sqlx::query(
                    "update queue_entries set state = 'merged', merged_sha = $2,
                     detail = 'recovered: already merged', updated_at = now() where id = $1",
                )
                .bind(id)
                .bind(sha)
                .execute(pool)
                .await?;
            }
            _ => set_state(pool, id, "queued", "requeued after restart").await?,
        }
    }
    Ok(())
}

/// CI of `head` did not start (#182): ask for it again when due, and tell the owner once.
async fn no_ci<F: QueueForge>(
    pool: &PgPool,
    forge: &F,
    repo: &Repo,
    head: &str,
    n: &NotStarted,
) -> Result<()> {
    if ci_outage::waits(pool, repo.id, head).await?
        && let Err(e) = forge.restart_ci(&repo.github, head).await
    {
        eprintln!("b42: cannot run CI of {head} again: {e:#}");
    }
    if ci_outage::claim_tell(pool, repo.id).await? {
        let (subject, title, body) = ci_outage::item(&repo.github, &n.reason, &n.url);
        let item = NewItem {
            kind: "exception".into(),
            subject: subject.clone(),
            title: title.clone(),
            body,
            options: ci_outage::OPTIONS.iter().map(|o| o.to_string()).collect(),
        };
        if let Err(e) = store::add(pool, &item).await {
            ci_outage::untell(pool, repo.id).await?;
            return Err(e.into());
        }
        forge.asked(&subject, &title);
    }
    Ok(())
}

/// What a pull request that adds migrations is judged on again right before it is merged: main
/// may have taken one of its numbers while the queue waited for the checks (bug #265).
struct Landing {
    added: BTreeSet<String>,
    /// Main and the head as they were before the checks.
    main: Tree,
    at_head: Tree,
    /// The paths the pull request removes or renames away.
    removed: BTreeSet<String>,
    /// False when `removed` may lack some.
    complete: bool,
}

impl Landing {
    /// Whether merging onto `now`, main as it is now, gives a number twice.
    fn taken(&self, now: &Tree) -> bool {
        let mut merged = self.at_head.files.clone();
        merged.extend(
            now.files
                .iter()
                .filter(|(path, _)| !self.removed.contains(*path))
                // With a cut diff only what is surely new on main counts.
                .filter(|(path, _)| self.complete || !self.main.files.contains_key(*path))
                .map(|(path, blob)| (path.clone(), blob.clone())),
        );
        !migrations::plan(&self.added, &now.files, &merged).is_empty()
    }
}

/// Rename the migrations of `renames` on the pull request's branch, and every mention of
/// their file names in the other files the branch changes. Migrations keep their content.
#[allow(clippy::too_many_arguments)]
async fn renumber<F: QueueForge>(
    forge: &F,
    github: &str,
    pr: i32,
    info: &PrInfo,
    head: &str,
    main: &Tree,
    at_head: &Tree,
    renames: &[(String, String)],
) -> Result<CommitResult> {
    let mut changes = Vec::new();
    for (from, to) in renames {
        changes.push(FileChange::Rename {
            from: from.clone(),
            to: to.clone(),
            blob: at_head.files[from].clone(),
        });
    }
    for (path, blob) in &at_head.files {
        if main.files.get(path) == Some(blob) || migrations::is_migration(path) {
            continue;
        }
        // A file that is not text names nothing.
        let Ok(text) = String::from_utf8(forge.blob(github, blob).await?) else {
            continue;
        };
        if let Some(new) = migrations::rewrite(&text, renames) {
            changes.push(FileChange::Write {
                path: path.clone(),
                content: new.into_bytes(),
            });
        }
    }
    let message = format!(
        "Renumber migrations: {}",
        renames
            .iter()
            .map(|(from, to)| format!("{from} -> {to}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let info = PrInfo {
        head_sha: head.to_owned(),
        ..info.clone()
    };
    forge.commit(github, pr, &info, &message, &changes).await
}

async fn process<F: QueueForge>(
    pool: &PgPool,
    forge: &F,
    repo: &Repo,
    id: i64,
    pr: i32,
    opts: &RunOpts,
) -> Result<Outcome> {
    let github = &repo.github;
    let mut head_changes = 0;
    let mut renumberings = 0;
    'entry: loop {
        set_state(pool, id, "updating", "").await?;
        let info = forge.pr(github, pr).await?;
        match &info.state {
            PrState::Merged { sha } => return Ok(Outcome::Merged(sha.clone())),
            PrState::Closed => return Ok(Outcome::Failed("pull request is closed".into())),
            PrState::Open => {}
        }
        // Another repository's code: not updated, merged or closed (#183).
        if info.fork {
            return Ok(Outcome::Failed(
                "the pull request's head is in another repository".into(),
            ));
        }
        // The answer was no: nothing is touched, and a dropped pull request is closed.
        match protect::refusal(pool, id).await? {
            Some(protect::Refusal::SentBack { by, note }) => {
                return Ok(Outcome::Failed(format!("sent back by {by}: {note}")));
            }
            Some(protect::Refusal::Dropped { by }) => {
                forge.close(github, pr).await?;
                return Ok(Outcome::Failed(format!("dropped by {by}")));
            }
            None => {}
        }
        let head = match forge.update_branch(github, pr, &info).await? {
            UpdateResult::Conflict => return Ok(Outcome::Failed("conflict with main".into())),
            UpdateResult::Updated(h) | UpdateResult::UpToDate(h) => h,
        };

        // The policy is the default branch's, never the pull request's (SYS-62).
        let toml = forge
            .read_file(github, &repo.default_branch, "bureau42.toml")
            .await?;
        let policy = match Policy::from_toml(toml.as_deref()) {
            Ok(p) => p,
            Err(e) => return Ok(Outcome::Failed(format!("{e:#}"))),
        };
        let guarded = !policy.ask.is_empty() || !policy.never.is_empty();
        let mut protected = None;
        let mut landing = None;
        if info.base != repo.default_branch {
            if guarded {
                return Ok(Outcome::Failed(format!(
                    "the pull request targets {}, not {}",
                    info.base, repo.default_branch
                )));
            }
        } else {
            let diff = forge.diff(github, &repo.default_branch, &head).await?;
            // Only a diff that may bring a migration needs the two file lists (bug #173).
            let numbered = !diff.complete
                || diff
                    .files
                    .iter()
                    .any(|f| f.blob.is_some() && migrations::is_migration(&f.path));
            let mut trees = None;
            let mut added = BTreeSet::new();
            if numbered {
                let main = forge.tree(github, &repo.default_branch).await?;
                let at_head = forge.tree(github, &head).await?;
                if !main.complete || !at_head.complete {
                    return Ok(Outcome::Failed(
                        "cannot check migration numbers: GitHub cut the file list".into(),
                    ));
                }
                added = at_head
                    .files
                    .keys()
                    .filter(|p| !main.files.contains_key(*p) && migrations::is_migration(p))
                    // A renamed file is not a new one.
                    .filter(|p| {
                        !diff
                            .files
                            .iter()
                            .any(|f| f.previous.is_some() && f.path == **p)
                    })
                    .cloned()
                    .collect();
                trees = Some((main, at_head));
            }
            if guarded {
                protected = match protect::judge(&policy, &diff, &head, &added) {
                    Ok(p) => p,
                    Err(why) => return Ok(Outcome::Failed(why)),
                };
            }
            if let Some((main, at_head)) = trees {
                let renames = migrations::plan(&added, &main.files, &at_head.files);
                if !renames.is_empty() {
                    if renumberings == MAX_RENUMBERINGS {
                        return Ok(Outcome::Failed(
                            "the migration numbers are still taken after renumbering".into(),
                        ));
                    }
                    // Never a push to the default branch, whatever the branch is called.
                    if info.head_ref == repo.default_branch {
                        return Ok(Outcome::Failed(format!(
                            "cannot renumber migrations on a branch named {}",
                            info.head_ref
                        )));
                    }
                    let approved = match &protected {
                        Some(p) => protect::approved(pool, repo.id, pr, p).await?,
                        None => false,
                    };
                    let done =
                        renumber(forge, github, pr, &info, &head, &main, &at_head, &renames).await;
                    let new_head = match done {
                        Ok(CommitResult::Committed(h)) => h,
                        Ok(CommitResult::HeadChanged) if head_changes == 0 => {
                            head_changes += 1;
                            continue;
                        }
                        Ok(CommitResult::HeadChanged) => {
                            return Ok(Outcome::Failed(
                                "head changed again while renumbering migrations".into(),
                            ));
                        }
                        Err(e) => {
                            return Ok(Outcome::Failed(format!(
                                "cannot renumber migrations: {e:#}"
                            )));
                        }
                    };
                    renumberings += 1;
                    // Judged on the commit just made, so nobody else's change comes along.
                    if approved && let Some(old) = &protected {
                        let diff = forge.diff(github, &repo.default_branch, &new_head).await?;
                        for (from, to) in &renames {
                            added.remove(from);
                            added.insert(to.clone());
                        }
                        if let Ok(Some(new)) = protect::judge(&policy, &diff, &new_head, &added) {
                            protect::carry(pool, repo.id, pr, &old.fingerprint, &new.fingerprint)
                                .await?;
                        }
                    }
                    // The checks run on the result.
                    continue;
                }
                if !added.is_empty() {
                    let removed = diff
                        .files
                        .iter()
                        .filter_map(|f| match &f.blob {
                            None => Some(f.path.clone()),
                            Some(_) => f.previous.clone(),
                        })
                        .collect();
                    landing = Some(Landing {
                        added,
                        main,
                        at_head,
                        removed,
                        complete: diff.complete,
                    });
                }
            }
        }
        // Required checks hold for the branches the lanes push: only those run CI whatever
        // they change (SYS-63).
        let lane = ["bug/", "story/", "accept/", "undo/", "keep/"]
            .iter()
            .any(|p| info.head_ref.starts_with(p));
        let required: &[String] = if lane { &policy.checks } else { &[] };

        set_state(
            pool,
            id,
            "checking",
            &format!("waiting for checks on {head}"),
        )
        .await?;
        let deadline = Instant::now() + opts.timeout;
        loop {
            if blocked(pool, id).await? {
                set_state(pool, id, "queued", "waiting for undo").await?;
                return Ok(Outcome::Deferred);
            }
            match forge.checks(github, &head, required).await? {
                CheckStatus::Success => {
                    ci_outage::ran(pool, repo.id, &head).await?;
                    break;
                }
                CheckStatus::Failure(names) => {
                    // A newer push cancels the run of the old head (#329): start over with
                    // the new one. Before `not_started`: such a job may have run no step.
                    if forge.only_cancelled(github, &head).await?
                        && forge.pr(github, pr).await?.head_sha != head
                    {
                        continue 'entry;
                    }
                    if let Some(n) = forge.not_started(github, &head).await? {
                        no_ci(pool, forge, repo, &head, &n).await?;
                        let detail = format!("CI does not run: {}", n.reason);
                        set_state(pool, id, "queued", &detail).await?;
                        return Ok(Outcome::Deferred);
                    }
                    ci_outage::ran(pool, repo.id, &head).await?;
                    return Ok(Outcome::Failed(format!(
                        "checks failed: {}",
                        names.join(", ")
                    )));
                }
                CheckStatus::Pending if Instant::now() >= deadline => {
                    return Ok(Outcome::Failed(format!(
                        "timed out waiting for checks on {head}"
                    )));
                }
                CheckStatus::Pending => sleep(opts.poll).await,
            }
        }

        if let Some(p) = protected
            && !protect::approved(pool, repo.id, pr, &p).await?
        {
            let Some((subject, title)) =
                protect::ask(pool, repo.id, &repo.name, github, id, pr, &info, &p).await?
            else {
                return Ok(Outcome::Deferred);
            };
            forge.asked(&subject, &title);
            return Ok(Outcome::Asked);
        }

        // Main may have moved during the checks. A taken number starts over: the next round
        // merges main into the branch, renumbers and waits for the checks again.
        if let Some(landing) = &landing {
            let now = forge.tree(github, &repo.default_branch).await?;
            if !now.complete {
                return Ok(Outcome::Failed(
                    "cannot check migration numbers: GitHub cut the file list".into(),
                ));
            }
            if landing.taken(&now) {
                continue;
            }
        }

        if blocked(pool, id).await? {
            set_state(pool, id, "queued", "waiting for undo").await?;
            return Ok(Outcome::Deferred);
        }
        match forge.merge(github, pr, &head).await? {
            MergeResult::Merged(sha) => return Ok(Outcome::Merged(sha)),
            MergeResult::HeadChanged if head_changes == 0 => head_changes += 1,
            MergeResult::HeadChanged => {
                return Ok(Outcome::Failed("head changed again while merging".into()));
            }
        }
    }
}
