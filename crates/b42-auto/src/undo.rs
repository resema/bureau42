//! Carrying out an undo (F179 story `undo-core`).

use crate::classify::Thing;
use anyhow::Result;
use sqlx::PgPool;
use std::future::Future;

pub struct MergedPull {
    pub number: i32,
    pub sha: String,
}

pub enum Revert {
    Opened(i32),
    Conflict(String),
    AppliedMigration(String),
}

pub trait Reverter: Send + Sync {
    fn revert(
        &self,
        decision: i64,
        merged: &[MergedPull],
    ) -> impl Future<Output = Result<Revert>> + Send;
}

pub trait Containers: Send + Sync {
    fn remove(&self, container: &str) -> impl Future<Output = Result<()>> + Send;
}

#[derive(Default)]
pub struct Work {
    pub queue_entry: Option<i64>,
    pub items: Vec<i64>,
    pub container: Option<String>,
    pub merged: Vec<MergedPull>,
}

pub async fn open(db: &PgPool, thing: &Thing) -> Result<Option<i64>> {
    open_for(db, &crate::decide::thing_text(thing)).await
}

/// Did the owner ever undo a decision about `thing`? Every period and every state of the undo
/// counts: what bureau42 answered about it once and was undone is the owner's (SYS-98).
pub(crate) async fn undone<'e>(db: impl sqlx::PgExecutor<'e>, thing: &str) -> Result<bool> {
    Ok(sqlx::query_scalar(
        "select exists (select 1 from auto_undos u
         join auto_decisions d on d.number = u.decision where d.thing = $1)",
    )
    .bind(thing)
    .fetch_one(db)
    .await?)
}

pub(crate) async fn open_for<'e>(
    db: impl sqlx::PgExecutor<'e>,
    thing: &str,
) -> Result<Option<i64>> {
    Ok(sqlx::query_scalar(
        "select u.decision from auto_undos u join auto_decisions d on d.number = u.decision
         where d.thing = $1 and u.state in ('requested', 'reverting')
         order by u.decision limit 1",
    )
    .bind(thing)
    .fetch_optional(db)
    .await?)
}

async fn stop(db: &PgPool, repo: i64, decision: i64, work: &Work) -> Result<()> {
    let mut tx = db.begin().await?;
    let reason = format!("stopped by undo of decision {decision}");
    sqlx::query(
        "update queue_entries set state = 'cancelled', detail = $3, updated_at = now()
         where id = $1 and repo_id = $2 and state in ('queued','updating','checking')",
    )
    .bind(work.queue_entry)
    .bind(repo)
    .bind(&reason)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "update inbox_items set options = array_append(options, 'cancelled'),
             answer = 'cancelled', answered_at = now(), answered_by = 'bureau42', note = $4
         where answer is null and (id = any($1) or id = (
             select ask_item_id from queue_entries where id = $2 and repo_id = $3))",
    )
    .bind(&work.items)
    .bind(work.queue_entry)
    .bind(repo)
    .bind(reason)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Tick a request. Stop is committed before the port runs. Serialize publication
/// and the terminal result on the request row, including the Inbox exception.
pub async fn carry(
    db: &PgPool,
    repo: i64,
    decision: i64,
    work: &Work,
    containers: &impl Containers,
    reverter: &impl Reverter,
) -> Result<()> {
    let mut tx = db.begin().await?;
    let request: Option<Option<i64>> = sqlx::query_scalar(
        "select revert_pr from auto_undos where decision = $1
         and state in ('requested','reverting') for update",
    )
    .bind(decision)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(pr) = request else {
        return Ok(());
    };
    let branch = format!("undo/{decision}");
    let failure = if let Some(pr) = pr {
        let (state, detail): (String, String) = sqlx::query_as(
            "select state, detail from queue_entries
             where repo_id = $1 and pr_number = $2 and branch = $3 order by id desc limit 1",
        )
        .bind(repo)
        .bind(i32::try_from(pr)?)
        .bind(&branch)
        .fetch_one(&mut *tx)
        .await?;
        match state.as_str() {
            "merged" => None,
            "failed" | "cancelled" => Some(format!("Revert #{pr} {state}: {detail}")),
            _ => return Ok(()),
        }
    } else {
        stop(db, repo, decision, work).await?;
        if let Some(name) = &work.container {
            containers.remove(name).await?;
        }
        if work.merged.is_empty() {
            None
        } else {
            match reverter.revert(decision, &work.merged).await? {
                Revert::Opened(pr) => {
                    sqlx::query(
                        "insert into queue_entries (repo_id, pr_number, branch, state)
                         values ($1, $2, $3, 'queued')",
                    )
                    .bind(repo)
                    .bind(pr)
                    .bind(branch)
                    .execute(&mut *tx)
                    .await?;
                    sqlx::query(
                        "update auto_undos set state = 'reverting', revert_pr = $2 where decision = $1",
                    )
                    .bind(decision)
                    .bind(i64::from(pr))
                    .execute(&mut *tx)
                    .await?;
                    tx.commit().await?;
                    return Ok(());
                }
                Revert::Conflict(why) | Revert::AppliedMigration(why) => Some(why),
            }
        }
    };
    if let Some(reason) = &failure {
        sqlx::query(
            "insert into inbox_items (repo_id, kind, subject, title, body, options)
             values ($1, 'exception', $2, 'Undo needs manual completion', $3, array['acknowledge'])",
        )
        .bind(repo)
        .bind(format!("Undo decision {decision}"))
        .bind(b42_inbox::store::cut_body(reason))
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("update auto_undos set state = $2, failure = $3 where decision = $1")
        .bind(decision)
        .bind(if failure.is_some() { "failed" } else { "done" })
        .bind(failure)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}
