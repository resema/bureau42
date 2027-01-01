//! U10 (UI design Q6 B): the open questions of decision PRs as inbox items.
//!
//! On its pass the daemon lists the open PRs labelled `decision` of every
//! registered repository, reads the markdown documents they change under
//! `docs/` and raises one inbox item (kind `decision`) per open question.
//! When the owner answers an item, the answer is committed to the PR branch's
//! document through the contents API; the PR is never merged here.
//!
//! F179: the owner keeps or undoes an answer bureau42 gave. On the PR branch
//! that is one more commit; once the PR is merged it is a new pull request
//! (`keep/<n>`, or the revert `undo/<n>` and then the question asked again).

use crate::gh::{Gh, GhError, enc};
use crate::github::GitHub;
use crate::revert::LiveReverter;
use anyhow::{Context, Result, anyhow, ensure};
use b42_auto::undo::{Containers, MergedPull, Work, carry};
use b42_bug::ports::{CodeHost, RepoRef};
use b42_inbox::decision::{self, Question, RewriteError};
use b42_inbox::{Answered, Notifier};
use b42_queue::gh::from_fork;
use b42_runner::workspace::{self, git};
use base64::Engine;
use serde_json::Value;
use sqlx::{PgPool, Row, postgres::PgRow};
use std::sync::Arc;
use tempfile::TempDir;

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
    git_base: String,
}

/// An undo starts no container of its own, so there is none to remove.
struct NoContainers;

impl Containers for NoContainers {
    async fn remove(&self, _container: &str) -> Result<()> {
        Ok(())
    }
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
    pub fn with_git_base(mut self, git_base: &str) -> DecisionSync {
        self.git_base = git_base.trim_end_matches('/').to_owned();
        self
    }

    pub fn new(pool: PgPool, gh: Gh, notifier: Arc<dyn Notifier>) -> DecisionSync {
        DecisionSync {
            pool,
            gh,
            notifier,
            git_base: "https://github.com".into(),
        }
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
            errors.extend(self.keeps(id, &github).await);
            errors.extend(self.undos(id, &github).await);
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
        // A question the owner opened again is theirs: auto mode leaves it. After a merge
        // the `undo/` branch of its pull request says the same.
        sqlx::query(
            "insert into auto_left (item_id, period, why) \
             select $1, m.period, 'the owner undid a decision on it' from auto_mode m \
             where exists (select 1 from auto_decisions d join auto_undos u \
                 on u.decision = d.number where d.thing = $2) \
             on conflict do nothing",
        )
        .bind(item)
        .bind(format!(
            "question {repo}#{} {} {}",
            pr.number, doc.path, q.id
        ))
        .execute(&mut *tx)
        .await?;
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
             and not exists (select 1 from auto_decisions a join auto_undos u \
                 on u.decision = a.number where a.item_id = i.id) \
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
        self.put(
            github,
            path,
            branch,
            &sha,
            &new,
            &commit_message(q_id, answer, by),
        )
        .await
    }

    /// One commit of `text` over the blob `sha` of `path` on `branch`.
    async fn put(
        &self,
        github: &str,
        path: &str,
        branch: &str,
        sha: &str,
        text: &str,
        message: &str,
    ) -> Result<()> {
        let content = base64::engine::general_purpose::STANDARD.encode(text);
        self.gh
            .api(
                "PUT",
                &format!("repos/{github}/contents/{}", enc(path)),
                &[
                    ("message", message),
                    ("content", &content),
                    ("sha", sha),
                    ("branch", branch),
                ],
            )
            .await
            .map_err(api_err)?;
        Ok(())
    }

    async fn pull(&self, github: &str, pr: i32) -> Result<Value> {
        self.gh
            .api("GET", &format!("repos/{github}/pulls/{pr}"), &[])
            .await
            .map_err(api_err)
    }

    /// Rewrite a document on the branch of the unmerged `pull`. A closed or forked pull
    /// request is left as it is.
    async fn rewrite_on_branch(
        &self,
        github: &str,
        pull: &Value,
        path: &str,
        message: &str,
        rewrite: impl FnOnce(&str) -> Result<String, RewriteError>,
    ) -> Result<()> {
        if pull["state"] != "open" || from_fork(pull, github) {
            return Ok(());
        }
        let branch = pull["head"]["ref"]
            .as_str()
            .context("PR without head ref")?;
        let (text, sha) = self
            .read(github, path, branch)
            .await?
            .with_context(|| format!("{path} is not on {branch}"))?;
        let new = rewrite(&text)?;
        if new != text {
            self.put(github, path, branch, &sha, &new, message).await?;
        }
        Ok(())
    }

    async fn repo_ref(&self, repo: i64) -> Result<RepoRef> {
        let (name, github, default_branch) =
            sqlx::query_as("select name, github, default_branch from repos where id = $1")
                .bind(repo)
                .fetch_one(&self.pool)
                .await?;
        Ok(RepoRef {
            id: repo,
            name,
            github,
            default_branch,
        })
    }

    /// A clone of the default branch with one commit that rewrites `path`; `apply` is a
    /// merge to bring in again first. `None` when there is nothing to commit.
    async fn prepare_change(
        &self,
        repo: &RepoRef,
        apply: Option<String>,
        path: &str,
        message: &str,
        rewrite: impl FnOnce(&str) -> Result<String, RewriteError> + Send + 'static,
    ) -> Result<Option<TempDir>> {
        let url = format!("{}/{}.git", self.git_base, repo.github);
        let base = repo.default_branch.clone();
        let (path, message) = (path.to_owned(), message.to_owned());
        tokio::task::spawn_blocking(move || {
            let tmp = tempfile::tempdir()?;
            let dir = tmp.path();
            workspace::prepare(&url, &base, dir)?;
            workspace::fetch_merge_head(&url, dir, &base)?;
            if let Some(sha) = &apply {
                ensure!(
                    sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()),
                    "invalid merge SHA"
                );
                git(dir, &["cherry-pick", "--no-commit", "-m", "1", sha])?;
            }
            let file = dir.join(&path);
            if apply.is_none() && !file.exists() {
                return Ok(None);
            }
            // A link in the repository must not lead the write out of the clone.
            ensure!(
                file.canonicalize()?.starts_with(dir.canonicalize()?),
                "{path} leads out of the repository"
            );
            let text = std::fs::read_to_string(&file)?;
            let new = rewrite(&text)?;
            if apply.is_none() && new == text {
                return Ok(None);
            }
            std::fs::write(&file, new)?;
            git(dir, &["add", "--", &path])?;
            git(
                dir,
                &[
                    "-c",
                    "user.name=bureau42",
                    "-c",
                    "user.email=bureau42@localhost",
                    "commit",
                    "-m",
                    &message,
                ],
            )?;
            anyhow::Ok(Some(tmp))
        })
        .await?
    }

    /// Push the clone `dir` to bureau42's own `branch` and open its pull request. Forced, so
    /// that a pass after a half-done one gets through.
    async fn publish(
        &self,
        repo: &RepoRef,
        dir: &TempDir,
        branch: &str,
        title: &str,
    ) -> Result<i32> {
        ensure!(
            branch != repo.default_branch,
            "cannot push to the default branch"
        );
        let host = GitHub::new(self.gh.clone(), &self.git_base);
        host.push_branch(repo, dir.path(), branch, true).await?;
        host.open_pr(repo, branch, title, title).await
    }

    /// Remove the unconfirmed mark of the questions the owner kept.
    async fn keeps(&self, repo: i64, github: &str) -> Vec<String> {
        let rows = match sqlx::query(
            "select a.number, d.pr_number, d.path, d.q_id from auto_decisions a \
             join decision_items d on d.inbox_item_id = a.item_id \
             where d.repo_id = $1 and a.item_case = 'question' and a.unmark_asked \
             order by a.number",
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
            if let Err(e) = self.keep_one(repo, github, &r).await {
                errors.push(format!("{github}: keep: {e:#}"));
            }
        }
        errors
    }

    async fn keep_one(&self, repo: i64, github: &str, r: &PgRow) -> Result<()> {
        let decision: i64 = r.try_get("number")?;
        let pr: i32 = r.try_get("pr_number")?;
        let path: String = r.try_get("path")?;
        let q_id: String = r.try_get("q_id")?;
        let message = format!("{q_id}: decision {decision} kept by the owner");
        let pull = self.pull(github, pr).await?;
        if pull["merged"] == true {
            let target = self.repo_ref(repo).await?;
            let q = q_id.clone();
            let change = self
                .prepare_change(&target, None, &path, &message, move |t| {
                    decision::confirm(t, &q)
                })
                .await?;
            if let Some(dir) = change {
                let branch = format!("keep/{decision}");
                let keep = self.publish(&target, &dir, &branch, &message).await?;
                sqlx::query(
                    "insert into queue_entries (repo_id, pr_number, branch, state) \
                     values ($1, $2, $3, 'queued') on conflict do nothing",
                )
                .bind(repo)
                .bind(keep)
                .bind(&branch)
                .execute(&self.pool)
                .await?;
            }
        } else {
            self.rewrite_on_branch(github, &pull, &path, &message, |t| {
                decision::confirm(t, &q_id)
            })
            .await?;
        }
        sqlx::query("update auto_decisions set unmark_asked = false where number = $1")
            .bind(decision)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Open again the questions whose answer the owner undid. The row of the answered item
    /// in `decision_items` stays until that is done.
    async fn undos(&self, repo: i64, github: &str) -> Vec<String> {
        let rows = match sqlx::query(
            "select u.decision, u.state, a.answer, d.inbox_item_id, d.pr_number, d.path, \
                    d.q_id, i.body \
             from auto_undos u join auto_decisions a on a.number = u.decision \
             join decision_items d on d.inbox_item_id = a.item_id \
             join inbox_items i on i.id = d.inbox_item_id \
             where d.repo_id = $1 and a.item_case = 'question' \
             and u.state in ('requested', 'reverting', 'done') order by u.decision",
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
            if let Err(e) = self.undo_one(repo, github, &r).await {
                errors.push(format!("{github}: undo: {e:#}"));
            }
        }
        errors
    }

    async fn undo_one(&self, repo: i64, github: &str, r: &PgRow) -> Result<()> {
        let decision: i64 = r.try_get("decision")?;
        let state: String = r.try_get("state")?;
        let answer: String = r.try_get("answer")?;
        let item: i64 = r.try_get("inbox_item_id")?;
        let pr: i32 = r.try_get("pr_number")?;
        let path: String = r.try_get("path")?;
        let q_id: String = r.try_get("q_id")?;
        let body: String = r.try_get("body")?;
        // The item's body says which rows were recommended before the answer.
        let recommended = body
            .lines()
            .any(|l| l.starts_with(&format!("{answer}  ")) && l.ends_with(" (recommended)"))
            .then_some(answer);
        let message = format!("{q_id}: opened again, the owner undid decision {decision}");
        let q = q_id.clone();
        let reopen = move |t: &str| decision::reopen(t, &q, recommended.as_deref());

        let pull = self.pull(github, pr).await?;
        if pull["merged"] != true {
            self.rewrite_on_branch(github, &pull, &path, &message, reopen)
                .await?;
            sqlx::query("update auto_undos set state = 'done' where decision = $1")
                .bind(decision)
                .execute(&self.pool)
                .await?;
        } else {
            let sha = pull["merge_commit_sha"]
                .as_str()
                .context("merged pull request without its merge commit")?;
            let target = self.repo_ref(repo).await?;
            if state != "done" {
                let work = Work {
                    merged: vec![MergedPull {
                        number: pr,
                        sha: sha.to_owned(),
                    }],
                    ..Work::default()
                };
                let host = GitHub::new(self.gh.clone(), &self.git_base);
                let reverter = LiveReverter::from_host(&host, &target, &self.pool, &self.git_base);
                carry(&self.pool, repo, decision, &work, &NoContainers, &reverter).await?;
                let now: String =
                    sqlx::query_scalar("select state from auto_undos where decision = $1")
                        .bind(decision)
                        .fetch_one(&self.pool)
                        .await?;
                // The revert waits for the queue, or it is the owner's to complete.
                if now != "done" {
                    return Ok(());
                }
            }
            // The change once more, with the question open, on a pull request of its own.
            // Its `undo/` name keeps bureau42 from answering it.
            let dir = self
                .prepare_change(&target, Some(sha.to_owned()), &path, &message, reopen)
                .await?
                .context("nothing to ask again")?;
            let branch = format!("undo/{decision}-question");
            let fresh = self.publish(&target, &dir, &branch, &message).await?;
            self.gh
                .api(
                    "POST",
                    &format!("repos/{github}/issues/{fresh}/labels"),
                    &[("labels[]", LABEL)],
                )
                .await
                .map_err(api_err)?;
        }
        // Without its row the next pass raises the open question as a new item.
        sqlx::query("delete from decision_items where inbox_item_id = $1")
            .bind(item)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
