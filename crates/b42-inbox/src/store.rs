//! Inbox rows in Postgres.

use serde::Serialize;
use sqlx::{PgConnection, PgPool, Row};

pub const KINDS: [&str; 7] = [
    "intent",
    "cut",
    "question",
    "exception",
    "decision",
    "permission",
    "deploy",
];

/// Open items first by kind (intent, cut, exception, question), then id.
const ORDER: &str = "order by case kind when 'intent' then 0 when 'cut' then 1 \
                     when 'deploy' then 2 when 'exception' then 3 else 4 end, id";

const COLUMNS: &str = "id, kind, subject, title, body, options, answer, note, \
    to_char(answered_at at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') as answered_at, \
    to_char(created_at at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') as created_at";

/// The most bytes of an item's body. A body holds all the owner needs to decide (SYS-30),
/// so it can be long; beyond this it is cut.
pub const MAX_BODY: usize = 64 * 1024;

/// `body` as stored: whole up to [`MAX_BODY`], else cut at a line end with a `… (cut)` line.
pub fn cut_body(body: &str) -> String {
    if body.len() <= MAX_BODY {
        return body.to_owned();
    }
    let mut end = MAX_BODY;
    while !body.is_char_boundary(end) {
        end -= 1;
    }
    let head = &body[..end];
    let head = head.rfind('\n').map_or(head, |i| &head[..i]);
    format!("{head}\n… (cut)")
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Item {
    pub id: i64,
    pub kind: String,
    pub subject: String,
    pub title: String,
    pub body: String,
    pub options: Vec<String>,
    pub answer: Option<String>,
    pub note: Option<String>,
    pub answered_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct NewItem {
    pub kind: String,
    pub subject: String,
    pub title: String,
    pub body: String,
    pub options: Vec<String>,
}

impl NewItem {
    /// Check the rules of an item before it reaches the database.
    pub fn validate(&self) -> Result<(), String> {
        if !KINDS.contains(&self.kind.as_str()) {
            return Err(format!("unknown kind '{}'", self.kind));
        }
        if self.subject.trim().is_empty() || self.title.trim().is_empty() {
            return Err("subject and title must not be empty".into());
        }
        let min = if self.kind == "exception" { 1 } else { 2 };
        if self.options.len() < min {
            return Err(format!(
                "kind '{}' needs at least {min} --option",
                self.kind
            ));
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq)]
pub enum AnswerError {
    /// The option is not one of the item's options (exit 2).
    InvalidOption,
    /// The item was already answered (exit 3).
    AlreadyAnswered,
    /// No such item (exit 4).
    UnknownId,
    /// `send back` (SYS-20) and the `answer` to a question need a note (exit 2).
    NoteRequired,
    Db(String),
}

impl From<sqlx::Error> for AnswerError {
    fn from(e: sqlx::Error) -> Self {
        AnswerError::Db(e.to_string())
    }
}

fn item_from(row: &sqlx::postgres::PgRow) -> Result<Item, sqlx::Error> {
    Ok(Item {
        id: row.try_get("id")?,
        kind: row.try_get("kind")?,
        subject: row.try_get("subject")?,
        title: row.try_get("title")?,
        body: row.try_get("body")?,
        options: row.try_get("options")?,
        answer: row.try_get("answer")?,
        note: row.try_get("note")?,
        answered_at: row.try_get("answered_at")?,
        created_at: row.try_get("created_at")?,
    })
}

pub async fn add(pool: &PgPool, item: &NewItem) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "insert into inbox_items (kind, subject, title, body, options) \
         values ($1, $2, $3, $4, $5) returning id",
    )
    .bind(&item.kind)
    .bind(&item.subject)
    .bind(&item.title)
    .bind(cut_body(&item.body))
    .bind(&item.options)
    .fetch_one(pool)
    .await
}

/// Open items (or all, with `all`) in the Inbox order.
pub async fn list(pool: &PgPool, all: bool) -> Result<Vec<Item>, sqlx::Error> {
    let filter = if all { "" } else { "where answer is null" };
    let sql = format!("select {COLUMNS} from inbox_items {filter} {ORDER}");
    let rows = sqlx::query(&sql).fetch_all(pool).await?;
    rows.iter().map(item_from).collect()
}

/// The option that sends a step back (SYS-20); it needs a note.
pub const SEND_BACK: &str = "send back";

/// The kind of an item that asks the owner a question.
pub const QUESTION: &str = "question";

/// The option of a marked question (SYS-141): the note is the answer.
pub const ANSWER: &str = "answer";

/// The answer of a `deploy` offer that a newer one replaced (#300). Not the owner's: no
/// open item has it as an option.
pub const SUPERSEDED: &str = "superseded";

/// Close the open offers `old` as replaced by the item `successor`.
pub async fn supersede(
    conn: &mut PgConnection,
    old: &[i64],
    successor: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "update inbox_items set options = options || $2::text, answer = $2, note = $3, \
         answered_at = now(), answered_by = 'bureau42' \
         where id = any($1) and answer is null",
    )
    .bind(old)
    .bind(SUPERSEDED)
    .bind(format!("superseded by #{successor}"))
    .execute(conn)
    .await?;
    Ok(())
}

/// The owner's answer to the replaced offer `old` (#300). It is recorded on that item. An
/// `approve` also approves the newest offer of the repository (ASSUMPTION: newer code holds
/// all of the older one); `later` leaves the newest offer open.
async fn answer_superseded(
    pool: &PgPool,
    old: i64,
    option: &str,
    note: Option<&str>,
) -> Result<(), AnswerError> {
    let mut tx = pool.begin().await?;
    // A pass that replaces the newest offer right now is waited for, and its successor read.
    let (newest, answer) = loop {
        let newest: i64 = sqlx::query_scalar(
            "select max(n.id) from inbox_items o join inbox_items n \
             on n.kind = o.kind and n.repo_id is not distinct from o.repo_id where o.id = $1",
        )
        .bind(old)
        .fetch_one(&mut *tx)
        .await?;
        let answer: Option<String> =
            sqlx::query_scalar("select answer from inbox_items where id = $1 for update")
                .bind(newest)
                .fetch_one(&mut *tx)
                .await?;
        if answer.as_deref() != Some(SUPERSEDED) {
            break (newest, answer);
        }
    };
    let own = note.map(|n| format!(": {n}")).unwrap_or_default();
    let mut record = format!("late answer '{option}'{own}");
    let mut result = Ok(());
    if option == "approve" {
        match answer.as_deref() {
            None => {
                sqlx::query(
                    "update inbox_items set answer = $2, note = $3, answered_at = now() \
                     where id = $1",
                )
                .bind(newest)
                .bind(option)
                .bind(format!("approve carried over from #{old}{own}"))
                .execute(&mut *tx)
                .await?;
                record = format!("{record}, carried to #{newest}");
            }
            Some("approve") => record = format!("{record}, #{newest} is already approved"),
            Some(other) => {
                record = format!("{record}, not carried: #{newest} is answered '{other}'");
                result = Err(AnswerError::AlreadyAnswered);
            }
        }
    }
    sqlx::query("update inbox_items set note = concat_ws('; ', note, $2) where id = $1")
        .bind(old)
        .bind(record)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    result
}

/// Answer an item, with an optional note. One `UPDATE ... WHERE answer IS
/// NULL` decides a race. `send back`, and `answer` on a `question` item,
/// without a (non-blank) note are refused before anything is written. An
/// answer to a replaced `deploy` offer is not lost (#300).
pub async fn answer(
    pool: &PgPool,
    id: i64,
    option: &str,
    note: Option<&str>,
) -> Result<(), AnswerError> {
    let note = note.map(str::trim).filter(|n| !n.is_empty());
    if option == SEND_BACK && note.is_none() {
        return Err(AnswerError::NoteRequired);
    }
    if option == ANSWER && note.is_none() {
        let asks: bool = sqlx::query_scalar(
            "select exists (select 1 from inbox_items where id = $1 and kind = $2 \
             and answer is null and $3 = any (options))",
        )
        .bind(id)
        .bind(QUESTION)
        .bind(ANSWER)
        .fetch_one(pool)
        .await?;
        if asks {
            return Err(AnswerError::NoteRequired);
        }
    }
    let won = sqlx::query(
        "update inbox_items set answer = $2, note = $3, answered_at = now() \
         where id = $1 and answer is null and $2 = any (options)",
    )
    .bind(id)
    .bind(option)
    .bind(note)
    .execute(pool)
    .await?
    .rows_affected();
    if won == 1 {
        return Ok(());
    }
    let row = sqlx::query("select kind, options, answer from inbox_items where id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await?;
    let Some(row) = row else {
        return Err(AnswerError::UnknownId);
    };
    let kind: String = row.try_get("kind")?;
    let options: Vec<String> = row.try_get("options")?;
    let answer: Option<String> = row.try_get("answer")?;
    // U10: the options of a decision are letters; `b` answers like `B`.
    if kind == "decision"
        && answer.is_none()
        && let Some(exact) = options.iter().find(|o| o.eq_ignore_ascii_case(option))
        && exact != option
    {
        return Box::pin(self::answer(pool, id, exact, note)).await;
    }
    if kind == "deploy"
        && answer.as_deref() == Some(SUPERSEDED)
        && option != SUPERSEDED
        && options.iter().any(|o| o == option)
    {
        return answer_superseded(pool, id, option, note).await;
    }
    if !options.iter().any(|o| o == option) {
        Err(AnswerError::InvalidOption)
    } else if answer.is_some() {
        Err(AnswerError::AlreadyAnswered)
    } else {
        Err(AnswerError::Db("answer was not stored".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_body_is_kept_and_a_long_one_is_cut_at_a_line_end() {
        assert_eq!(cut_body("short"), "short");
        let line = format!("{}\n", "x".repeat(99));
        let long = line.repeat(MAX_BODY / 100 + 50);
        let cut = cut_body(&long);
        assert!(cut.len() <= MAX_BODY + 10 && cut.ends_with("\n… (cut)"));
        assert!(cut.lines().rev().nth(1).unwrap().len() == 99);
    }
}
