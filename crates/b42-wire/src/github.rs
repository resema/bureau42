//! `IssueForge` and `CodeHost` over `gh api` (REST) and `git`.

use crate::gh::{Gh, enc};
use anyhow::{Context, Result, anyhow, bail};
use async_trait::async_trait;
use b42_bug::junit::{parse_junit, parse_junit_cases};
use b42_bug::policy::Policy;
use b42_bug::ports::*;
use b42_bug::prompts::tail;
use b42_gh::limit::{git_output, git_output_async};
use b42_queue::gh::{not_started, parse_check_runs, parse_pr, restart_ci};
use b42_queue::{CheckStatus, PrState};
use b42_runner::trusted::Trusted;
use b42_runner::workspace;
use base64::Engine;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The artifact the CI of a repository uploads its JUnit report as.
pub const JUNIT_ARTIFACT: &str = "junit";

pub struct GitHub {
    pub gh: Gh,
    /// Where git pushes to: `<git_base>/<owner/name>.git`.
    pub git_base: String,
}

impl Default for GitHub {
    fn default() -> Self {
        GitHub {
            gh: Gh::default(),
            git_base: "https://github.com".into(),
        }
    }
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
    /// Open issues (not pull requests) with `label`.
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
        Ok(v.as_array()
            .into_iter()
            .flatten()
            // The issues API lists pull requests too.
            .filter(|i| i.get("pull_request").is_none())
            .filter_map(|i| {
                Some(Issue {
                    number: i32::try_from(i["number"].as_i64()?).ok()?,
                    title: i["title"].as_str()?.to_owned(),
                    body: i["body"].as_str().unwrap_or_default().to_owned(),
                })
            })
            .collect())
    }

    pub fn new(gh: Gh, git_base: &str) -> GitHub {
        GitHub {
            gh,
            git_base: git_base.trim_end_matches('/').to_owned(),
        }
    }

    async fn api(&self, method: &str, path: &str, f: &[(&str, &str)]) -> Result<Value> {
        self.gh.api(method, path, f).await.map_err(|e| anyhow!(e))
    }

    /// CI of `sha`: check-runs; on a failure, the workflow run's JUnit
    /// artifact and the tail of its failed log.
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
            Ok(l) => tail(&l),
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
    async fn open_bugs(&self, repo: &RepoRef) -> Result<Vec<Issue>> {
        self.open_issues(repo, "bug").await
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
        self.api(
            "PATCH",
            &format!("repos/{}/issues/{issue}", repo.github),
            &[("state", "closed"), ("state_reason", "completed")],
        )
        .await?;
        Ok(())
    }
}

#[async_trait]
impl CodeHost for GitHub {
    async fn read_file(&self, repo: &RepoRef, git_ref: &str, path: &str) -> Result<Option<String>> {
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
        Ok(Some(String::from_utf8(bytes).context("file is not UTF-8")?))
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
            let v = self.api("GET", &p, &[]).await?;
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
