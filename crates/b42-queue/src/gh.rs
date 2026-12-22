//! `QueueForge` over the `gh` command line (`gh api`, REST).

use crate::forge::*;
use anyhow::{Context, Result, anyhow, bail};
use serde_json::Value;
use std::time::Duration;
use tokio::process::Command;

pub struct GhCli {
    pub bin: String,
    /// How long `update_branch` waits for GitHub to move the head.
    pub update_wait: Duration,
}

impl Default for GhCli {
    fn default() -> Self {
        GhCli {
            bin: "gh".into(),
            update_wait: Duration::from_secs(60),
        }
    }
}

struct ApiError {
    http: Option<u16>,
    text: String,
}

impl GhCli {
    /// `gh api -X <method> <path> [-f k=v]...`; stdout parsed as JSON.
    async fn api(&self, method: &str, path: &str, fields: &[(&str, &str)]) -> Result<Value> {
        self.try_api(method, path, fields)
            .await
            .map_err(|e| anyhow!("gh api {method} {path}: {}", e.text.trim()))
    }

    async fn try_api(
        &self,
        method: &str,
        path: &str,
        fields: &[(&str, &str)],
    ) -> std::result::Result<Value, ApiError> {
        let mut c = Command::new(&self.bin);
        c.args(["api", "-X", method, path]);
        for (k, v) in fields {
            c.arg("-f").arg(format!("{k}={v}"));
        }
        let out = c.output().await.map_err(|e| ApiError {
            http: None,
            text: format!("cannot run {}: {e}", self.bin),
        })?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        if out.status.success() {
            return Ok(serde_json::from_str(&stdout).unwrap_or(Value::Null));
        }
        let stderr = String::from_utf8_lossy(&out.stderr);
        let text = format!("{stderr}{stdout}");
        Err(ApiError {
            http: parse_http_status(&stderr),
            text,
        })
    }
}

/// `gh: Head branch was modified (HTTP 409)` -> 409.
fn parse_http_status(stderr: &str) -> Option<u16> {
    let i = stderr.rfind("(HTTP ")? + 6;
    stderr.get(i..i + 3)?.parse().ok()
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
    Ok(PrInfo {
        state,
        head_sha,
        base,
        mergeable: v["mergeable"].as_bool(),
    })
}

/// Reduce a check-runs response. Any failed run fails; else any unfinished
/// run (or none at all yet) is pending.
pub fn parse_check_runs(v: &Value) -> CheckStatus {
    let runs = v["check_runs"].as_array().cloned().unwrap_or_default();
    let mut failed = Vec::new();
    let mut pending = runs.is_empty();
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
            if e.http == Some(422) && e.text.to_lowercase().contains("conflict") {
                return Ok(UpdateResult::Conflict);
            }
            bail!("gh api PUT update-branch: {}", e.text.trim());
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

    async fn checks(&self, repo: &str, sha: &str) -> Result<CheckStatus> {
        let v = self
            .api(
                "GET",
                &format!("repos/{repo}/commits/{sha}/check-runs"),
                &[("per_page", "100")],
            )
            .await?;
        Ok(parse_check_runs(&v))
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
            Err(e) => bail!("gh api PUT merge: {}", e.text.trim()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn http_status_is_read_from_stderr() {
        assert_eq!(
            parse_http_status("gh: Head branch was modified (HTTP 409)"),
            Some(409)
        );
        assert_eq!(parse_http_status("boom"), None);
    }

    #[test]
    fn check_runs_failure_beats_pending_and_empty_is_pending() {
        let v = json!({"check_runs": [
            {"name": "a", "status": "completed", "conclusion": "success"},
            {"name": "b", "status": "in_progress", "conclusion": null},
            {"name": "c", "status": "completed", "conclusion": "failure"}]});
        assert_eq!(parse_check_runs(&v), CheckStatus::Failure(vec!["c".into()]));
        assert_eq!(
            parse_check_runs(&json!({"check_runs": []})),
            CheckStatus::Pending
        );
        let ok = json!({"check_runs": [
            {"name": "a", "status": "completed", "conclusion": "skipped"}]});
        assert_eq!(parse_check_runs(&ok), CheckStatus::Success);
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
