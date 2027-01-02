//! `b42 bug start` on a dropped bug (#456, SYS-111): record it in the lane again, so that it
//! can be chosen. It keeps its branch and its red and green commits.

use anyhow::{Context, Result, bail, ensure};
use b42_bug::store::{self, Bug, State};
use b42_gh::Gh;
use sqlx::PgPool;

/// Put the dropped bug with issue number `issue` back into the lane. Does nothing when the
/// number names no one bug or that bug is not dropped: the choice says what is wrong then.
pub async fn dropped_bug(pool: &PgPool, issue: i32, repo: Option<&str>) -> Result<()> {
    let found: Vec<(i64, String, bool)> = sqlx::query_as(
        "select b.id, r.github, \
                exists (select 1 from step_runs s where s.bug_id = b.id and s.status = 'running') \
         from bugs b join repos r on r.id = b.repo_id \
         where b.issue_number = $1 and ($2::text is null or r.name = $2)",
    )
    .bind(issue)
    .bind(repo)
    .fetch_all(pool)
    .await
    .context("cannot read the bugs")?;
    let [(id, github, running)] = found.as_slice() else {
        return Ok(());
    };
    let mut bug = store::get(pool, *id)
        .await?
        .with_context(|| format!("no bug {id}"))?;
    if !bug.dropped() {
        return Ok(());
    }
    ensure!(!running, "a step of bug #{issue} is running");

    let gh = Gh::default();
    // The lane drops a bug whose issue is closed on its next tick.
    if closed(&gh, &format!("repos/{github}/issues/{issue}")).await {
        bail!("bug #{issue} is dropped and its issue is closed: reopen issue #{issue} first");
    }
    // A merged or closed pull request cannot be queued again: the lane opens a new one.
    if let Some(pr) = bug.pr_number
        && (bug.merge_sha.is_some() || closed(&gh, &format!("repos/{github}/pulls/{pr}")).await)
    {
        bug.pr_number = None;
    }

    // The input of a step must be new (SYS-9), also when the bug is dropped a second time.
    let now: String = sqlx::query_scalar("select now()::text")
        .fetch_one(pool)
        .await
        .context("cannot read the time")?;
    bug.input = Some(format!(
        "The owner started this bug again at {now}, after it was dropped. Its branch may \
         already hold work of an earlier run."
    ));
    bug.set_state(resume_state(&bug));
    bug.detail = String::new();
    bug.resume_state = None;
    bug.inbox_item_id = None;
    bug.queue_entry_id = None;
    bug.merge_sha = None;
    bug.retries = 0;
    bug.queue_retries = 0;

    // The drop closed the open questions (SYS-144). Nobody answered them, and left in place
    // they would hold the bug for ever.
    sqlx::query(
        "delete from questions q using inbox_items i \
         where i.id = q.inbox_item_id and q.bug_id = $1 and i.answer = 'cleared'",
    )
    .bind(bug.id)
    .execute(pool)
    .await
    .context("cannot forget the closed questions")?;
    store::save(pool, &bug).await
}

/// The furthest state that the bug's commits still carry and `bug start` takes.
fn resume_state(bug: &Bug) -> State {
    let red_proven = bug.red_ci_url.is_some() || bug.green_sha.is_some();
    match (&bug.red_sha, red_proven) {
        (Some(_), true) => State::Red,
        (Some(_), false) => State::Reproducing,
        (None, _) => State::Recorded,
    }
}

/// Whether GitHub says that the issue or pull request at `path` is closed. One that cannot be
/// read counts as open, and that is said: the lane reads it again before it does any work.
async fn closed(gh: &Gh, path: &str) -> bool {
    match gh.api("GET", path, &[]).await {
        Ok(v) => v["state"] == "closed",
        Err(e) => {
            eprintln!("b42: cannot tell whether {path} is closed: {e}");
            false
        }
    }
}
