//! Milestones (G4 Q4, Q5; SYS-50, SYS-51): a named outcome with a demo sentence, a tag on features.
//! A milestone is addressed by its number; the name is a label (owner, 2026-12-25).
//! A feature has at most one milestone. Regrouping is moving the tag; no pull request, nothing in
//! git. Closing and reopening a milestone is the milestone pass (B4), [`pass`] below.

use anyhow::{Result, bail};
use b42_bug::ports::{CiStatus, CodeHost, RepoRef};
use serde::Serialize;
use sqlx::{PgConnection, PgPool};

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct Milestone {
    pub id: i64,
    pub name: String,
    pub demo: String,
    pub state: String,
    pub features: i64,
}

fn trimmed<'a>(what: &str, s: &'a str) -> Result<&'a str> {
    let s = s.trim();
    if s.is_empty() {
        bail!("the milestone {what} is empty");
    }
    Ok(s)
}

async fn check_milestone(conn: &mut PgConnection, milestone: i64) -> Result<()> {
    let found: Option<i64> = sqlx::query_scalar("select id from milestones where id = $1")
        .bind(milestone)
        .fetch_optional(conn)
        .await?;
    found
        .map(|_| ())
        .ok_or_else(|| anyhow::anyhow!("no milestone M{milestone}"))
}

/// Create an open milestone; returns its id. A name already taken is an error (and draws no id, as
/// `store::insert_new`).
pub async fn create(pool: &PgPool, name: &str, demo: &str) -> Result<i64> {
    create_in(&mut *pool.acquire().await?, name, demo).await
}

async fn create_in(conn: &mut PgConnection, name: &str, demo: &str) -> Result<i64> {
    let (name, demo) = (trimmed("name", name)?, trimmed("demo sentence", demo)?);
    let id = sqlx::query_scalar(
        "insert into milestones (name, demo) select $1, $2 \
         where not exists (select 1 from milestones where name = $1) \
         on conflict (name) do nothing returning id",
    )
    .bind(name)
    .bind(demo)
    .fetch_optional(conn)
    .await?;
    id.ok_or_else(|| anyhow::anyhow!("a milestone named {name:?} exists"))
}

/// Create an open milestone and put every feature of `features` in it, in one transaction: if one
/// feature may not move (the rules of [`add`] and [`move_to`]) nothing is written, not even the
/// milestone. A feature without a milestone is added, one with a milestone is moved. An accepted
/// feature is refused.
pub async fn create_with(pool: &PgPool, name: &str, demo: &str, features: &[i64]) -> Result<i64> {
    let mut tx = pool.begin().await?;
    let milestone = create_in(&mut tx, name, demo).await?;
    for &feature in features {
        let has: Option<Option<i64>> =
            sqlx::query_scalar("select milestone_id from features where id = $1")
                .bind(feature)
                .fetch_optional(&mut *tx)
                .await?;
        match has {
            Some(Some(_)) => move_in(&mut tx, milestone, feature).await?,
            _ => add_in(&mut tx, milestone, feature).await?,
        }
    }
    tx.commit().await?;
    Ok(milestone)
}

/// Give a feature without a milestone its milestone. A feature that has one is refused: use
/// [`move_to`]. A dropped feature is refused: it has no milestone (owner, 2026-12-25; `store::save`
/// clears the link when a feature is dropped, and the column check keeps it clear). An accepted
/// feature stays put: [`add`], [`move_to`] and [`remove`] refuse it (`ASSUMPTION`: narrows SYS-51).
pub async fn add(pool: &PgPool, milestone: i64, feature: i64) -> Result<()> {
    add_in(&mut *pool.acquire().await?, milestone, feature).await
}

async fn add_in(conn: &mut PgConnection, milestone: i64, feature: i64) -> Result<()> {
    check_milestone(&mut *conn, milestone).await?;
    let r = sqlx::query(
        "update features set milestone_id = $1, updated_at = now() \
         where id = $2 and milestone_id is null and state not in ('dropped', 'accepted')",
    )
    .bind(milestone)
    .bind(feature)
    .execute(&mut *conn)
    .await?;
    if r.rows_affected() == 1 {
        return Ok(());
    }
    refusal(conn, feature, "add").await
}

/// Move a feature that has a milestone to another milestone.
pub async fn move_to(pool: &PgPool, milestone: i64, feature: i64) -> Result<()> {
    move_in(&mut *pool.acquire().await?, milestone, feature).await
}

async fn move_in(conn: &mut PgConnection, milestone: i64, feature: i64) -> Result<()> {
    check_milestone(&mut *conn, milestone).await?;
    let r = sqlx::query(
        "update features set milestone_id = $1, updated_at = now() \
         where id = $2 and milestone_id is not null and milestone_id <> $1 \
         and state not in ('dropped', 'accepted')",
    )
    .bind(milestone)
    .bind(feature)
    .execute(&mut *conn)
    .await?;
    if r.rows_affected() == 1 {
        return Ok(());
    }
    refusal(conn, feature, "move").await
}

/// Take a feature out of its milestone.
pub async fn remove(pool: &PgPool, feature: i64) -> Result<()> {
    let mut conn = pool.acquire().await?;
    let r = sqlx::query(
        "update features set milestone_id = null, updated_at = now() \
         where id = $1 and milestone_id is not null and state <> 'accepted'",
    )
    .bind(feature)
    .execute(&mut *conn)
    .await?;
    if r.rows_affected() == 1 {
        return Ok(());
    }
    refusal(&mut conn, feature, "remove").await
}

/// Why an `add`, `move` or `remove` changed no row. A feature is named by its reference (`demo F23`), as
/// the board shows it; one that does not exist has none, so its id stays.
async fn refusal(conn: &mut PgConnection, feature: i64, verb: &str) -> Result<()> {
    let row: Option<(String, String, Option<i64>)> = sqlx::query_as(
        "select r.name || ' F' || f.issue_number, f.state, f.milestone_id \
         from features f join repos r on r.id = f.repo_id where f.id = $1",
    )
    .bind(feature)
    .fetch_optional(conn)
    .await?;
    match row {
        None => bail!("no feature {feature}"),
        Some((r, s, _)) if s == "dropped" => bail!("{r} is dropped; it has no milestone"),
        Some((r, s, _)) if s == "accepted" => {
            bail!("{r} is accepted; its milestone cannot change")
        }
        Some((r, _, None)) if verb == "remove" => bail!("{r} has no milestone"),
        Some((r, _, Some(g))) if verb == "add" => {
            bail!("{r} is already in milestone M{g}; use `milestone move`")
        }
        Some((r, _, None)) => bail!("{r} has no milestone; use `milestone add`"),
        Some((r, _, Some(g))) => bail!("{r} is already in milestone M{g}"),
    }
}

pub async fn rename(pool: &PgPool, milestone: i64, new: &str) -> Result<()> {
    let new = trimmed("name", new)?;
    check_milestone(&mut *pool.acquire().await?, milestone).await?;
    let r = sqlx::query("update milestones set name = $2 where id = $1 and name <> $2")
        .bind(milestone)
        .bind(new)
        .execute(pool)
        .await;
    match r {
        Ok(_) => Ok(()),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
            bail!("a milestone named {new:?} exists")
        }
        Err(e) => Err(e.into()),
    }
}

pub async fn list(pool: &PgPool) -> Result<Vec<Milestone>> {
    Ok(sqlx::query_as(
        "select g.id, g.name, g.demo, g.state, \
         (select count(*) from features f where f.milestone_id = g.id) as features \
         from milestones g order by g.id",
    )
    .fetch_all(pool)
    .await?)
}

/// What the milestone pass found for one milestone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Closed,
    Reopened,
}

/// The feature part of Q6 A: the milestone has a feature, every feature still in it is `accepted`
/// (a `dropped` one has no milestone link and is skipped here too, defensively), and at least one
/// is `accepted`. Owner decision 2026-12-25: a milestone whose features were all dropped has none
/// left, so it never closes, and a closed milestone that loses its last accepted feature to a drop
/// reopens.
pub fn features_reached(states: &[&str]) -> bool {
    let mut accepted = 0;
    for s in states {
        match *s {
            "accepted" => accepted += 1,
            "dropped" => {}
            _ => return false,
        }
    }
    accepted > 0
}

/// True while a bug the monitor tracks is open on a feature of the milestone (Q6 A: a milestone
/// reopens "when a monitor bug opens on one of its features"; `crate::monitor`).
pub async fn monitor_bug_open(pool: &PgPool, milestone: i64) -> Result<bool> {
    Ok(sqlx::query_scalar(
        "select exists (select 1 from monitor_bugs m join features f on f.id = m.feature_id \
         where f.milestone_id = $1 and m.closed_at is null)",
    )
    .bind(milestone)
    .fetch_one(pool)
    .await?)
}

/// The milestone pass (G4 B4, SYS-52): close every open milestone for which Q6 A holds and reopen
/// every closed milestone for which it stops holding. Plain daemon code, no LLM (RC4); makes no
/// Inbox item.
///
/// "`main` is green" is judged as G3 judges it for `built`: the forge's CI status of the default
/// branch (`main_ci_status`, the branch name standing for its head commit), for every repository
/// that has a feature in the milestone. Owner decision 2026-12-25: a milestone with features in
/// several repositories needs all of them green. A pending CI, or a forge error, leaves the
/// milestone as it is (owner decision 2026-12-25). Returns the changes made, by milestone id.
pub async fn pass(pool: &PgPool, code: &dyn CodeHost) -> Result<Vec<(i64, Change)>> {
    let milestones: Vec<(i64, String)> =
        sqlx::query_as("select id, state from milestones order by id")
            .fetch_all(pool)
            .await?;
    let mut changes = vec![];
    for (id, state) in milestones {
        match settle(pool, code, id, &state).await {
            Ok(Some(c)) => changes.push((id, c)),
            Ok(None) => {}
            Err(e) => eprintln!("b42d: milestone {id}: {e:#}"),
        }
    }
    Ok(changes)
}

async fn settle(
    pool: &PgPool,
    code: &dyn CodeHost,
    id: i64,
    state: &str,
) -> Result<Option<Change>> {
    let states: Vec<String> =
        sqlx::query_scalar("select state from features where milestone_id = $1 order by id")
            .bind(id)
            .fetch_all(pool)
            .await?;
    let states: Vec<&str> = states.iter().map(String::as_str).collect();
    let mut holds = features_reached(&states) && !monitor_bug_open(pool, id).await?;
    if holds {
        // Only ask the forge when the feature part holds.
        match main_green(pool, code, id).await? {
            Some(green) => holds = green,
            None => return Ok(None),
        }
    }
    let r = match (state, holds) {
        ("open", true) => {
            sqlx::query(
                "update milestones set state = 'closed', closed_at = now(), \
                 first_closed_at = coalesce(first_closed_at, now()) \
                 where id = $1 and state = 'open'",
            )
            .bind(id)
            .execute(pool)
            .await?
            .rows_affected()
                == 1
        }
        ("closed", false) => {
            sqlx::query(
                "update milestones set state = 'open', closed_at = null, reopened_at = now() \
                 where id = $1 and state = 'closed'",
            )
            .bind(id)
            .execute(pool)
            .await?
            .rows_affected()
                == 1
        }
        _ => false,
    };
    Ok(r.then_some(if holds {
        Change::Closed
    } else {
        Change::Reopened
    }))
}

/// `Some(true)` when CI on the default branch of every repository of the milestone's features is
/// green, `Some(false)` when one is red, `None` when one is still pending.
async fn main_green(pool: &PgPool, code: &dyn CodeHost, milestone: i64) -> Result<Option<bool>> {
    let repos: Vec<(i64, String, String, String)> = sqlx::query_as(
        "select distinct r.id, r.name, r.github, r.default_branch from repos r \
         join features f on f.repo_id = r.id where f.milestone_id = $1 order by r.id",
    )
    .bind(milestone)
    .fetch_all(pool)
    .await?;
    let mut pending = false;
    for (id, name, github, default_branch) in repos {
        let repo = RepoRef {
            id,
            name,
            github,
            default_branch,
        };
        match code.main_ci_status(&repo, &repo.default_branch).await? {
            CiStatus::Success { .. } => {}
            CiStatus::Pending | CiStatus::NotStarted { .. } => pending = true,
            _ => return Ok(Some(false)),
        }
    }
    Ok(if pending { None } else { Some(true) })
}
