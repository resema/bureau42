//! `Queue` over the `queue_entries` table the merge queue works on.

use anyhow::{Context, Result};
use async_trait::async_trait;
use b42_bug::ports::*;
use sqlx::PgPool;

pub struct DbQueue {
    pool: PgPool,
}

impl DbQueue {
    pub fn new(pool: PgPool) -> DbQueue {
        DbQueue { pool }
    }
}

pub fn parse_state(s: &str) -> Result<QueueState> {
    Ok(match s {
        "queued" => QueueState::Queued,
        "updating" => QueueState::Updating,
        "checking" => QueueState::Checking,
        "merged" => QueueState::Merged,
        "failed" => QueueState::Failed,
        "cancelled" => QueueState::Cancelled,
        other => anyhow::bail!("unknown queue state {other:?}"),
    })
}

#[async_trait]
impl Queue for DbQueue {
    async fn enqueue(&self, repo: &RepoRef, pr: i32, branch: &str) -> Result<i64> {
        let id: Option<i64> = sqlx::query_scalar(
            "insert into queue_entries (repo_id, pr_number, branch, state)
             values ($1, $2, $3, 'queued')
             on conflict (repo_id, pr_number)
                 where state in ('queued', 'updating', 'checking') do nothing
             returning id",
        )
        .bind(repo.id)
        .bind(pr)
        .bind(branch)
        .fetch_optional(&self.pool)
        .await?;
        match id {
            Some(id) => Ok(id),
            // Already in the queue: that entry is the one to watch.
            None => Ok(sqlx::query_scalar(
                "select id from queue_entries where repo_id = $1 and pr_number = $2
                 and state in ('queued', 'updating', 'checking')",
            )
            .bind(repo.id)
            .bind(pr)
            .fetch_one(&self.pool)
            .await?),
        }
    }

    async fn entry(&self, id: i64) -> Result<QueueEntryState> {
        type Row = (String, String, Option<i64>, Option<String>, Option<String>);
        let (state, detail, item, answer, note): Row = sqlx::query_as(
            "select e.state, e.detail, i.id, i.answer, i.note from queue_entries e
             left join inbox_items i on i.id = e.ask_item_id where e.id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .with_context(|| format!("no queue entry {id}"))?;
        let state = parse_state(&state)?;
        // A failed entry whose item was refused is that refusal, not a failure.
        Ok(match (state, answer.as_deref()) {
            (QueueState::Failed, Some("send back")) => {
                let mut detail = note.unwrap_or_default();
                // The owner's note stands alone; bureau42's is named as its own (F179).
                if let Some(item) = item {
                    let by = b42_inbox::store::answered_by(&self.pool, item).await?;
                    if by.unconfirmed {
                        detail = format!("{}: {detail}", by.words);
                    }
                }
                QueueEntryState {
                    state: QueueState::SentBack,
                    detail,
                }
            }
            (QueueState::Failed, Some("drop")) => QueueEntryState {
                state: QueueState::Dropped,
                detail,
            },
            _ => QueueEntryState { state, detail },
        })
    }
}
