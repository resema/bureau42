//! The `features` row and its queries.

use crate::state::{self, State};
use anyhow::{Context, Result, bail};
use serde::Serialize;
use sqlx::PgPool;

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct Feature {
    pub id: i64,
    pub repo_id: i64,
    pub repo_name: String,
    pub issue_number: i32,
    pub title: String,
    pub body: String,
    pub state: String,
    pub resume_state: Option<String>,
    pub pr_number: Option<i32>,
}

impl Feature {
    pub fn state(&self) -> Result<State> {
        State::parse(&self.state)
    }

    /// Move to `to` if the rule in [`state::allowed`] lets it. Entering
    /// `exception` remembers the state it was raised in; leaving it clears
    /// that. Nothing is changed on an error.
    pub fn transition(&mut self, to: State) -> Result<()> {
        let from = self.state()?;
        let resume = self.resume_state.as_deref().map(State::parse).transpose()?;
        if !state::allowed(from, to, resume) {
            bail!(
                "feature {}: cannot go from {} to {}",
                self.id,
                from.as_str(),
                to.as_str()
            );
        }
        self.resume_state = (to == State::Exception).then(|| from.as_str().to_owned());
        self.state = to.as_str().into();
        Ok(())
    }
}

const SELECT: &str = "select f.id, f.repo_id, r.name as repo_name, f.issue_number, f.title, \
    f.body, f.state, f.resume_state, f.pr_number \
    from features f join repos r on r.id = f.repo_id";

pub async fn get(pool: &PgPool, id: i64) -> Result<Option<Feature>> {
    Ok(
        sqlx::query_as::<_, Feature>(&format!("{SELECT} where f.id = $1"))
            .bind(id)
            .fetch_optional(pool)
            .await?,
    )
}

pub async fn list(pool: &PgPool) -> Result<Vec<Feature>> {
    Ok(
        sqlx::query_as::<_, Feature>(&format!("{SELECT} order by f.id"))
            .fetch_all(pool)
            .await?,
    )
}

/// Insert an `idea` unless the issue is already known; returns whether a row
/// was inserted. The `where not exists` keeps a skipped issue from drawing an
/// identity value, so a pass that inserts nothing leaves no gap in
/// `features.id` (same as `b42_bug::store::insert_new`); the `on conflict` is
/// only the backstop for a concurrent writer.
pub async fn insert_new(
    pool: &PgPool,
    repo_id: i64,
    issue_number: i32,
    title: &str,
    body: &str,
) -> Result<bool> {
    let r = sqlx::query(
        "insert into features (repo_id, issue_number, title, body, state) \
         select $1, $2, $3, $4, 'idea' \
         where not exists (select 1 from features where repo_id = $1 and issue_number = $2) \
         on conflict (repo_id, issue_number) do nothing",
    )
    .bind(repo_id)
    .bind(issue_number)
    .bind(title)
    .bind(body)
    .execute(pool)
    .await?;
    Ok(r.rows_affected() == 1)
}

pub async fn save(pool: &PgPool, f: &Feature) -> Result<()> {
    sqlx::query(
        "update features set state=$2, resume_state=$3, pr_number=$4, updated_at=now() \
         where id=$1",
    )
    .bind(f.id)
    .bind(&f.state)
    .bind(&f.resume_state)
    .bind(f.pr_number)
    .execute(pool)
    .await
    .context("cannot save feature")?;
    Ok(())
}
