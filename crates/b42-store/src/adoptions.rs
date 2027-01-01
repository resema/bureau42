//! What `b42 adopt` took, and the "left alone" Inbox item of an issue (ADR-0065).
//!
//! Every function takes the caller's connection, so it can run in the caller's transaction.
//! The item and its "told" mark are those of #183: kind `exception`, subject `issue #<n>`.

use anyhow::Result;
use sqlx::{Connection, PgConnection};

/// The text of an issue the owner adopted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adoption {
    pub title: String,
    pub body: String,
    /// The newest change GitHub showed with this text, as `YYYY-MM-DDTHH:MM:SSZ`.
    pub changed_at: String,
}

/// Store the adoption of an issue; a second one replaces the first.
pub async fn save(
    conn: &mut PgConnection,
    repo_id: i64,
    issue: i32,
    adoption: &Adoption,
) -> Result<()> {
    sqlx::query(
        "insert into adoptions (repo_id, issue_number, title, body, changed_at) \
         values ($1, $2, $3, $4, $5::timestamptz) \
         on conflict (repo_id, issue_number) do update set title = excluded.title, \
         body = excluded.body, changed_at = excluded.changed_at, adopted_at = now()",
    )
    .bind(repo_id)
    .bind(issue)
    .bind(&adoption.title)
    .bind(&adoption.body)
    .bind(&adoption.changed_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// The adoption of an issue, if it was adopted.
pub async fn read(conn: &mut PgConnection, repo_id: i64, issue: i32) -> Result<Option<Adoption>> {
    let row: Option<(String, String, String)> = sqlx::query_as(
        "select title, body, \
         to_char(changed_at at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') \
         from adoptions where repo_id = $1 and issue_number = $2",
    )
    .bind(repo_id)
    .bind(issue)
    .fetch_optional(conn)
    .await?;
    Ok(row.map(|(title, body, changed_at)| Adoption {
        title,
        body,
        changed_at,
    }))
}

/// Give the recorded feature and bug of an issue the adopted title and body, unless their text
/// was taken for a step. Gives the kinds (`feature`, `bug`) that keep another, older text.
///
/// Each replacement and its condition are one statement: a lane that takes the text while this
/// runs holds the row, and the condition is judged again once it lets go.
pub async fn replace_untaken_text(
    conn: &mut PgConnection,
    repo_id: i64,
    issue: i32,
    adoption: &Adoption,
) -> Result<Vec<&'static str>> {
    let mut kept = Vec::new();
    for (kind, update, differs) in [
        (
            "feature",
            "update features set title = $3, body = $4, updated_at = now() \
             where repo_id = $1 and issue_number = $2 and state = 'idea' and started_at is null",
            "select exists (select 1 from features where repo_id = $1 and issue_number = $2 \
             and (title <> $3 or body <> $4))",
        ),
        (
            "bug",
            "update bugs set title = $3, body = $4, updated_at = now() \
             where repo_id = $1 and issue_number = $2 and state = 'recorded' \
             and text_taken_at is null",
            "select exists (select 1 from bugs where repo_id = $1 and issue_number = $2 \
             and (title <> $3 or body <> $4))",
        ),
    ] {
        sqlx::query(update)
            .bind(repo_id)
            .bind(issue)
            .bind(&adoption.title)
            .bind(&adoption.body)
            .execute(&mut *conn)
            .await?;
        let older: bool = sqlx::query_scalar(differs)
            .bind(repo_id)
            .bind(issue)
            .bind(&adoption.title)
            .bind(&adoption.body)
            .fetch_one(&mut *conn)
            .await?;
        if older {
            kept.push(kind);
        }
    }
    Ok(kept)
}

fn subject(issue: i32) -> String {
    format!("issue #{issue}")
}

/// Raise the "left alone" item of an issue, unless the owner was told already. Gives the id of
/// the item it raised.
pub async fn raise_left_alone(
    conn: &mut PgConnection,
    repo_id: i64,
    issue: i32,
    title: &str,
    body: &str,
) -> Result<Option<i64>> {
    // A savepoint inside a caller's transaction, which then holds the lock until it ends.
    let mut tx = conn.begin().await?;
    // The lock #183's own insert takes, so that neither raises beside the other.
    sqlx::query("select pg_advisory_xact_lock(hashtext(current_schema() || ':left-alone'), $1)")
        .bind(repo_id as i32)
        .execute(&mut *tx)
        .await?;
    let id = sqlx::query_scalar(
        "insert into inbox_items (kind, subject, title, body, options, repo_id) \
         select 'exception', $1, $2, $3, '{ok,adopted}', $4 where not exists \
         (select 1 from inbox_items where repo_id = $4 and kind = 'exception' \
          and subject = $1 and not told_forgotten) \
         returning id",
    )
    .bind(subject(issue))
    .bind(title)
    .bind(body)
    .bind(repo_id)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(id)
}

/// Close the open "left alone" item of an issue with the answer `adopted`, given by
/// `answered_by`.
pub async fn close_left_alone(
    conn: &mut PgConnection,
    repo_id: i64,
    issue: i32,
    answered_by: &str,
) -> Result<()> {
    // An item #183 raised lacks the option `adopted`, and it may have raised one per reason.
    sqlx::query(
        "update inbox_items set \
         options = case when 'adopted' = any (options) then options \
                   else options || 'adopted'::text end, \
         answer = 'adopted', answered_at = now(), answered_by = $3 \
         where repo_id = $1 and kind = 'exception' and subject = $2 and answer is null",
    )
    .bind(repo_id)
    .bind(subject(issue))
    .bind(answered_by)
    .execute(conn)
    .await?;
    Ok(())
}

/// Forget that the owner was told about an issue, so that its item can be raised again. An
/// open item stays told: the owner still has it, and there is one at most.
pub async fn forget_left_alone(conn: &mut PgConnection, repo_id: i64, issue: i32) -> Result<()> {
    sqlx::query(
        "update inbox_items set told_forgotten = true \
         where repo_id = $1 and kind = 'exception' and subject = $2 and answer is not null",
    )
    .bind(repo_id)
    .bind(subject(issue))
    .execute(conn)
    .await?;
    Ok(())
}
