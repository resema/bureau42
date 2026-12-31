//! The lists of decisions, keep and undo requests (F179 story `review`).
//!
//! A decision is reviewed once: keep and undo are final.

use crate::classify::Case;
use anyhow::{Context, Result, bail};
use sqlx::{PgPool, Row, postgres::PgRow};

/// What the owner did with a decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Review {
    Kept,
    Undone,
}

/// One recorded decision, as the lists show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub number: i64,
    /// The question, as copied into the record.
    pub asked: String,
    pub answer: String,
    pub why: String,
    /// What it would take to undo it, in words.
    pub undo: String,
    /// `None` until the owner keeps or undoes it.
    pub review: Option<Review>,
    /// False for a deploy and a `deny`, which offer only keep, and once reviewed.
    pub offers_undo: bool,
}

/// The text a record holds in `item_case` for this case.
pub fn case_name(case: Case) -> &'static str {
    match case {
        Case::Intent => "intent",
        Case::Cut => "cut",
        Case::OpenQuestion => "question",
        Case::ProtectedPath => "protected",
        Case::Deploy => "deploy",
        Case::Retry => "retry",
        Case::Permission => "permission",
    }
}

/// The columns `decision` reads.
macro_rules! columns {
    () => {
        "number, item_case, asked, answer, why, undo, review"
    };
}

/// The critical decisions neither kept nor undone, of every period, oldest first.
pub async fn critical_list(db: &PgPool) -> Result<Vec<Decision>> {
    let rows = sqlx::query(concat!(
        "select ",
        columns!(),
        " from auto_decisions where critical and review is null order by number"
    ))
    .fetch_all(db)
    .await
    .context("cannot read the critical list")?;
    rows.iter().map(decision).collect()
}

/// Every recorded decision, oldest first.
pub async fn all_decisions(db: &PgPool) -> Result<Vec<Decision>> {
    let rows = sqlx::query(concat!(
        "select ",
        columns!(),
        " from auto_decisions order by number"
    ))
    .fetch_all(db)
    .await
    .context("cannot read the decisions")?;
    rows.iter().map(decision).collect()
}

/// Mark the decision as the owner's.
pub async fn keep(db: &PgPool, number: i64) -> Result<()> {
    // One statement, so that of two reviews at once only one finds the decision open.
    let kept = sqlx::query(
        "update auto_decisions set review = 'kept', unmark_asked = (item_case = $2)
         where number = $1 and review is null",
    )
    .bind(number)
    .bind(case_name(Case::OpenQuestion))
    .execute(db)
    .await
    .context("cannot keep the decision")?;
    if kept.rows_affected() == 0 {
        // Nothing open under this number: say why.
        open_decision(db, number).await?;
    }
    Ok(())
}

/// Record the request to undo the decision.
pub async fn undo(db: &PgPool, number: i64) -> Result<()> {
    if !open_decision(db, number).await?.offers_undo {
        bail!("decision {number} cannot be undone, a deploy and a `deny` offer only keep");
    }
    // The mark and the request are one statement: both happen or neither does.
    let undone = sqlx::query(
        "with undone as (
             update auto_decisions set review = 'undone'
             where number = $1 and review is null returning number
         )
         insert into auto_undos (decision, state) select number, 'requested' from undone",
    )
    .bind(number)
    .execute(db)
    .await
    .context("cannot record the undo request")?;
    if undone.rows_affected() == 0 {
        // Reviewed since it was read above: say how.
        open_decision(db, number).await?;
    }
    Ok(())
}

/// Remember that the list was opened now.
pub async fn list_opened(db: &PgPool) -> Result<()> {
    // Without a row auto mode was never on, and there is no decision to have seen.
    sqlx::query("update auto_mode set list_opened_at = statement_timestamp()")
        .execute(db)
        .await
        .context("cannot remember that the list was opened")?;
    Ok(())
}

/// The decision with this number, refused when there is none or it was reviewed before.
async fn open_decision(db: &PgPool, number: i64) -> Result<Decision> {
    let row = sqlx::query(concat!(
        "select ",
        columns!(),
        " from auto_decisions where number = $1"
    ))
    .bind(number)
    .fetch_optional(db)
    .await
    .context("cannot read the decision")?;
    let Some(row) = row else {
        bail!("there is no decision {number}");
    };
    let found = decision(&row)?;
    match found.review {
        None => Ok(found),
        Some(Review::Kept) => bail!("decision {number} was already kept, a review is final"),
        Some(Review::Undone) => bail!("decision {number} was already undone, a review is final"),
    }
}

fn decision(row: &PgRow) -> Result<Decision> {
    let review = match row.try_get::<Option<String>, _>("review")?.as_deref() {
        None => None,
        Some("kept") => Some(Review::Kept),
        Some("undone") => Some(Review::Undone),
        Some(other) => bail!("unknown review `{other}`"),
    };
    let item_case: String = row.try_get("item_case")?;
    let answer: String = row.try_get("answer")?;
    let offers_undo = review.is_none() && item_case != case_name(Case::Deploy) && answer != "deny";
    Ok(Decision {
        number: row.try_get("number")?,
        asked: row.try_get("asked")?,
        answer,
        why: row.try_get("why")?,
        undo: row.try_get("undo")?,
        review,
        offers_undo,
    })
}
