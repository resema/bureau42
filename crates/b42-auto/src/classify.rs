//! What an open item is (F179 story `classify`).

use anyhow::Result;
use sqlx::PgPool;

/// What auto mode may answer (ADR-0035 point 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    Intent,
    Cut,
    OpenQuestion,
    ProtectedPath,
    Deploy,
    Retry,
    Permission,
}

/// What an item is about, named by the ids of the record that holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Thing {
    /// `bugs.id`.
    Bug(i64),
    /// `features.id`.
    Feature(i64),
    /// A row of `stories`.
    Story { feature: i64, story: String },
    /// The Accept step of the feature with this `features.id`.
    Acceptance(i64),
    /// A row of `decision_items`.
    Question {
        repo: i64,
        pr: i32,
        path: String,
        q_id: String,
    },
    /// The commit a deploy offers.
    Deploy(String),
    /// `step_runs.id`.
    Run(i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classified {
    pub case: Case,
    pub thing: Thing,
    /// The options the item offers, as stored.
    pub options: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Class {
    Case(Classified),
    /// Left to the owner, and why.
    Waits(String),
}

/// What the item with this id is, from the record that holds it, never from its title or body.
/// An item that its record unlinked is what it was about then, so that a replay can judge it.
pub async fn classify(db: &PgPool, item: i64) -> Result<Class> {
    classified_by(db, item, true).await
}

/// As [`classify`], but only from a record that holds the item now: the pass must not answer
/// an open item that nothing reads any more.
pub(crate) async fn classify_linked(db: &PgPool, item: i64) -> Result<Class> {
    classified_by(db, item, false).await
}

async fn classified_by(db: &PgPool, item: i64, unlinked_too: bool) -> Result<Class> {
    let (kind, subject, options): (String, String, Vec<String>) =
        sqlx::query_as("select kind, subject, options from inbox_items where id = $1")
            .bind(item)
            .fetch_one(db)
            .await?;
    let found = match kind.as_str() {
        "intent" => asked_feature(db, item, unlinked_too)
            .await?
            .map(|t| (Case::Intent, t)),
        "cut" => asked_feature(db, item, unlinked_too)
            .await?
            .map(|t| (Case::Cut, t)),
        "decision" => {
            if on_undo_or_keep(db, item).await? {
                return Ok(waits("its pull request is on an `undo/` or `keep/` branch"));
            }
            question(db, item).await?.map(|t| (Case::OpenQuestion, t))
        }
        "exception" => {
            let entry: Option<i64> =
                sqlx::query_scalar("select id from queue_entries where ask_item_id = $1")
                    .bind(item)
                    .fetch_optional(db)
                    .await?;
            match entry {
                // The queue's item: a protected path.
                Some(entry) => {
                    if on_undo_or_keep(db, item).await? {
                        return Ok(waits("its pull request is on an `undo/` or `keep/` branch"));
                    }
                    covered_by_undo(db, entry)
                        .await?
                        .map(|t| (Case::ProtectedPath, t))
                }
                None if options.iter().any(|o| o == RETRY) => {
                    let mut thing = retried(db, item).await?;
                    if thing.is_none() && unlinked_too {
                        thing = kept(db, item).await?;
                    }
                    thing.map(|t| (Case::Retry, t))
                }
                None => None,
            }
        }
        "deploy" => sqlx::query_scalar("select sha from deploy_offers where inbox_item_id = $1")
            .bind(item)
            .fetch_optional(db)
            .await?
            .map(|sha| (Case::Deploy, Thing::Deploy(sha))),
        "permission" => run(db, &subject).await?.map(|t| (Case::Permission, t)),
        _ => return Ok(waits(&format!("auto mode does not answer a `{kind}` item"))),
    };
    Ok(match found {
        Some((case, thing)) => Class::Case(Classified {
            case,
            thing,
            options,
        }),
        None => waits(&format!("no record makes this `{kind}` item a case")),
    })
}

/// The option that makes a record's exception a retry exception.
const RETRY: &str = "retry";

fn waits(why: &str) -> Class {
    Class::Waits(why.to_owned())
}

/// The feature that holds this item.
async fn feature(db: &PgPool, item: i64) -> Result<Option<Thing>> {
    let id = sqlx::query_scalar("select id from features where inbox_item_id = $1")
        .bind(item)
        .fetch_optional(db)
        .await?;
    Ok(id.map(Thing::Feature))
}

/// The feature of an `intent` or `cut` item.
async fn asked_feature(db: &PgPool, item: i64, unlinked_too: bool) -> Result<Option<Thing>> {
    let mut thing = feature(db, item).await?;
    if thing.is_none() && unlinked_too {
        thing = kept(db, item)
            .await?
            .filter(|t| matches!(t, Thing::Feature(_)));
    }
    Ok(thing)
}

/// What the item kept when its record unlinked it (migration 0063).
async fn kept(db: &PgPool, item: i64) -> Result<Option<Thing>> {
    let (kind, id, story): (Option<String>, Option<i64>, Option<String>) =
        sqlx::query_as("select thing_kind, thing_id, thing_story from inbox_items where id = $1")
            .bind(item)
            .fetch_one(db)
            .await?;
    Ok(match (kind.as_deref(), id, story) {
        (Some("bug"), Some(id), _) => Some(Thing::Bug(id)),
        (Some("feature"), Some(id), _) => Some(Thing::Feature(id)),
        (Some("story"), Some(feature), Some(story)) => Some(Thing::Story { feature, story }),
        (Some("accept"), Some(id), _) => Some(Thing::Acceptance(id)),
        _ => None,
    })
}

/// The open question of a decision pull request that this item asks.
async fn question(db: &PgPool, item: i64) -> Result<Option<Thing>> {
    let row: Option<(i64, i32, String, String)> = sqlx::query_as(
        "select repo_id, pr_number, path, q_id from decision_items where inbox_item_id = $1",
    )
    .bind(item)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|(repo, pr, path, q_id)| Thing::Question {
        repo,
        pr,
        path,
        q_id,
    }))
}

/// Is the pull request of this item, of the queue or of a question, on an `undo/` or `keep/`
/// branch, as far as the queue knows its branch?
async fn on_undo_or_keep(db: &PgPool, item: i64) -> Result<bool> {
    Ok(sqlx::query_scalar(
        "select exists (select 1 from queue_entries e
         where (e.ask_item_id = $1 or (e.repo_id, e.pr_number) in
             (select repo_id, pr_number from decision_items where inbox_item_id = $1))
           and (starts_with(e.branch, 'undo/') or starts_with(e.branch, 'keep/')))",
    )
    .bind(item)
    .fetch_one(db)
    .await?)
}

/// The bug, story or feature whose record holds this queue entry. Not an Accept: no undo covers
/// its pull request.
async fn covered_by_undo(db: &PgPool, entry: i64) -> Result<Option<Thing>> {
    if let Some(id) = sqlx::query_scalar("select id from bugs where queue_entry_id = $1")
        .bind(entry)
        .fetch_optional(db)
        .await?
    {
        return Ok(Some(Thing::Bug(id)));
    }
    let story: Option<(i64, String)> =
        sqlx::query_as("select feature_id, story_id from stories where queue_entry_id = $1")
            .bind(entry)
            .fetch_optional(db)
            .await?;
    if let Some((feature, story)) = story {
        return Ok(Some(Thing::Story { feature, story }));
    }
    let id = sqlx::query_scalar("select id from features where queue_entry_id = $1")
        .bind(entry)
        .fetch_optional(db)
        .await?;
    Ok(id.map(Thing::Feature))
}

/// The bug, feature, story or Accept step that holds this exception.
async fn retried(db: &PgPool, item: i64) -> Result<Option<Thing>> {
    if let Some(id) = sqlx::query_scalar("select id from bugs where inbox_item_id = $1")
        .bind(item)
        .fetch_optional(db)
        .await?
    {
        return Ok(Some(Thing::Bug(id)));
    }
    if let Some(thing) = feature(db, item).await? {
        return Ok(Some(thing));
    }
    let story: Option<(i64, String)> =
        sqlx::query_as("select feature_id, story_id from stories where inbox_item_id = $1")
            .bind(item)
            .fetch_optional(db)
            .await?;
    if let Some((feature, story)) = story {
        return Ok(Some(Thing::Story { feature, story }));
    }
    let id = sqlx::query_scalar("select feature_id from accepts where inbox_item_id = $1")
        .bind(item)
        .fetch_optional(db)
        .await?;
    Ok(id.map(Thing::Acceptance))
}

/// The run a permission item asks for. No record links the two: the runner names the run in the
/// subject, as `run <id>`.
async fn run(db: &PgPool, subject: &str) -> Result<Option<Thing>> {
    let Some(Ok(named)) = subject.strip_prefix("run ").map(str::parse::<i64>) else {
        return Ok(None);
    };
    let id = sqlx::query_scalar("select id from step_runs where id = $1")
        .bind(named)
        .fetch_optional(db)
        .await?;
    Ok(id.map(Thing::Run))
}
