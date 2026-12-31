//! The `bugs` row and its queries.

use anyhow::{Context, Result};
use serde::Serialize;
use sqlx::{PgExecutor, PgPool};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Recorded,
    Reproducing,
    Red,
    Fixing,
    Green,
    Queued,
    Done,
    Exception,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Recorded => "recorded",
            State::Reproducing => "reproducing",
            State::Red => "red",
            State::Fixing => "fixing",
            State::Green => "green",
            State::Queued => "queued",
            State::Done => "done",
            State::Exception => "exception",
        }
    }

    pub fn parse(s: &str) -> Result<State> {
        Ok(match s {
            "recorded" => State::Recorded,
            "reproducing" => State::Reproducing,
            "red" => State::Red,
            "fixing" => State::Fixing,
            "green" => State::Green,
            "queued" => State::Queued,
            "done" => State::Done,
            "exception" => State::Exception,
            other => anyhow::bail!("unknown bug state {other:?}"),
        })
    }
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct Bug {
    pub id: i64,
    pub repo_id: i64,
    pub repo_name: String,
    pub issue_number: i32,
    pub title: String,
    pub body: String,
    pub state: String,
    pub branch: Option<String>,
    pub red_sha: Option<String>,
    pub green_sha: Option<String>,
    pub red_ci_url: Option<String>,
    pub green_ci_url: Option<String>,
    pub pr_number: Option<i32>,
    pub queue_entry_id: Option<i64>,
    pub inbox_item_id: Option<i64>,
    pub merge_sha: Option<String>,
    pub retries: i32,
    pub queue_retries: i32,
    pub input: Option<String>,
    pub resume_state: Option<String>,
    pub failing_tests: Vec<String>,
    pub repro_files: Vec<String>,
    pub repro_tests: Vec<String>,
    pub detail: String,
    /// The commit the reproduce branch started from.
    pub base_sha: Option<String>,
    /// The note of the last send-back (SYS-62), for every later fix run.
    pub owner_note: Option<String>,
    /// Test files the fix created for that note: it may change them again.
    pub owner_new_tests: Vec<String>,
    /// A fix since that note added lines to a test file.
    pub owner_test_added: bool,
}

impl Bug {
    pub fn state(&self) -> Result<State> {
        State::parse(&self.state)
    }

    pub fn set_state(&mut self, s: State) {
        self.state = s.as_str().into();
    }

    /// A dropped bug is an `exception` that nothing moves on: no state to resume, and a
    /// detail that is `dropped`, or `dropped: <reason>`.
    pub fn dropped(&self) -> bool {
        self.state == State::Exception.as_str()
            && (self.detail == "dropped"
                || (self.resume_state.is_none() && self.detail.starts_with("dropped: ")))
    }
}

const SELECT: &str = "select b.id, b.repo_id, r.name as repo_name, b.issue_number, b.title, b.body, \
    b.state, b.branch, b.red_sha, b.green_sha, b.red_ci_url, b.green_ci_url, b.pr_number, \
    b.queue_entry_id, b.inbox_item_id, b.merge_sha, b.retries, b.queue_retries, b.input, \
    b.resume_state, b.failing_tests, b.repro_files, b.repro_tests, b.detail, b.base_sha, \
    b.owner_note, b.owner_new_tests, b.owner_test_added \
    from bugs b join repos r on r.id = b.repo_id";

pub async fn get(pool: &PgPool, id: i64) -> Result<Option<Bug>> {
    Ok(
        sqlx::query_as::<_, Bug>(&format!("{SELECT} where b.id = $1"))
            .bind(id)
            .fetch_optional(pool)
            .await?,
    )
}

pub async fn list(pool: &PgPool) -> Result<Vec<Bug>> {
    Ok(sqlx::query_as::<_, Bug>(&format!("{SELECT} order by b.id"))
        .fetch_all(pool)
        .await?)
}

/// Insert a `recorded` bug unless the issue is already known; returns whether
/// a row was inserted. `on conflict do nothing` alone would still draw an
/// identity value for every skipped row and leave gaps in `bugs.id`, so the
/// `where not exists` keeps a skipped issue from touching the sequence (the
/// `on conflict` is only the backstop for a concurrent writer).
pub async fn insert_new(
    pool: &PgPool,
    repo_id: i64,
    issue_number: i32,
    title: &str,
    body: &str,
) -> Result<bool> {
    let r = sqlx::query(
        "insert into bugs (repo_id, issue_number, title, body, state) \
         select $1, $2, $3, $4, 'recorded' \
         where not exists (select 1 from bugs where repo_id = $1 and issue_number = $2) \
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

/// Fix the text of bug `id` for a step (ADR-0065 decision 7): set `text_taken_at` if empty and
/// read title and body back, in one statement.
pub async fn take_text(pool: &PgPool, id: i64) -> Result<(String, String)> {
    sqlx::query_as(
        "update bugs set text_taken_at = coalesce(text_taken_at, now()) where id = $1 \
         returning title, body",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .context("cannot take the bug's text")
}

/// Clear the mark of [`take_text`], unless the bug has a row in `step_runs`.
pub async fn release_text(pool: &PgPool, id: i64) -> Result<()> {
    sqlx::query(
        "update bugs set text_taken_at = null where id = $1 \
         and not exists (select 1 from step_runs where bug_id = $1)",
    )
    .bind(id)
    .execute(pool)
    .await
    .context("cannot clear the mark on the bug's text")?;
    Ok(())
}

/// Save what a tick changed; `db` is the pool or the caller's transaction. Title, body and
/// `text_taken_at` are not written.
pub async fn save(db: impl PgExecutor<'_>, b: &Bug) -> Result<()> {
    sqlx::query(
        "update bugs set state=$2, branch=$3, red_sha=$4, green_sha=$5, red_ci_url=$6, \
         green_ci_url=$7, pr_number=$8, queue_entry_id=$9, inbox_item_id=$10, merge_sha=$11, \
         retries=$12, queue_retries=$13, input=$14, resume_state=$15, failing_tests=$16, \
         repro_files=$17, repro_tests=$18, detail=$19, base_sha=$20, owner_note=$21, \
         owner_new_tests=$22, owner_test_added=$23, updated_at=now() where id=$1",
    )
    .bind(b.id)
    .bind(&b.state)
    .bind(&b.branch)
    .bind(&b.red_sha)
    .bind(&b.green_sha)
    .bind(&b.red_ci_url)
    .bind(&b.green_ci_url)
    .bind(b.pr_number)
    .bind(b.queue_entry_id)
    .bind(b.inbox_item_id)
    .bind(&b.merge_sha)
    .bind(b.retries)
    .bind(b.queue_retries)
    .bind(&b.input)
    .bind(&b.resume_state)
    .bind(&b.failing_tests)
    .bind(&b.repro_files)
    .bind(&b.repro_tests)
    .bind(&b.detail)
    .bind(&b.base_sha)
    .bind(&b.owner_note)
    .bind(&b.owner_new_tests)
    .bind(b.owner_test_added)
    .execute(db)
    .await
    .context("cannot save bug")?;
    Ok(())
}

/// The acceptance tests that the unfinished `bug` issues of a repository mark as red.
pub async fn marked_tests(pool: &PgPool, repo_id: i64) -> Result<Vec<String>> {
    let bodies: Vec<String> =
        sqlx::query_scalar("select body from bugs where repo_id = $1 and state <> 'done'")
            .bind(repo_id)
            .fetch_all(pool)
            .await
            .context("cannot list the marked tests")?;
    Ok(bodies
        .iter()
        .filter_map(|b| crate::policy::marked_test(b))
        .collect())
}

/// Keep the newest handoff of bug `id` for the board (SYS-32, SYS-33).
pub async fn set_handoff(db: impl PgExecutor<'_>, id: i64, step: &str, text: &str) -> Result<()> {
    sqlx::query("update bugs set handoff = $2, handoff_step = $3 where id = $1")
        .bind(id)
        .bind(text)
        .bind(step)
        .execute(db)
        .await
        .context("cannot save the handoff")?;
    Ok(())
}

/// Human-readable multi-line form for `b42 bug show`.
pub fn render(b: &Bug) -> String {
    let mut s = format!(
        "bug {}  {}#{}  {}\n{}\n",
        b.id, b.repo_name, b.issue_number, b.state, b.title
    );
    let mut line = |k: &str, v: String| {
        if !v.is_empty() {
            s.push_str(&format!("{k}: {v}\n"));
        }
    };
    line("branch", b.branch.clone().unwrap_or_default());
    line("red", b.red_sha.clone().unwrap_or_default());
    line("green", b.green_sha.clone().unwrap_or_default());
    line(
        "pr",
        b.pr_number.map(|n| format!("#{n}")).unwrap_or_default(),
    );
    line("merge", b.merge_sha.clone().unwrap_or_default());
    line(
        "inbox item",
        b.inbox_item_id.map(|n| n.to_string()).unwrap_or_default(),
    );
    line("tests", b.repro_tests.join(", "));
    line(
        "retries",
        format!("{} (queue {})", b.retries, b.queue_retries),
    );
    line("detail", b.detail.clone());
    s
}
