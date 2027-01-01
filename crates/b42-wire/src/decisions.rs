//! U10 (UI design Q6 B): the open questions of decision PRs as inbox items.
//!
//! On its pass the daemon lists the open PRs labelled `decision` of every
//! registered repository, reads the markdown documents they change under
//! `docs/` and raises one inbox item (kind `decision`) per open question.
//! When the owner answers an item, the answer is committed to the PR branch's
//! document through the contents API; the PR is never merged here.

use crate::gh::{Gh, GhError, enc};
use anyhow::{Context, Result, anyhow};
use b42_inbox::decision::{self, Question, RewriteError};
use b42_inbox::{Answered, Notifier};
use b42_queue::gh::from_fork;
use base64::Engine;
use serde_json::Value;
use sqlx::{PgPool, Row};
use std::sync::Arc;

/// ASSUMPTION: the label that marks a decision PR is `decision`.
pub const LABEL: &str = "decision";

/// The inbox subject of a PR's items.
pub fn subject(pr: i32) -> String {
    format!("PR #{pr}")
}

/// The commit message of an answer.
pub fn commit_message(q_id: &str, letter: &str, author: &Answered) -> String {
    if author.unconfirmed {
        format!("{q_id} {letter} decided by bureau42 in auto mode (ASSUMPTION)")
    } else {
        format!("{q_id} {letter} decided by {}", author.words)
    }
}

/// The body of an item: the question's context, then every option with its full meaning,
/// the recommended one first and marked. The owner decides from it alone.
pub fn item_body(q: &Question) -> String {
    let mut out = String::new();
    if !q.context.is_empty() {
        out.push_str(&q.context);
        out.push_str("\n\n");
    }
    out.push_str("Options:\n");
    for o in q.options_recommended_first() {
        out.push_str(&format!("{}  {}: {}", o.letter, o.label, o.means));
        if o.recommended {
            out.push_str(" (recommended)");
        }
        out.push('\n');
    }
    out.push_str(
        "\nYour answer and note are committed to the document. The change merges only on your say.",
    );
    b42_inbox::store::cut_body(&out)
}

#[derive(Clone)]
pub struct DecisionSync {
    pool: PgPool,
    gh: Gh,
    notifier: Arc<dyn Notifier>,
}

struct Pr {
    number: i32,
    branch: String,
}

struct Doc {
    path: String,
    questions: Vec<Question>,
}

fn api_err(e: GhError) -> anyhow::Error {
    anyhow!(e)
}

impl DecisionSync {
    /// Where git pushes the branches of keep and undo: `<git_base>/<owner/name>.git`.
    pub fn with_git_base(self, git_base: &str) -> DecisionSync {
        todo!()
    }

    pub fn new(pool: PgPool, gh: Gh, notifier: Arc<dyn Notifier>) -> DecisionSync {
        DecisionSync { pool, gh, notifier }
    }

    /// One pass over every registered repository. A failing repository does
    /// not stop the others; their errors come back, one string each.
    pub async fn pass(&self) -> Vec<String> {
        let repos: Vec<(i64, String)> =
            match sqlx::query_as("select id, github from repos order by id")
                .fetch_all(&self.pool)
                .await
            {
                Ok(r) => r,
                Err(e) => return vec![format!("repos: {e}")],
            };
        let mut errors = Vec::new();
        for (id, github) in repos {
            if let Err(e) = self.sync_repo(id, &github).await {
                errors.push(format!("{github}: {e:#}"));
            }
            errors.extend(self.commit_answers(id, &github).await);
        }
        errors
    }

    async fn sync_repo(&self, repo: i64, github: &str) -> Result<()> {
        for pr in self.decision_prs(github).await? {
            let docs = self.documents(github, &pr).await?;
            let total: usize = docs.iter().map(|d| d.questions.len()).sum();
            let open: usize = docs
                .iter()
                .flat_map(|d| &d.questions)
                .filter(|q| q.is_open() && q.options.len() >= 2)
                .count();
            for d in &docs {
                for q in &d.questions {
                    self.reconcile(repo, &pr, d, q, open, total).await?;
                }
            }
        }
        Ok(())
    }

    /// Open PRs with the `decision` label, from every page: others' PRs must
    /// not push a decision PR out of sight (#210).
    async fn decision_prs(&self, github: &str) -> Result<Vec<Pr>> {
        let first = format!("repos/{github}/pulls?state=open&per_page=100");
        let mut out = Vec::new();
        for page in 1.. {
            let path = match page {
                1 => first.clone(),
                _ => format!("{first}&page={page}"),
            };
            let v = self.gh.api("GET", &path, &[]).await.map_err(api_err)?;
            let pulls = v.as_array().map(Vec::as_slice).unwrap_or_default();
            out.extend(
                pulls
                    .iter()
                    .filter(|p| {
                        p["labels"]
                            .as_array()
                            .is_some_and(|l| l.iter().any(|l| l["name"] == LABEL))
                    })
                    // A fork's branch name means nothing here: it may be `main` (#183).
                    .filter(|p| !from_fork(p, github))
                    .filter_map(|p| {
                        Some(Pr {
                            number: p["number"].as_i64()? as i32,
                            branch: p["head"]["ref"].as_str()?.to_owned(),
                        })
                    }),
            );
            if pulls.len() < 100 {
                break;
            }
        }
        Ok(out)
    }

    /// The markdown files under `docs/` the PR changes (not removes).
    async fn changed_docs(&self, github: &str, pr: i32) -> Result<Vec<String>> {
        let mut out = Vec::new();
        for page in 1..=30 {
            let p = format!("repos/{github}/pulls/{pr}/files?per_page=100&page={page}");
            let Some(v) = self.gh.api_opt(&p).await? else {
                break;
            };
            let files = v.as_array().map(Vec::as_slice).unwrap_or_default();
            out.extend(
                files
                    .iter()
                    .filter(|f| f["status"] != "removed")
                    .filter_map(|f| {
                        let name = f["filename"].as_str()?;
                        (name.starts_with("docs/") && name.ends_with(".md"))
                            .then(|| name.to_owned())
                    }),
            );
            if files.len() < 100 {
                break;
            }
        }
        Ok(out)
    }

    /// A file's text and blob sha on `branch`; `None` when it is not there.
    async fn read(
        &self,
        github: &str,
        path: &str,
        branch: &str,
    ) -> Result<Option<(String, String)>> {
        let p = format!("repos/{github}/contents/{}?ref={}", enc(path), enc(branch));
        let Some(v) = self.gh.api_opt(&p).await? else {
            return Ok(None);
        };
        let b64: String = v["content"]
            .as_str()
            .context("contents answer without content")?
            .split_whitespace()
            .collect();
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .context("contents are not base64")?;
        let sha = v["sha"].as_str().unwrap_or_default().to_owned();
        Ok(Some((String::from_utf8(bytes).context("not UTF-8")?, sha)))
    }

    async fn documents(&self, github: &str, pr: &Pr) -> Result<Vec<Doc>> {
        let mut docs = Vec::new();
        for path in self.changed_docs(github, pr.number).await? {
            let Some((text, _)) = self.read(github, &path, &pr.branch).await? else {
                continue;
            };
            let questions = decision::parse(&text);
            if !questions.is_empty() {
                docs.push(Doc { path, questions });
            }
        }
        Ok(docs)
    }

    #[allow(clippy::too_many_arguments)]
    async fn reconcile(
        &self,
        repo: i64,
        pr: &Pr,
        doc: &Doc,
        q: &Question,
        open: usize,
        total: usize,
    ) -> Result<()> {
        let row = sqlx::query(
            "select d.inbox_item_id, i.answer from decision_items d \
             join inbox_items i on i.id = d.inbox_item_id \
             where d.repo_id = $1 and d.pr_number = $2 and d.path = $3 and d.q_id = $4",
        )
        .bind(repo)
        .bind(pr.number)
        .bind(&doc.path)
        .bind(&q.id)
        .fetch_optional(&self.pool)
        .await?;
        let (open, total) = (open as i32, total as i32);
        match row {
            None if q.is_open() && q.options.len() >= 2 => {
                self.raise(repo, pr, doc, q, open, total).await
            }
            None => Ok(()),
            Some(r) => {
                let item: i64 = r.try_get("inbox_item_id")?;
                let answer: Option<String> = r.try_get("answer")?;
                if answer.is_some() {
                    return Ok(());
                }
                match &q.decided {
                    Some(x) => self.close(item, x).await,
                    None => {
                        sqlx::query(
                            "update decision_items set open_count = $2, total_count = $3 \
                             where inbox_item_id = $1",
                        )
                        .bind(item)
                        .bind(open)
                        .bind(total)
                        .execute(&self.pool)
                        .await?;
                        Ok(())
                    }
                }
            }
        }
    }

    /// One item per (repo, PR, document, question); a second pass finds the
    /// row and does nothing.
    #[allow(clippy::too_many_arguments)]
    async fn raise(
        &self,
        repo: i64,
        pr: &Pr,
        doc: &Doc,
        q: &Question,
        open: i32,
        total: i32,
    ) -> Result<()> {
        let options: Vec<String> = q
            .options_recommended_first()
            .iter()
            .map(|o| o.letter.clone())
            .collect();
        let title = format!("{}: {}", q.id, q.text);
        let subject = subject(pr.number);
        let body = item_body(q);
        let mut tx = self.pool.begin().await?;
        let item: i64 = sqlx::query_scalar(
            "insert into inbox_items (kind, subject, title, body, options, repo_id) \
             values ('decision', $1, $2, $3, $4, $5) returning id",
        )
        .bind(&subject)
        .bind(&title)
        .bind(&body)
        .bind(&options)
        .bind(repo)
        .fetch_one(&mut *tx)
        .await?;
        let won = sqlx::query(
            "insert into decision_items \
             (inbox_item_id, repo_id, pr_number, path, q_id, open_count, total_count) \
             values ($1, $2, $3, $4, $5, $6, $7) \
             on conflict (repo_id, pr_number, path, q_id) do nothing",
        )
        .bind(item)
        .bind(repo)
        .bind(pr.number)
        .bind(&doc.path)
        .bind(&q.id)
        .bind(open)
        .bind(total)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if won == 0 {
            return Ok(tx.rollback().await?);
        }
        tx.commit().await?;
        let (n, head) = (self.notifier.clone(), format!("{subject} needs you"));
        let _ = tokio::task::spawn_blocking(move || n.notify(&head, &title)).await;
        Ok(())
    }

    /// Someone decided the question in the document: the item closes with that
    /// answer. (A decision that is not one of the item's options is added to
    /// them, so the answer stays one of the options.)
    async fn close(&self, item: i64, decided: &str) -> Result<()> {
        sqlx::query(
            "update inbox_items set \
               options = case when $2 = any (options) then options \
                              else array_append(options, $2) end, \
               answer = $2, note = 'decided on GitHub', answered_at = now() \
             where id = $1 and answer is null",
        )
        .bind(item)
        .bind(decided)
        .execute(&self.pool)
        .await?;
        sqlx::query("update decision_items set committed_at = now() where inbox_item_id = $1")
            .bind(item)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Commit the answers of this repository's answered items to the PR
    /// branch's documents. Errors come back; an item stays pending until its
    /// commit works.
    async fn commit_answers(&self, repo: i64, github: &str) -> Vec<String> {
        let rows = match sqlx::query(
            "select d.inbox_item_id, d.pr_number, d.path, d.q_id, i.answer, i.note, \
                    to_char(i.answered_at at time zone 'UTC', 'YYYY-MM-DD') as day \
             from decision_items d join inbox_items i on i.id = d.inbox_item_id \
             where d.repo_id = $1 and d.committed_at is null and i.answer is not null \
             order by d.inbox_item_id",
        )
        .bind(repo)
        .fetch_all(&self.pool)
        .await
        {
            Ok(r) => r,
            Err(e) => return vec![format!("{github}: {e}")],
        };
        let mut errors = Vec::new();
        for r in rows {
            let res: Result<()> = async {
                let item: i64 = r.try_get("inbox_item_id")?;
                let pr: i32 = r.try_get("pr_number")?;
                let path: String = r.try_get("path")?;
                let q_id: String = r.try_get("q_id")?;
                let answer: String = r.try_get("answer")?;
                let note: Option<String> = r.try_get("note")?;
                let day: String = r.try_get("day")?;
                let by = b42_inbox::store::answered_by(&self.pool, item).await?;
                self.commit_one(
                    github,
                    pr,
                    &path,
                    &q_id,
                    &answer,
                    note.as_deref(),
                    &day,
                    &by,
                )
                .await
                .with_context(|| format!("PR #{pr} {q_id}"))?;
                sqlx::query(
                    "update decision_items set committed_at = now() where inbox_item_id = $1",
                )
                .bind(item)
                .execute(&self.pool)
                .await?;
                Ok(())
            }
            .await;
            if let Err(e) = res {
                errors.push(format!("{github}: {e:#}"));
            }
        }
        errors
    }

    #[allow(clippy::too_many_arguments)]
    async fn commit_one(
        &self,
        github: &str,
        pr: i32,
        path: &str,
        q_id: &str,
        answer: &str,
        note: Option<&str>,
        day: &str,
        by: &Answered,
    ) -> Result<()> {
        let v: Value = self
            .gh
            .api("GET", &format!("repos/{github}/pulls/{pr}"), &[])
            .await
            .map_err(api_err)?;
        if v["state"] != "open" {
            anyhow::bail!("the PR is not open any more");
        }
        // An item raised before #183 was fixed: its answer is committed nowhere.
        if from_fork(&v, github) {
            eprintln!("b42d: decisions: {github}: PR #{pr} is from a fork, {q_id} not committed");
            return Ok(());
        }
        let branch = v["head"]["ref"].as_str().context("PR without head ref")?;
        let (text, sha) = self
            .read(github, path, branch)
            .await?
            .with_context(|| format!("{path} is not on {branch}"))?;
        let unconfirmed = by.unconfirmed.then_some(by.words.as_str());
        let new = match decision::decide_as(&text, q_id, answer, note, day, unconfirmed) {
            Ok(t) => t,
            // Decided on GitHub in the meantime: nothing to commit.
            Err(RewriteError::AlreadyDecided(_)) => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let content = base64::engine::general_purpose::STANDARD.encode(new);
        let message = commit_message(q_id, answer, by);
        self.gh
            .api(
                "PUT",
                &format!("repos/{github}/contents/{}", enc(path)),
                &[
                    ("message", &message),
                    ("content", &content),
                    ("sha", &sha),
                    ("branch", branch),
                ],
            )
            .await
            .map_err(api_err)?;
        Ok(())
    }
}
