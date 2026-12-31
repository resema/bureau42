//! `IssueForge` and `CodeHost` over `gh api` (REST) and `git`.

use crate::excerpt::excerpt;
use crate::gh::{Gh, enc};
use anyhow::{Context, Result, anyhow, bail};
use async_trait::async_trait;
use b42_bug::junit::{parse_junit, parse_junit_cases};
use b42_bug::policy::Policy;
use b42_bug::ports::*;
use b42_gh::limit::{git_output, git_output_async};
use b42_inbox::Notifier;
use b42_queue::gh::{not_started, parse_check_runs, parse_pr, restart_ci};
use b42_queue::{CheckStatus, PrState};
use b42_runner::trusted::Trusted;
use b42_runner::workspace;
use base64::Engine;
use serde_json::Value;
use sqlx::PgPool;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The artifact the CI of a repository uploads its JUnit report as.
pub const JUNIT_ARTIFACT: &str = "junit";

pub struct GitHub {
    pub gh: Gh,
    /// Where git pushes to: `<git_base>/<owner/name>.git`.
    pub git_base: String,
    /// Where the owner hears of an issue left alone (#183); silent without it.
    pub inbox: Option<(PgPool, Arc<dyn Notifier>)>,
}

impl Default for GitHub {
    fn default() -> Self {
        GitHub {
            gh: Gh::default(),
            git_base: "https://github.com".into(),
            inbox: None,
        }
    }
}

/// The body edits of an issue, the renames of its title and the times its labels were set.
/// REST's issue events do not record body edits, so this is GraphQL.
const EDITS_QUERY: &str = "query($id: ID!) { node(id: $id) { ... on Issue { \
    lastEditedAt editor { login } \
    userContentEdits(first: 100) { pageInfo { hasNextPage } nodes { editedAt editor { login } } } \
    timelineItems(itemTypes: [LABELED_EVENT], last: 100) { \
    nodes { ... on LabeledEvent { createdAt label { name } } } } \
    renames: timelineItems(itemTypes: [RENAMED_TITLE_EVENT], last: 100) { \
    pageInfo { hasPreviousPage } \
    nodes { ... on RenamedTitleEvent { createdAt actor { login } } } } } } }";

/// Whether someone but `owner` edited the body or renamed the title after `label` was last
/// set, by the answer to [`EDITS_QUERY`]. An edit of an unknown account counts, and so does
/// every edit when no setting of the label shows, or when the edits or renames do not fit
/// one page.
fn edited_by_others(v: &Value, label: &str, owner: &str) -> Result<bool> {
    let issue = &v["data"]["node"];
    let edits = issue["userContentEdits"]["nodes"]
        .as_array()
        .context("issue answer without its edits")?;
    let renames = issue["renames"]["nodes"]
        .as_array()
        .context("issue answer without its renames")?;
    if issue["userContentEdits"]["pageInfo"]["hasNextPage"] == true
        || issue["renames"]["pageInfo"]["hasPreviousPage"] == true
    {
        return Ok(true);
    }
    // GitHub's times are all `YYYY-MM-DDTHH:MM:SSZ`: they compare as text.
    let set_at = issue["timelineItems"]["nodes"]
        .as_array()
        .context("issue answer without its timeline")?
        .iter()
        .filter(|e| {
            e["label"]["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(label))
        })
        .filter_map(|e| e["createdAt"].as_str())
        .max()
        .unwrap_or_default();
    let other = |at: &Value, editor: &Value| {
        at.as_str().is_some_and(|at| at >= set_at)
            && !editor["login"]
                .as_str()
                .is_some_and(|l| l.eq_ignore_ascii_case(owner))
    };
    Ok(other(&issue["lastEditedAt"], &issue["editor"])
        || edits.iter().any(|e| other(&e["editedAt"], &e["editor"]))
        || renames.iter().any(|r| other(&r["createdAt"], &r["actor"])))
}

/// Whether the latest rename of an issue's title was `owner`'s, or there was none.
/// A rename by an unknown actor is not the owner's.
fn renamed_by_owner(v: &Value, owner: &str) -> Result<bool> {
    let renames = v["data"]["repository"]["issue"]["timelineItems"]["nodes"]
        .as_array()
        .context("issue answer without its renames")?;
    Ok(renames.last().is_none_or(|r| {
        r["actor"]["login"]
            .as_str()
            .is_some_and(|l| l.eq_ignore_ascii_case(owner))
    }))
}

/// `git push` with `gh` as credential helper, so no git config changes.
pub fn push_args(url: &str, branch: &str, force: bool) -> Vec<String> {
    let mut a: Vec<String> = [
        "-c",
        "credential.helper=",
        "-c",
        "credential.helper=!gh auth git-credential",
        "push",
    ]
    .map(String::from)
    .into();
    if force {
        a.push("--force".into());
    }
    a.push(url.into());
    a.push(format!("HEAD:refs/heads/{branch}"));
    a
}

/// The files a merge of `branch` and `base` leaves in conflict, tried in a clone of our own.
fn conflicting_files(url: &str, base: &str, branch: &str) -> Result<Vec<String>> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("repo");
    workspace::prepare(url, base, &dir)?;
    let head = workspace::fetch_merge_head(url, &dir, branch)?;
    let mut cmd = std::process::Command::new("git");
    cmd.arg("-C").arg(&dir).args([
        "merge-tree",
        "--write-tree",
        "--name-only",
        "--no-messages",
        "-z",
        "HEAD",
        &head,
    ]);
    let out = git_output(&mut cmd, "merge-tree", None)?;
    // 0: a clean merge; 1: conflicts, listed after the tree's id.
    if !matches!(out.status.code(), Some(0 | 1)) {
        bail!(
            "git merge-tree failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .skip(1)
        .filter(|f| !f.is_empty())
        .map(str::to_owned)
        .collect())
}

fn all_xml(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            all_xml(&p, out);
        } else if p.extension().is_some_and(|x| x == "xml") {
            out.push(p);
        }
    }
}

impl GitHub {
    /// Open issues (not pull requests) with `label` that the repository's owner wrote, and
    /// whose title and body nobody else changed since the label was set (#183). A field
    /// GitHub leaves out means "not the owner's" (#210).
    async fn open_issues(&self, repo: &RepoRef, label: &str) -> Result<Vec<Issue>> {
        let v = self
            .api(
                "GET",
                &format!(
                    "repos/{}/issues?labels={label}&state=open&per_page=100",
                    repo.github
                ),
                &[],
            )
            .await?;
        // ASSUMPTION: bureau42 runs as the account that owns `owner/name`.
        let owner = repo.github.split('/').next().unwrap_or_default();
        let mut out = Vec::new();
        // The issues API lists pull requests too.
        for i in v
            .as_array()
            .into_iter()
            .flatten()
            .filter(|i| i.get("pull_request").is_none())
        {
            let Some(number) = i["number"].as_i64().and_then(|n| i32::try_from(n).ok()) else {
                continue;
            };
            let Some(title) = i["title"].as_str() else {
                continue;
            };
            // GitHub sends `user` with every issue, null when the account is gone.
            let author = i["user"]["login"].as_str();
            if !author.is_some_and(|a| a.eq_ignore_ascii_case(owner)) {
                let why = format!("written by {}", author.unwrap_or("a deleted account"));
                self.left_alone(repo, number, "not the owner's", &why).await;
                continue;
            }
            // GitHub sends `node_id` with every issue.
            let Some(id) = i["node_id"].as_str() else {
                let why = "GitHub sent no id for it, so its edits cannot be checked";
                self.left_alone(repo, number, "not the owner's", why).await;
                continue;
            };
            let edits = self
                .api("POST", "graphql", &[("query", EDITS_QUERY), ("id", id)])
                .await?;
            if edited_by_others(&edits, label, owner)? {
                let why = format!(
                    "its title or body was changed by another account after the label \
                     `{label}` was set. To accept them as they are now, remove the label \
                     and set it again"
                );
                self.left_alone(repo, number, "changed by another", &why)
                    .await;
                continue;
            }
            out.push(Issue {
                number,
                title: title.to_owned(),
                body: i["body"].as_str().unwrap_or_default().to_owned(),
            });
        }
        Ok(out)
    }

    /// Tell the owner, once per issue and `reason`, that an issue is left alone. The issue's
    /// own text stays out of the item. A failure is logged; the next pass tries again.
    async fn left_alone(&self, repo: &RepoRef, issue: i32, reason: &str, why: &str) {
        let Some((pool, notifier)) = &self.inbox else {
            return;
        };
        let subject = format!("issue #{issue}");
        let title = format!("Issue #{issue} is left alone: {reason}");
        let body = format!(
            "bureau42 starts no work for https://github.com/{}/issues/{issue}: {why}.",
            repo.github
        );
        let added: Result<bool> = async {
            let mut tx = pool.begin().await?;
            // The bug and the feature intake may see one issue at the same time.
            sqlx::query(
                "select pg_advisory_xact_lock(hashtext(current_schema() || ':left-alone'), $1)",
            )
            .bind(repo.id as i32)
            .execute(&mut *tx)
            .await?;
            let rows = sqlx::query(
                "insert into inbox_items (kind, subject, title, body, options, repo_id) \
                 select 'exception', $1, $2, $3, '{ok}', $4 where not exists \
                 (select 1 from inbox_items where repo_id = $4 and subject = $1 and title = $2)",
            )
            .bind(&subject)
            .bind(&title)
            .bind(&body)
            .bind(repo.id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            tx.commit().await?;
            Ok(rows == 1)
        }
        .await;
        match added {
            Ok(true) => {
                let (n, head) = (notifier.clone(), format!("{subject} needs you"));
                let _ = tokio::task::spawn_blocking(move || n.notify(&head, &title)).await;
            }
            Ok(false) => {}
            Err(e) => eprintln!("b42d: {}: {title}: {e:#}", repo.github),
        }
    }

    /// Close the issue as completed.
    async fn complete(&self, repo: &RepoRef, issue: i32) -> Result<()> {
        self.api(
            "PATCH",
            &format!("repos/{}/issues/{issue}", repo.github),
            &[("state", "closed"), ("state_reason", "completed")],
        )
        .await?;
        Ok(())
    }

    /// Whether the issue has a comment with exactly this text.
    async fn has_comment(&self, repo: &RepoRef, issue: i32, body: &str) -> Result<bool> {
        for page in 1.. {
            let path = format!(
                "repos/{}/issues/{issue}/comments?per_page=100&page={page}",
                repo.github
            );
            let v = self.api("GET", &path, &[]).await?;
            let comments = v.as_array().context("comments answer is no list")?;
            if comments.iter().any(|c| c["body"].as_str() == Some(body)) {
                return Ok(true);
            }
            if comments.len() < 100 {
                break;
            }
        }
        Ok(false)
    }

    pub fn new(gh: Gh, git_base: &str) -> GitHub {
        GitHub {
            gh,
            git_base: git_base.trim_end_matches('/').to_owned(),
            inbox: None,
        }
    }

    /// Raise the Inbox items of issues left alone in `pool`.
    pub fn telling(mut self, pool: PgPool, notifier: Arc<dyn Notifier>) -> GitHub {
        self.inbox = Some((pool, notifier));
        self
    }

    async fn api(&self, method: &str, path: &str, f: &[(&str, &str)]) -> Result<Value> {
        self.gh.api(method, path, f).await.map_err(|e| anyhow!(e))
    }

    /// Text and blob sha of the file `path` at `git_ref`, `None` when absent.
    async fn contents(
        &self,
        repo: &RepoRef,
        git_ref: &str,
        path: &str,
    ) -> Result<Option<(String, String)>> {
        let p = format!(
            "repos/{}/contents/{}?ref={}",
            repo.github,
            enc(path),
            enc(git_ref)
        );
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
        let text = String::from_utf8(bytes).context("file is not UTF-8")?;
        let sha = v["sha"].as_str().unwrap_or_default().to_owned();
        Ok(Some((text, sha)))
    }

    /// CI of `sha`: check-runs; on a failure, the workflow run's JUnit
    /// artifact and the excerpt of its failed log.
    /// `lane`: `sha` is on a branch a lane pushed, where the repository's required checks
    /// hold (SYS-63).
    async fn ci(&self, repo: &RepoRef, sha: &str, lane: bool) -> Result<CiStatus> {
        let g = &repo.github;
        let v = self
            .api(
                "GET",
                &format!("repos/{g}/commits/{sha}/check-runs?per_page=100"),
                &[],
            )
            .await?;
        let mut status = parse_check_runs(&v, &[]);
        if lane && status == CheckStatus::Success {
            let toml = self
                .read_file(repo, &repo.default_branch, "bureau42.toml")
                .await?;
            status = parse_check_runs(&v, &Policy::from_toml(toml.as_deref())?.checks);
        }
        match status {
            CheckStatus::Pending => Ok(CiStatus::Pending),
            CheckStatus::Success => Ok(CiStatus::Success {
                url: v["check_runs"][0]["html_url"].as_str().map_or_else(
                    || format!("https://github.com/{g}/commit/{sha}"),
                    String::from,
                ),
            }),
            CheckStatus::Failure(names) => match not_started(&self.gh, g, &v).await? {
                Some(n) => Ok(CiStatus::NotStarted {
                    url: n.url,
                    reason: n.reason,
                }),
                None => self.failure(repo, sha, &names).await,
            },
        }
    }

    /// Download the JUnit artifact of the workflow run `id` into `into`; its XML files.
    async fn junit(&self, github: &str, id: &str, into: &Path) -> Result<Vec<PathBuf>> {
        let dir = into.display().to_string();
        self.gh
            .run(&[
                "run",
                "download",
                id,
                "-R",
                github,
                "-n",
                JUNIT_ARTIFACT,
                "-D",
                &dir,
            ])
            .await
            .map_err(|e| anyhow!(e))?;
        let mut files = Vec::new();
        all_xml(into, &mut files);
        files.sort();
        Ok(files)
    }

    /// The test cases of the JUnit reports of the workflow runs of `sha` that ended with one of
    /// `conclusions`. One report
    /// that cannot be read spoils the whole answer.
    async fn report(
        &self,
        repo: &RepoRef,
        sha: &str,
        conclusions: &[&str],
    ) -> Result<Result<Vec<TestCase>, String>> {
        let g = &repo.github;
        let v = self
            .api(
                "GET",
                &format!("repos/{g}/actions/runs?head_sha={sha}&per_page=20"),
                &[],
            )
            .await?;
        let mut cases = Vec::new();
        let mut reports = 0;
        for run in v["workflow_runs"].as_array().into_iter().flatten() {
            if !conclusions.contains(&run["conclusion"].as_str().unwrap_or_default()) {
                continue;
            }
            let id = run["id"]
                .as_i64()
                .context("workflow run without id")?
                .to_string();
            let tmp = tempfile::tempdir()?;
            let files = match self.junit(g, &id, tmp.path()).await {
                Ok(f) => f,
                // A workflow that runs no tests uploads none.
                Err(e) => {
                    eprintln!("b42d: no junit artifact for run {id}: {e:#}");
                    continue;
                }
            };
            for f in files {
                let parsed = std::fs::read_to_string(&f)
                    .map_err(anyhow::Error::from)
                    .and_then(|x| parse_junit_cases(&x));
                match parsed {
                    Ok(mut c) => cases.append(&mut c),
                    Err(e) => {
                        return Ok(Err(format!(
                            "the JUnit report of run {id} is unreadable: {e:#}"
                        )));
                    }
                }
                reports += 1;
            }
        }
        if reports == 0 {
            let which = if conclusions == ["success"] {
                "successful"
            } else {
                "finished"
            };
            return Ok(Err(format!(
                "no {which} CI run of {sha} has a `{JUNIT_ARTIFACT}` artifact with a report"
            )));
        }
        Ok(Ok(cases))
    }

    async fn failure(&self, repo: &RepoRef, sha: &str, names: &[String]) -> Result<CiStatus> {
        let g = &repo.github;
        let v = self
            .api(
                "GET",
                &format!("repos/{g}/actions/runs?head_sha={sha}&per_page=20"),
                &[],
            )
            .await?;
        let runs = v["workflow_runs"].as_array().cloned().unwrap_or_default();
        let run = runs
            .iter()
            .find(|r| r["conclusion"].as_str() == Some("failure"))
            .or(runs.first());
        let Some(run) = run else {
            return Ok(CiStatus::Failure {
                url: format!("https://github.com/{g}/commit/{sha}/checks"),
                failed: vec![],
                log: format!("Failing checks: {}", names.join(", ")),
            });
        };
        let id = run["id"]
            .as_i64()
            .context("workflow run without id")?
            .to_string();
        let url = run["html_url"].as_str().unwrap_or_default().to_owned();

        let mut failed = Vec::new();
        let tmp = tempfile::tempdir()?;
        match self.junit(g, &id, tmp.path()).await {
            Ok(files) => {
                for f in files {
                    match std::fs::read_to_string(&f).map(|x| parse_junit(&x)) {
                        Ok(Ok(mut t)) => failed.append(&mut t),
                        Ok(Err(e)) => eprintln!("b42d: junit {}: {e:#}", f.display()),
                        Err(e) => eprintln!("b42d: junit {}: {e}", f.display()),
                    }
                }
            }
            // A run without the artifact (it died before the tests) has none.
            Err(e) => eprintln!("b42d: no junit artifact for run {id}: {e:#}"),
        }
        let log = match self
            .gh
            .run(&["run", "view", &id, "-R", g, "--log-failed"])
            .await
        {
            Ok(l) => excerpt(&l),
            Err(e) => {
                eprintln!("b42d: no log for run {id}: {e}");
                String::new()
            }
        };
        Ok(CiStatus::Failure { url, failed, log })
    }
}

#[async_trait]
impl b42_feature::monitor::MainWatch for GitHub {
    async fn head_sha(&self, repo: &RepoRef) -> Result<String> {
        let v = self
            .api(
                "GET",
                &format!(
                    "repos/{}/commits/{}",
                    repo.github,
                    enc(&repo.default_branch)
                ),
                &[],
            )
            .await?;
        Ok(v["sha"]
            .as_str()
            .context("commit answer without sha")?
            .to_owned())
    }

    /// Re-runs the workflow runs `sha` has on the default branch: no change to the repository's
    /// workflows is needed. GitHub refuses a run older than 30 days.
    async fn rerun_ci(&self, repo: &RepoRef, sha: &str) -> Result<Result<(), String>> {
        let g = &repo.github;
        let v = self
            .api(
                "GET",
                &format!(
                    "repos/{g}/actions/runs?head_sha={sha}&branch={}&per_page=20",
                    enc(&repo.default_branch)
                ),
                &[],
            )
            .await?;
        let runs = v["workflow_runs"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        if runs.is_empty() {
            return Ok(Err(format!(
                "no CI run of {sha} on {} to run again",
                repo.default_branch
            )));
        }
        // A run still going on is the daily run already.
        for run in runs.iter().filter(|r| r["status"] == "completed") {
            let id = run["id"].as_i64().context("workflow run without id")?;
            let path = format!("repos/{g}/actions/runs/{id}/rerun");
            match self.gh.api("POST", &path, &[]).await {
                Ok(_) => {}
                // 403: too old, too many attempts, or no right to; asking again will not help.
                Err(e) if matches!(e.http, Some(403 | 422)) => {
                    return Ok(Err(e.to_string()));
                }
                Err(e) => return Err(anyhow!(e)),
            }
        }
        Ok(Ok(()))
    }
}

#[async_trait]
impl IssueForge for GitHub {
    async fn closed_as(&self, repo: &RepoRef, issue: i32) -> Result<Option<Closed>> {
        let v = self
            .api("GET", &format!("repos/{}/issues/{issue}", repo.github), &[])
            .await?;
        if v["state"].as_str().context("issue answer without state")? != "closed" {
            return Ok(None);
        }
        // ASSUMPTION: an issue closed without a reason (an old one) counts as completed,
        // and a reason that is not known here as not planned.
        Ok(Some(match v["state_reason"].as_str() {
            Some("completed") | None => Closed::Completed,
            Some("duplicate") => Closed::Duplicate,
            Some(_) => Closed::NotPlanned,
        }))
    }

    async fn open_bugs(&self, repo: &RepoRef) -> Result<Vec<Issue>> {
        self.open_issues(repo, "bug").await
    }

    async fn intake_bugs(&self, _repo: &RepoRef) -> Result<Vec<Issue>> {
        todo!()
    }

    async fn create_bug(&self, repo: &RepoRef, title: &str, body: &str) -> Result<i32> {
        let v = self
            .api(
                "POST",
                &format!("repos/{}/issues", repo.github),
                &[("title", title), ("body", body), ("labels[]", "bug")],
            )
            .await?;
        v["number"]
            .as_i64()
            .and_then(|n| i32::try_from(n).ok())
            .context("new issue without a number")
    }

    async fn comment(&self, repo: &RepoRef, issue: i32, body: &str) -> Result<()> {
        self.api(
            "POST",
            &format!("repos/{}/issues/{issue}/comments", repo.github),
            &[("body", body)],
        )
        .await?;
        Ok(())
    }

    async fn close(&self, repo: &RepoRef, issue: i32, comment: &str) -> Result<()> {
        self.comment(repo, issue, comment).await?;
        self.complete(repo, issue).await
    }

    async fn close_once(&self, repo: &RepoRef, issue: i32, comment: &str) -> Result<()> {
        if self.has_comment(repo, issue, comment).await? {
            self.complete(repo, issue).await
        } else {
            self.close(repo, issue, comment).await
        }
    }

    async fn issue_closed(&self, repo: &RepoRef, issue: i32) -> Result<bool> {
        let v = self
            .api("GET", &format!("repos/{}/issues/{issue}", repo.github), &[])
            .await?;
        Ok(v["state"] == "closed")
    }
}

#[async_trait]
impl CodeHost for GitHub {
    async fn read_file(&self, repo: &RepoRef, git_ref: &str, path: &str) -> Result<Option<String>> {
        Ok(self
            .contents(repo, git_ref, path)
            .await?
            .map(|(text, _)| text))
    }

    async fn commit_file(
        &self,
        repo: &RepoRef,
        branch: &str,
        path: &str,
        read: &str,
        text: &str,
        message: &str,
    ) -> Result<()> {
        let Some((now, blob)) = self.contents(repo, branch, path).await? else {
            bail!("{path} is gone from {branch}");
        };
        if now != read {
            bail!("{path} on {branch} changed since it was read");
        }
        let content = base64::engine::general_purpose::STANDARD.encode(text);
        // GitHub refuses the commit when the file is no longer the blob `sha`.
        self.api(
            "PUT",
            &format!("repos/{}/contents/{}", repo.github, enc(path)),
            &[
                ("message", message),
                ("content", &content),
                ("sha", &blob),
                ("branch", branch),
            ],
        )
        .await?;
        Ok(())
    }

    async fn list_dir(&self, repo: &RepoRef, git_ref: &str, dir: &str) -> Result<Vec<String>> {
        let p = format!(
            "repos/{}/contents/{}?ref={}",
            repo.github,
            enc(dir.trim_end_matches('/')),
            enc(git_ref)
        );
        let Some(v) = self.gh.api_opt(&p).await? else {
            return Ok(Vec::new());
        };
        Ok(v.as_array()
            .map(|a| {
                a.iter()
                    .filter(|e| e["type"] == "file")
                    .filter_map(|e| e["name"].as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default())
    }

    async fn pr_files(&self, repo: &RepoRef, pr: i32) -> Result<Vec<String>> {
        let mut out = Vec::new();
        // The API lists at most 3000 files, 100 a page.
        for page in 1..=30 {
            let p = format!(
                "repos/{}/pulls/{pr}/files?per_page=100&page={page}",
                repo.github
            );
            let Some(v) = self.gh.api_opt(&p).await? else {
                break;
            };
            let files = v.as_array().map(Vec::as_slice).unwrap_or_default();
            out.extend(
                files
                    .iter()
                    .filter_map(|e| e["filename"].as_str().map(str::to_owned)),
            );
            if files.len() < 100 {
                break;
            }
        }
        Ok(out)
    }

    async fn conflict_files(&self, repo: &RepoRef, branch: &str) -> Result<Vec<String>> {
        let url = format!("{}/{}.git", self.git_base, repo.github);
        let (base, branch) = (repo.default_branch.clone(), branch.to_owned());
        tokio::task::spawn_blocking(move || conflicting_files(&url, &base, &branch)).await?
    }

    async fn push_branch(
        &self,
        repo: &RepoRef,
        dir: &Path,
        branch: &str,
        force: bool,
    ) -> Result<String> {
        let url = format!("{}/{}.git", self.git_base, repo.github);
        // `dir` is the agent's clone: push from a repository of our own (SYS-61).
        let repo = Trusted::of(dir)?;
        let head = repo.git(&["rev-parse", "HEAD"])?;
        let mut push = repo.command();
        push.args(push_args(&url, branch, force));
        let out = git_output_async(push, &format!("push of {branch}")).await?;
        if !out.status.success() {
            bail!(
                "git push of {branch} failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Ok(head)
    }

    async fn pr_head_sha(&self, repo: &RepoRef, pr: i32) -> Result<String> {
        let v = self
            .api("GET", &format!("repos/{}/pulls/{pr}", repo.github), &[])
            .await?;
        Ok(v["head"]["sha"]
            .as_str()
            .context("pull request answer without head sha")?
            .to_owned())
    }

    async fn main_head(&self, repo: &RepoRef) -> Result<String> {
        b42_feature::monitor::MainWatch::head_sha(self, repo).await
    }

    async fn ci_status(&self, repo: &RepoRef, sha: &str) -> Result<CiStatus> {
        self.ci(repo, sha, true).await
    }

    async fn ci_tests(&self, repo: &RepoRef, sha: &str) -> Result<Result<Vec<TestCase>, String>> {
        self.report(repo, sha, &["success"]).await
    }

    async fn test_report(&self, repo: &RepoRef, sha: &str) -> Result<Report> {
        let v = self
            .api(
                "GET",
                &format!(
                    "repos/{}/commits/{sha}/check-runs?per_page=100",
                    repo.github
                ),
                &[],
            )
            .await?;
        match parse_check_runs(&v, &[]) {
            CheckStatus::Pending => return Ok(Report::Pending),
            CheckStatus::Failure(_) => {
                if let Some(n) = not_started(&self.gh, &repo.github, &v).await? {
                    return Ok(Report::NotStarted {
                        url: n.url,
                        reason: n.reason,
                    });
                }
            }
            CheckStatus::Success => {}
        }
        Ok(
            match self.report(repo, sha, &["success", "failure"]).await? {
                Ok(cases) => Report::Cases(cases),
                Err(why) => Report::Missing(why),
            },
        )
    }

    async fn parent_sha(&self, repo: &RepoRef, sha: &str) -> Result<String> {
        let v = self
            .api("GET", &format!("repos/{}/commits/{sha}", repo.github), &[])
            .await?;
        Ok(v["parents"][0]["sha"]
            .as_str()
            .context("commit answer without a parent")?
            .to_owned())
    }

    async fn open_pr(&self, repo: &RepoRef, branch: &str, title: &str, body: &str) -> Result<i32> {
        let g = &repo.github;
        let made = self
            .gh
            .api(
                "POST",
                &format!("repos/{g}/pulls"),
                &[
                    ("title", title),
                    ("head", branch),
                    ("base", &repo.default_branch),
                    ("body", body),
                ],
            )
            .await;
        match made {
            Ok(v) => Ok(i32::try_from(
                v["number"].as_i64().context("pull without number")?,
            )?),
            Err(e) if e.http == Some(422) && e.to_string().contains("already exists") => {
                // An earlier attempt opened it: use that one.
                let owner = g.split('/').next().unwrap_or_default();
                let v = self
                    .api(
                        "GET",
                        &format!("repos/{g}/pulls?head={owner}:{}&state=open", enc(branch)),
                        &[],
                    )
                    .await?;
                let n = v[0]["number"]
                    .as_i64()
                    .context("no open pull request found")?;
                Ok(i32::try_from(n)?)
            }
            Err(e) => Err(anyhow!(e)),
        }
    }

    async fn edit_pr_body(&self, repo: &RepoRef, pr: i32, body: &str) -> Result<()> {
        self.api(
            "PATCH",
            &format!("repos/{}/pulls/{pr}", repo.github),
            &[("body", body)],
        )
        .await?;
        Ok(())
    }

    async fn open_pr_of(&self, repo: &RepoRef, branch: &str) -> Result<Option<i32>> {
        let g = &repo.github;
        let owner = g.split('/').next().unwrap_or_default();
        let v = self
            .api(
                "GET",
                &format!("repos/{g}/pulls?head={owner}:{}&state=open", enc(branch)),
                &[],
            )
            .await?;
        v[0]["number"]
            .as_i64()
            .map(|n| i32::try_from(n).context("pull request number out of range"))
            .transpose()
    }

    async fn branch_commits(&self, repo: &RepoRef, branch: &str) -> Result<Vec<BranchCommit>> {
        let mut out = Vec::new();
        // The compare answer lists at most 250 commits, 100 a page.
        for page in 1..=3 {
            let p = format!(
                "repos/{}/compare/{}...{}?per_page=100&page={page}",
                repo.github,
                enc(&repo.default_branch),
                enc(branch)
            );
            let v = match self.gh.api("GET", &p, &[]).await {
                Ok(v) => v,
                Err(e) if e.http == Some(404) => {
                    // No such branch: nothing on it. A 404 for a branch that is there
                    // (no common ancestor) stays an error.
                    let r = format!("repos/{}/git/ref/heads/{}", repo.github, enc(branch));
                    if self.gh.api_opt(&r).await?.is_none() {
                        break;
                    }
                    return Err(anyhow!(e));
                }
                Err(e) => return Err(anyhow!(e)),
            };
            let commits = v["commits"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default();
            out.extend(commits.iter().filter_map(|c| {
                Some(BranchCommit {
                    message: c["commit"]["message"].as_str()?.to_owned(),
                    merge: c["parents"].as_array().is_some_and(|p| p.len() > 1),
                })
            }));
            if commits.len() < 100 {
                break;
            }
        }
        Ok(out)
    }

    async fn pr_merge_sha(&self, repo: &RepoRef, pr: i32) -> Result<Option<String>> {
        let v = self
            .api("GET", &format!("repos/{}/pulls/{pr}", repo.github), &[])
            .await?;
        Ok(match parse_pr(&v)?.state {
            PrState::Merged { sha } => Some(sha),
            _ => None,
        })
    }

    async fn main_ci_status(&self, repo: &RepoRef, sha: &str) -> Result<CiStatus> {
        self.ci(repo, sha, false).await
    }

    async fn restart_ci(&self, repo: &RepoRef, sha: &str) -> Result<()> {
        restart_ci(&self.gh, &repo.github, sha).await
    }
}

#[async_trait]
impl b42_feature::FeatureForge for GitHub {
    async fn open_features(&self, repo: &RepoRef) -> Result<Vec<Issue>> {
        self.open_issues(repo, "feature").await
    }

    async fn title_by_owner(&self, repo: &RepoRef, number: i32) -> Result<bool> {
        let (owner, name) = repo
            .github
            .split_once('/')
            .context("repository without an owner")?;
        let query = format!(
            "query($owner: String!, $name: String!) {{ \
             repository(owner: $owner, name: $name) {{ issue(number: {number}) {{ \
             timelineItems(itemTypes: [RENAMED_TITLE_EVENT], last: 1) {{ \
             nodes {{ ... on RenamedTitleEvent {{ actor {{ login }} }} }} }} }} }} }}"
        );
        let v = self
            .api(
                "POST",
                "graphql",
                &[("query", &query), ("owner", owner), ("name", name)],
            )
            .await?;
        renamed_by_owner(&v, owner)
    }

    async fn notify(&self, title: &str, body: &str) {
        let Some((_, notifier)) = &self.inbox else {
            return;
        };
        let (n, title, body) = (notifier.clone(), title.to_owned(), body.to_owned());
        let _ = tokio::task::spawn_blocking(move || n.notify(&title, &body)).await;
    }
}

#[async_trait]
impl b42_feature::DesignHost for GitHub {
    async fn close_pr(&self, repo: &RepoRef, pr: i32, comment: &str) -> Result<()> {
        self.comment(repo, pr, comment).await?;
        self.api(
            "PATCH",
            &format!("repos/{}/pulls/{pr}", repo.github),
            &[("state", "closed")],
        )
        .await?;
        Ok(())
    }

    async fn delete_branch(&self, repo: &RepoRef, branch: &str) -> Result<()> {
        // 422 or 404: the branch is already gone, which is what the caller wants.
        let _ = self
            .api(
                "DELETE",
                &format!("repos/{}/git/refs/heads/{branch}", repo.github),
                &[],
            )
            .await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use b42_testdb::TestSchema;
    use serde_json::json;
    use std::os::unix::fs::PermissionsExt;

    struct Quiet;

    impl Notifier for Quiet {
        fn notify(&self, _title: &str, _body: &str) {}
    }

    /// The answer to the edits query: the label set at 12:00, then `edits` as (time, editor).
    fn node(edits: &[(&str, &str)]) -> Value {
        let nodes: Vec<Value> = edits
            .iter()
            .map(|(at, who)| json!({"editedAt": at, "editor": {"login": who}}))
            .collect();
        json!({"data": {"node": {
            "userContentEdits": {"pageInfo": {"hasNextPage": false}, "nodes": nodes},
            "renames": {"pageInfo": {"hasPreviousPage": false}, "nodes": []},
            "timelineItems": {"nodes": [
                {"createdAt": "2026-12-27T12:00:00Z", "label": {"name": "bug"}}]}}}})
    }

    #[test]
    fn bug183_only_another_accounts_edit_after_the_label_counts() {
        let changed = |edits: &[(&str, &str)]| edited_by_others(&node(edits), "bug", "o").unwrap();
        let (before, after) = ("2026-12-27T11:00:00Z", "2026-12-27T13:00:00Z");
        assert!(!changed(&[]));
        assert!(!changed(&[(before, "mallory")]));
        assert!(!changed(&[(after, "o")]));
        assert!(changed(&[(after, "mallory")]));
        // The owner's later edit does not take another's text back.
        assert!(changed(&[
            ("2026-12-27T14:00:00Z", "o"),
            (after, "mallory")
        ]));
        // No setting of this label shows: every edit counts.
        let v = node(&[(before, "mallory")]);
        assert!(edited_by_others(&v, "feature", "o").unwrap());
        assert!(edited_by_others(&json!({"data": {"node": null}}), "bug", "o").is_err());
    }

    #[test]
    fn bug260_only_the_owners_rename_is_taken_over() {
        let by_owner = |nodes: Value| {
            let v = json!({"data": {"repository": {"issue": {
                "timelineItems": {"nodes": nodes}}}}});
            renamed_by_owner(&v, "o").unwrap()
        };
        assert!(by_owner(json!([])));
        assert!(by_owner(json!([{"actor": {"login": "O"}}])));
        assert!(!by_owner(json!([{"actor": {"login": "mallory"}}])));
        assert!(!by_owner(json!([{"actor": null}])));
        assert!(renamed_by_owner(&json!({"data": null}), "o").is_err());
    }

    #[test]
    fn bug210_another_accounts_rename_after_the_label_counts() {
        let renamed = |at: &str, actor: Value| {
            let mut v = node(&[]);
            v["data"]["node"]["renames"]["nodes"] = json!([{"createdAt": at, "actor": actor}]);
            edited_by_others(&v, "bug", "o").unwrap()
        };
        let (before, after) = ("2026-12-27T11:00:00Z", "2026-12-27T13:00:00Z");
        assert!(!renamed(before, json!({"login": "mallory"})));
        assert!(!renamed(after, json!({"login": "O"})));
        assert!(renamed(after, json!({"login": "mallory"})));
        assert!(renamed(after, Value::Null));
        // Renames that do not fit one page count.
        let mut v = node(&[]);
        v["data"]["node"]["renames"]["pageInfo"]["hasPreviousPage"] = json!(true);
        assert!(edited_by_others(&v, "bug", "o").unwrap());
        // An answer without the renames is an error, not "none".
        v["data"]["node"]["renames"] = Value::Null;
        assert!(edited_by_others(&v, "bug", "o").is_err());
    }

    #[tokio::test]
    async fn bug183_the_owner_is_told_once_of_each_issue_left_alone() {
        let schema = TestSchema::create("wire").await;
        let pool = PgPool::connect(&schema.url).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
        let id: i64 = sqlx::query_scalar(
            "insert into repos (name, github) values ('demo', 'o/r') returning id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let issues = json!([
            {"number": 7, "node_id": "I7", "title": "t", "body": "b", "user": {"login": "o"}},
            {"number": 8, "node_id": "I8", "title": "t", "body": "b", "user": {"login": "m"}}
        ]);
        std::fs::write(dir.path().join("issues"), issues.to_string()).unwrap();
        let edits = node(&[("2026-12-27T13:00:00Z", "m")]);
        std::fs::write(dir.path().join("edits"), edits.to_string()).unwrap();
        let bin = dir.path().join("gh");
        let script = format!(
            "#!/bin/sh\ncase \"$4\" in graphql) cat '{0}/edits' ;; *) cat '{0}/issues' ;; esac\n",
            dir.path().display()
        );
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let hub = GitHub::new(
            Gh::with_bin(bin.display().to_string()),
            "https://github.com",
        )
        .telling(pool.clone(), Arc::new(Quiet));
        let repo = RepoRef {
            id,
            name: "demo".into(),
            github: "o/r".into(),
            default_branch: "main".into(),
        };

        for _ in 0..2 {
            assert_eq!(hub.open_bugs(&repo).await.unwrap(), vec![]);
        }

        let told: Vec<String> =
            sqlx::query_scalar("select title from inbox_items order by subject")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(
            told,
            [
                "Issue #7 is left alone: changed by another",
                "Issue #8 is left alone: not the owner's",
            ]
        );
        pool.close().await;
    }

    #[test]
    fn bug205_the_files_in_conflict_are_named() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let git = |args: &[&str]| {
            let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@t"];
            all.extend(args);
            workspace::git(dir, &all).unwrap();
        };
        let commit = |file: &str, text: &str| {
            std::fs::write(dir.join(file), text).unwrap();
            git(&["add", file]);
            git(&["commit", "-q", "-m", file]);
        };
        git(&["init", "-q", "-b", "main"]);
        commit("a.txt", "base\n");
        git(&["checkout", "-q", "-b", "bug/1"]);
        commit("a.txt", "bug\n");
        commit("b.txt", "new\n");
        git(&["checkout", "-q", "-b", "bug/2", "main"]);
        commit("c.txt", "new\n");
        git(&["checkout", "-q", "main"]);
        commit("a.txt", "main\n");
        let url = format!("file://{}", dir.display());
        assert_eq!(conflicting_files(&url, "main", "bug/1").unwrap(), ["a.txt"]);
        assert!(conflicting_files(&url, "main", "bug/2").unwrap().is_empty());
    }
}
