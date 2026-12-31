//! `QueueForge` over the `gh` command line (`gh api`, REST).

use crate::forge::*;
use anyhow::{Context, Result, anyhow, bail};
use b42_gh::{Gh, GhError, enc};
use b42_inbox::Notifier;
use base64::Engine;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

pub struct GhCli {
    pub gh: Gh,
    /// How long `update_branch` waits for GitHub to move the head.
    pub update_wait: Duration,
    /// Told when an entry waits for the owner (SYS-62).
    pub notify: Option<Arc<dyn Notifier>>,
}

impl Default for GhCli {
    fn default() -> Self {
        GhCli {
            gh: Gh::default(),
            update_wait: Duration::from_secs(60),
            notify: None,
        }
    }
}

impl GhCli {
    /// `gh api -X <method> <path> [-f k=v]...`; stdout parsed as JSON.
    async fn api(&self, method: &str, path: &str, fields: &[(&str, &str)]) -> Result<Value> {
        self.try_api(method, path, fields)
            .await
            .map_err(|e| anyhow!("gh api {method} {path}: {}", e.detail().trim()))
    }

    async fn try_api(
        &self,
        method: &str,
        path: &str,
        fields: &[(&str, &str)],
    ) -> std::result::Result<Value, GhError> {
        self.gh.api(method, path, fields).await
    }
}

/// Whether the head of the pull request `v` of `repo` is in another repository (#183).
/// GitHub sends `head.repo` with every pull request, null once the fork is deleted. An
/// answer without it counts as a fork (#210).
pub fn from_fork(v: &Value, repo: &str) -> bool {
    let head = &v["head"]["repo"];
    // The base's own name, where it is there: it follows a rename of the repository.
    let base = v["base"]["repo"]["full_name"].as_str().unwrap_or(repo);
    !head["full_name"]
        .as_str()
        .is_some_and(|h| h.eq_ignore_ascii_case(base))
}

pub fn parse_pr(v: &Value) -> Result<PrInfo> {
    let head_sha = v["head"]["sha"]
        .as_str()
        .context("no head.sha")?
        .to_string();
    let base = v["base"]["ref"]
        .as_str()
        .context("no base.ref")?
        .to_string();
    let state = if v["merged"].as_bool() == Some(true) {
        PrState::Merged {
            sha: v["merge_commit_sha"]
                .as_str()
                .context("merged pull request without merge_commit_sha")?
                .to_string(),
        }
    } else if v["state"].as_str() == Some("closed") {
        PrState::Closed
    } else {
        PrState::Open
    };
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    Ok(PrInfo {
        state,
        head_sha,
        head_ref: text(&v["head"]["ref"]),
        title: text(&v["title"]),
        body: text(&v["body"]),
        base,
        mergeable: v["mergeable"].as_bool(),
        // No name to fall back on: a head that the base does not match is another's.
        fork: from_fork(v, ""),
    })
}

/// Reduce a check-runs response. Any failed run fails; else any unfinished
/// run (or none at all yet) is pending. Each of `required` needs a `success`
/// of a check named like it, or ending in ` / <name>` (a called workflow):
/// a skipped, neutral or missing one is pending (SYS-63).
pub fn parse_check_runs(v: &Value, required: &[String]) -> CheckStatus {
    let runs = v["check_runs"].as_array().cloned().unwrap_or_default();
    let mut failed = Vec::new();
    let succeeded = |want: &String| {
        let tail = format!(" / {want}");
        runs.iter().any(|r| {
            let name = r["name"].as_str().unwrap_or_default();
            (name == want || name.ends_with(&tail))
                && r["status"] == "completed"
                && r["conclusion"] == "success"
        })
    };
    let mut pending = runs.is_empty() || !required.iter().all(succeeded);
    for r in &runs {
        let name = r["name"].as_str().unwrap_or("?").to_string();
        if r["status"].as_str() != Some("completed") {
            pending = true;
            continue;
        }
        match r["conclusion"].as_str() {
            Some("success" | "neutral" | "skipped") => {}
            _ => failed.push(name),
        }
    }
    if !failed.is_empty() {
        CheckStatus::Failure(failed)
    } else if pending {
        CheckStatus::Pending
    } else {
        CheckStatus::Success
    }
}

/// Whether the check-runs answer `v` has failed checks and each of them ended `cancelled`
/// (#329).
fn only_cancelled(v: &Value) -> bool {
    let mut failed = v["check_runs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| {
            r["status"] == "completed"
                && !matches!(
                    r["conclusion"].as_str(),
                    Some("success" | "neutral" | "skipped")
                )
        })
        .peekable();
    failed.peek().is_some() && failed.all(|r| r["conclusion"] == "cancelled")
}

/// How GitHub ends a job or run it never started: `cancelled` when, for example, no runner
/// takes it (#223).
fn may_not_have_started(conclusion: Option<&str>) -> bool {
    matches!(conclusion, Some("failure" | "cancelled"))
}

/// Whether every failed check of the check-runs answer `v` is an Actions job that ended
/// without running a single step (#182): a job that runs has steps, also when the code does not
/// compile. The reason is GitHub's failure annotation. A check that is no Actions job (404)
/// counts as started.
pub async fn not_started(gh: &Gh, repo: &str, v: &Value) -> Result<Option<NotStarted>> {
    let mut url = None;
    let mut reasons: Vec<String> = Vec::new();
    for r in v["check_runs"].as_array().into_iter().flatten() {
        let conclusion = r["conclusion"].as_str();
        if r["status"] != "completed"
            || matches!(conclusion, Some("success" | "neutral" | "skipped"))
        {
            continue;
        }
        let Some(id) = r["id"].as_i64() else {
            return Ok(None);
        };
        if !may_not_have_started(conclusion) {
            return Ok(None);
        }
        let Some(job) = gh
            .api_opt(&format!("repos/{repo}/actions/jobs/{id}"))
            .await?
        else {
            return Ok(None);
        };
        if !job["steps"].as_array().is_some_and(Vec::is_empty) {
            return Ok(None);
        }
        let notes = gh
            .api_opt(&format!(
                "repos/{repo}/check-runs/{id}/annotations?per_page=100"
            ))
            .await?
            .unwrap_or_default();
        for note in notes.as_array().into_iter().flatten() {
            let message = note["message"].as_str().unwrap_or_default().trim();
            if note["annotation_level"] == "failure"
                && !message.is_empty()
                && !reasons.iter().any(|x| x == message)
            {
                reasons.push(message.to_owned());
            }
        }
        url.get_or_insert_with(|| r["html_url"].as_str().unwrap_or_default().to_owned());
    }
    Ok(url.map(|url| NotStarted {
        url,
        reason: if reasons.is_empty() {
            "GitHub gives no reason.".to_owned()
        } else {
            reasons.join(" ")
        },
    }))
}

/// Run the failed jobs of the finished workflow runs of `sha` again. A run GitHub refuses is
/// only logged: the next try or the owner gets it.
pub async fn restart_ci(gh: &Gh, repo: &str, sha: &str) -> Result<()> {
    let v = gh
        .api(
            "GET",
            &format!("repos/{repo}/actions/runs?head_sha={sha}&per_page=20"),
            &[],
        )
        .await?;
    for run in v["workflow_runs"].as_array().into_iter().flatten() {
        if !may_not_have_started(run["conclusion"].as_str()) {
            continue;
        }
        let id = run["id"].as_i64().context("workflow run without id")?;
        let path = format!("repos/{repo}/actions/runs/{id}/rerun-failed-jobs");
        if let Err(e) = gh.api("POST", &path, &[]).await {
            eprintln!("b42: cannot run CI of {sha} again: {e}");
        }
    }
    Ok(())
}

/// The files of a compare answer, which lists at most [`COMPARE_FILES`].
pub fn parse_diff(v: &Value) -> Result<Diff> {
    let files = v["files"]
        .as_array()
        .context("compare answer without files")?;
    let complete = files.len() < COMPARE_FILES;
    let files = files
        .iter()
        .map(|f| {
            let status = f["status"].as_str().unwrap_or_default();
            Ok(ChangedFile {
                path: f["filename"].as_str().context("no filename")?.to_string(),
                // A copy leaves its source as it was.
                previous: (status == "renamed")
                    .then(|| f["previous_filename"].as_str().map(str::to_string))
                    .flatten(),
                blob: (status != "removed").then(|| f["sha"].as_str().unwrap_or("?").to_string()),
            })
        })
        .collect::<Result<_>>()?;
    Ok(Diff { files, complete })
}

const COMPARE_FILES: usize = 300;

/// The files of a recursive tree answer.
pub fn parse_tree(v: &Value) -> Result<Tree> {
    let files = v["tree"]
        .as_array()
        .context("tree answer without tree")?
        .iter()
        // Not folders, and not submodules, which have no content to read.
        .filter(|e| e["type"] == "blob")
        .map(|e| {
            let path = e["path"].as_str().context("no path")?.to_string();
            let sha = e["sha"].as_str().context("no sha")?.to_string();
            Ok((path, sha))
        })
        .collect::<Result<_>>()?;
    Ok(Tree {
        files,
        complete: v["truncated"].as_bool() != Some(true),
    })
}

/// One commit, refused unless the branch is at `expectedHeadOid`.
const COMMIT: &str = "mutation($input: CreateCommitOnBranchInput!) \
    { createCommitOnBranch(input: $input) { commit { oid } } }";

/// A file with a request body that only this user can read, removed when dropped.
struct BodyFile(std::path::PathBuf);

impl BodyFile {
    fn new(body: &Value) -> Result<BodyFile> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let nanos = std::time::UNIX_EPOCH.elapsed()?.as_nanos();
        let path =
            std::env::temp_dir().join(format!("b42-commit-{}-{nanos}.json", std::process::id()));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?;
        let body_file = BodyFile(path);
        file.write_all(body.to_string().as_bytes())?;
        Ok(body_file)
    }
}

impl Drop for BodyFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

impl QueueForge for GhCli {
    async fn pr(&self, repo: &str, pr: i32) -> Result<PrInfo> {
        parse_pr(
            &self
                .api("GET", &format!("repos/{repo}/pulls/{pr}"), &[])
                .await?,
        )
    }

    async fn update_branch(&self, repo: &str, pr: i32, info: &PrInfo) -> Result<UpdateResult> {
        let cmp = self
            .api(
                "GET",
                &format!("repos/{repo}/compare/{}...{}", info.base, info.head_sha),
                &[],
            )
            .await?;
        if cmp["behind_by"].as_i64().context("no behind_by")? == 0 {
            return Ok(UpdateResult::UpToDate(info.head_sha.clone()));
        }
        let put = self
            .try_api(
                "PUT",
                &format!("repos/{repo}/pulls/{pr}/update-branch"),
                &[("expected_head_sha", &info.head_sha)],
            )
            .await;
        if let Err(e) = put {
            if e.http == Some(422) && e.detail().to_lowercase().contains("conflict") {
                return Ok(UpdateResult::Conflict);
            }
            bail!("gh api PUT update-branch: {}", e.detail().trim());
        }
        // GitHub answers 202: the merge happens in the background.
        let start = std::time::Instant::now();
        loop {
            let now = self.pr(repo, pr).await?;
            if now.head_sha != info.head_sha {
                return Ok(UpdateResult::Updated(now.head_sha));
            }
            if start.elapsed() >= self.update_wait {
                bail!("GitHub did not move the head of #{pr} after update-branch");
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }

    async fn checks(&self, repo: &str, sha: &str, required: &[String]) -> Result<CheckStatus> {
        let v = self
            .api(
                "GET",
                &format!("repos/{repo}/commits/{sha}/check-runs"),
                &[("per_page", "100")],
            )
            .await?;
        Ok(parse_check_runs(&v, required))
    }

    async fn only_cancelled(&self, repo: &str, sha: &str) -> Result<bool> {
        let v = self
            .api(
                "GET",
                &format!("repos/{repo}/commits/{sha}/check-runs"),
                &[("per_page", "100")],
            )
            .await?;
        Ok(only_cancelled(&v))
    }

    async fn not_started(&self, repo: &str, sha: &str) -> Result<Option<NotStarted>> {
        let v = self
            .api(
                "GET",
                &format!("repos/{repo}/commits/{sha}/check-runs"),
                &[("per_page", "100")],
            )
            .await?;
        not_started(&self.gh, repo, &v).await
    }

    async fn restart_ci(&self, repo: &str, sha: &str) -> Result<()> {
        restart_ci(&self.gh, repo, sha).await
    }

    async fn read_file(&self, repo: &str, git_ref: &str, path: &str) -> Result<Option<String>> {
        let p = format!("repos/{repo}/contents/{}?ref={}", enc(path), enc(git_ref));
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

    async fn diff(&self, repo: &str, base: &str, head: &str) -> Result<Diff> {
        let v = self
            .api(
                "GET",
                &format!("repos/{repo}/compare/{}...{head}", enc(base)),
                &[],
            )
            .await?;
        parse_diff(&v)
    }

    async fn close(&self, repo: &str, pr: i32) -> Result<()> {
        self.api(
            "PATCH",
            &format!("repos/{repo}/pulls/{pr}"),
            &[("state", "closed")],
        )
        .await?;
        Ok(())
    }

    async fn tree(&self, repo: &str, git_ref: &str) -> Result<Tree> {
        let path = format!("repos/{repo}/git/trees/{}?recursive=1", enc(git_ref));
        parse_tree(&self.api("GET", &path, &[]).await?)
    }

    async fn blob(&self, repo: &str, sha: &str) -> Result<Vec<u8>> {
        let v = self
            .api("GET", &format!("repos/{repo}/git/blobs/{sha}"), &[])
            .await?;
        let b64: String = v["content"]
            .as_str()
            .context("blob answer without content")?
            .split_whitespace()
            .collect();
        base64::engine::general_purpose::STANDARD
            .decode(b64)
            .context("blob is not base64")
    }

    async fn commit(
        &self,
        repo: &str,
        pr: i32,
        info: &PrInfo,
        message: &str,
        changes: &[FileChange],
    ) -> Result<CommitResult> {
        let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
        let (mut additions, mut deletions) = (Vec::new(), Vec::new());
        for change in changes {
            match change {
                FileChange::Rename { from, to, blob } => {
                    let content = self.blob(repo, blob).await?;
                    additions.push(json!({"path": to, "contents": encode(&content)}));
                    // A new name may be the old name of another rename.
                    let reused = changes
                        .iter()
                        .any(|c| matches!(c, FileChange::Rename { to, .. } if to == from));
                    if !reused {
                        deletions.push(json!({ "path": from }));
                    }
                }
                FileChange::Write { path, content } => {
                    additions.push(json!({"path": path, "contents": encode(content)}));
                }
            }
        }
        let body = BodyFile::new(&json!({"query": COMMIT, "variables": {"input": {
            "branch": {"repositoryNameWithOwner": repo, "branchName": info.head_ref},
            "expectedHeadOid": info.head_sha,
            "message": {"headline": "Renumber migrations", "body": message},
            "fileChanges": {"additions": additions, "deletions": deletions},
        }}}))?;
        let args = [
            "api".to_string(),
            "graphql".to_string(),
            "--input".to_string(),
            body.0.display().to_string(),
        ];
        let out = match self.gh.output(&args).await {
            Ok(out) => out,
            Err(e) if e.detail().contains("Expected branch to point to") => {
                return Ok(CommitResult::HeadChanged);
            }
            Err(e) => bail!("gh api graphql createCommitOnBranch: {}", e.detail().trim()),
        };
        let v: Value = serde_json::from_str(&out).context("commit answer is not JSON")?;
        let sha = v["data"]["createCommitOnBranch"]["commit"]["oid"]
            .as_str()
            .context("commit answer has no oid")?
            .to_string();
        // The pull request learns of the commit a moment later.
        let start = std::time::Instant::now();
        while self.pr(repo, pr).await?.head_sha != sha {
            if start.elapsed() >= self.update_wait {
                bail!("GitHub did not move the head of #{pr} to the new commit");
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        Ok(CommitResult::Committed(sha))
    }

    fn asked(&self, subject: &str, title: &str) {
        if let Some(n) = self.notify.clone() {
            let (head, title) = (format!("{subject} needs you"), title.to_owned());
            tokio::task::spawn_blocking(move || n.notify(&head, &title));
        }
    }

    async fn merge(&self, repo: &str, pr: i32, sha: &str) -> Result<MergeResult> {
        match self
            .try_api(
                "PUT",
                &format!("repos/{repo}/pulls/{pr}/merge"),
                &[("merge_method", "merge"), ("sha", sha)],
            )
            .await
        {
            Ok(v) => Ok(MergeResult::Merged(
                v["sha"]
                    .as_str()
                    .context("merge response has no sha")?
                    .to_string(),
            )),
            Err(e) if e.http == Some(409) => Ok(MergeResult::HeadChanged),
            Err(e) => bail!("gh api PUT merge: {}", e.detail().trim()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bug210_only_a_head_in_the_repository_is_not_from_a_fork() {
        let fork = |head: Value| from_fork(&json!({"head": head}), "o/r");
        assert!(!fork(json!({"repo": {"full_name": "O/R"}})));
        assert!(fork(json!({"repo": {"full_name": "mallory/r"}})));
        // A deleted fork, and answers that leave a field out.
        assert!(fork(json!({"repo": null})));
        assert!(fork(json!({"repo": {}})));
        assert!(fork(json!({"sha": "h"})));
        assert!(from_fork(&json!({}), "o/r"));
    }

    #[test]
    fn bug173_a_tree_lists_files_and_says_when_it_is_cut() {
        let v = json!({"truncated": true, "tree": [
            {"path": "a", "type": "tree", "sha": "1"},
            {"path": "a/b", "type": "blob", "sha": "2"}]});
        let t = parse_tree(&v).unwrap();
        assert!(!t.complete);
        assert_eq!(
            t.files.into_iter().collect::<Vec<_>>(),
            [("a/b".into(), "2".into())]
        );
    }

    #[test]
    fn check_runs_failure_beats_pending_and_empty_is_pending() {
        let v = json!({"check_runs": [
            {"name": "a", "status": "completed", "conclusion": "success"},
            {"name": "b", "status": "in_progress", "conclusion": null},
            {"name": "c", "status": "completed", "conclusion": "failure"}]});
        assert_eq!(
            parse_check_runs(&v, &[]),
            CheckStatus::Failure(vec!["c".into()])
        );
        assert_eq!(
            parse_check_runs(&json!({"check_runs": []}), &[]),
            CheckStatus::Pending
        );
        let ok = json!({"check_runs": [
            {"name": "a", "status": "completed", "conclusion": "skipped"}]});
        assert_eq!(parse_check_runs(&ok, &[]), CheckStatus::Success);
    }

    #[test]
    fn sys63_a_required_check_needs_a_real_success() {
        let want = vec!["rust".to_string()];
        let run = |name: &str, conclusion: &str| json!({"name": name, "status": "completed", "conclusion": conclusion});
        let check = |runs: Vec<Value>| parse_check_runs(&json!({ "check_runs": runs }), &want);
        for c in ["skipped", "neutral"] {
            assert_eq!(check(vec![run("rust", c)]), CheckStatus::Pending, "{c}");
        }
        assert_eq!(check(vec![run("lint", "success")]), CheckStatus::Pending);
        assert_eq!(check(vec![run("trust", "success")]), CheckStatus::Pending);
        assert_eq!(check(vec![run("rust", "success")]), CheckStatus::Success);
        // The push ran it; the pull request job of the same head was skipped.
        assert_eq!(
            check(vec![run("rust", "skipped"), run("ci / rust", "success")]),
            CheckStatus::Success
        );
        assert_eq!(
            check(vec![run("ci / rust", "failure")]),
            CheckStatus::Failure(vec!["ci / rust".into()])
        );
    }

    #[test]
    fn sys62_a_diff_lists_both_paths_of_a_rename_and_no_blob_for_a_removal() {
        let v = json!({"files": [
            {"filename": "b", "previous_filename": "a", "status": "renamed", "sha": "1"},
            {"filename": "c", "status": "removed", "sha": "2"}]});
        let d = parse_diff(&v).unwrap();
        assert!(d.complete);
        assert_eq!(d.files[0].previous.as_deref(), Some("a"));
        assert_eq!(d.files[1].blob, None);
        let many = vec![json!({"filename": "x", "status": "added", "sha": "1"}); 300];
        assert!(!parse_diff(&json!({ "files": many })).unwrap().complete);
    }

    #[test]
    fn pr_states_are_parsed() {
        let v = json!({"state": "closed", "merged": true, "merge_commit_sha": "m1",
            "head": {"sha": "h"}, "base": {"ref": "main"}, "mergeable": null});
        let p = parse_pr(&v).unwrap();
        assert_eq!(p.state, PrState::Merged { sha: "m1".into() });
        let v = json!({"state": "open", "merged": false,
            "head": {"sha": "h"}, "base": {"ref": "main"}, "mergeable": true});
        assert_eq!(parse_pr(&v).unwrap().state, PrState::Open);
    }
}
