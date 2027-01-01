//! The pause of the owner (arc42 05 "Pause and resume").

use crate::{heartbeat, hold};
use anyhow::Result;
use sqlx::{Connection, PgConnection, PgExecutor, PgPool};

/// The columns of a [`Pause`]; `$1` is the host's time zone.
const COLUMNS: &str = "to_char(paused_at at time zone \
     coalesce((select name from pg_timezone_names where name = $1), 'UTC'), \
     'YYYY-MM-DD HH24:MI') as since, paused_by as by, paused_via as via, note";

/// One pause.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Pause {
    /// When it began, `YYYY-MM-DD HH:MM` in the host's time zone.
    pub since: String,
    /// The login name of who paused.
    pub by: String,
    /// From where: `cli` or `board`.
    pub via: String,
    /// The note, if one was given.
    pub note: Option<String>,
}

impl Pause {
    /// The note, or `no note`.
    pub fn reason(&self) -> &str {
        self.note.as_deref().unwrap_or("no note")
    }

    /// `bureau42 is paused since <time>: <note>`.
    pub fn text(&self) -> String {
        format!("bureau42 is paused since {}: {}", self.since, self.reason())
    }
}

/// The note as stored: without control characters, trimmed, never empty.
fn clean(note: &str) -> Option<String> {
    let kept: String = note.chars().filter(|c| !c.is_control()).collect();
    Some(kept.trim().to_owned()).filter(|n| !n.is_empty())
}

/// The open pause.
pub async fn current<'e>(db: impl PgExecutor<'e>) -> Result<Option<Pause>> {
    Ok(sqlx::query_as(&format!(
        "select {COLUMNS} from pauses where resumed_at is null"
    ))
    .bind(heartbeat::local_zone())
    .fetch_optional(db)
    .await?)
}

/// Pause, or with a pause open replace its note if one is given.
pub async fn pause(pool: &PgPool, who: &str, via: &str, note: Option<&str>) -> Result<Pause> {
    let mut tx = pool.begin().await?;
    hold::lock(&mut tx).await?;
    // The clock, not `now()`: the pause begins when the lock is held.
    let paused = sqlx::query_as(&format!(
        "insert into pauses (paused_at, paused_by, paused_via, note) \
         values (clock_timestamp(), $2, $3, $4) \
         on conflict ((true)) where resumed_at is null \
         do update set note = coalesce(excluded.note, pauses.note) \
         returning {COLUMNS}"
    ))
    .bind(heartbeat::local_zone())
    .bind(who)
    .bind(via)
    .bind(note.and_then(clean))
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(paused)
}

/// The columns of `pauses` on the `search_path` of `db`; none without the table.
async fn table_columns(db: &mut PgConnection) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "select attname::text from pg_attribute \
         where attrelid = to_regclass('pauses') and attnum > 0 and not attisdropped \
         order by attnum",
    )
    .fetch_all(db)
    .await?)
}

/// The name of the sequence of `pauses.id`.
async fn id_sequence(db: &mut PgConnection) -> Result<String> {
    Ok(
        sqlx::query_scalar("select pg_get_serial_sequence('pauses', 'id')")
            .fetch_one(db)
            .await?,
    )
}

/// Replace the pauses of `to` with those of `from` (arc42 06 "A deploy during a pause"), in the
/// columns both have, and set the sequence of `id` as in `from`. Without the table on either
/// side it does nothing.
pub async fn carry_over(from: &mut PgConnection, to: &mut PgConnection) -> Result<()> {
    let there = table_columns(from).await?;
    let columns = table_columns(to)
        .await?
        .into_iter()
        .filter(|c| there.contains(c))
        .map(|c| format!("\"{c}\""))
        .collect::<Vec<_>>()
        .join(", ");
    // Also when a side has no table: it has no columns.
    if columns.is_empty() {
        return Ok(());
    }
    let rows: String = sqlx::query_scalar("select coalesce(json_agg(p), '[]')::text from pauses p")
        .fetch_one(&mut *from)
        .await?;
    let sequence = id_sequence(from).await?;
    let (last, called): (i64, bool) =
        sqlx::query_as(&format!("select last_value, is_called from {sequence}"))
            .fetch_one(&mut *from)
            .await?;

    let mut tx = to.begin().await?;
    sqlx::query("delete from pauses").execute(&mut *tx).await?;
    sqlx::query(&format!(
        "insert into pauses ({columns}) \
         select {columns} from json_populate_recordset(null::pauses, $1::json)"
    ))
    .bind(rows)
    .execute(&mut *tx)
    .await?;
    let sequence = id_sequence(&mut tx).await?;
    sqlx::query("select setval($1::regclass, $2, $3)")
        .bind(sequence)
        .bind(last)
        .bind(called)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// End the open pause and give it; `None` when not paused.
pub async fn resume(pool: &PgPool, who: &str, via: &str) -> Result<Option<Pause>> {
    let mut tx = pool.begin().await?;
    hold::lock(&mut tx).await?;
    let ended = sqlx::query_as(&format!(
        "update pauses set resumed_at = clock_timestamp(), resumed_by = $2, resumed_via = $3 \
         where resumed_at is null returning {COLUMNS}"
    ))
    .bind(heartbeat::local_zone())
    .bind(who)
    .bind(via)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(ended)
}
