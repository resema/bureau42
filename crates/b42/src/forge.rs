//! The GitHub side of the demo commands, behind a trait.

use anyhow::{Context, Result};
use b42_gh::Gh;
use std::sync::Mutex;

/// An issue that was just created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewIssue {
    pub number: u64,
    pub url: String,
}

/// An open issue with its text, for matching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenIssue {
    pub number: u64,
    pub title: String,
    pub body: String,
}

/// What the demo commands need from GitHub. `repo` is `owner/name`.
pub trait Forge {
    fn list_open_prs(&self, repo: &str) -> Result<Vec<u64>>;
    fn close_pr(&self, repo: &str, number: u64, comment: &str) -> Result<()>;
    fn list_open_issues_with_label(&self, repo: &str, label: &str) -> Result<Vec<u64>>;
    fn list_open_issue_texts(&self, repo: &str, label: &str) -> Result<Vec<OpenIssue>>;
    fn close_issue(&self, repo: &str, number: u64, comment: &str) -> Result<()>;
    fn ensure_label(&self, repo: &str, label: &str) -> Result<()>;
    fn create_issue(&self, repo: &str, title: &str, body: &str, label: &str) -> Result<NewIssue>;
}

/// The real thing: shells out to `gh`, which must be logged in.
pub struct GhCli;

impl GhCli {
    fn gh(args: &[&str]) -> Result<String> {
        Gh::default().run_blocking(args).map_err(|e| match e.spawn {
            Some(_) => anyhow::anyhow!("cannot run gh (is it installed?)"),
            None => anyhow::anyhow!(
                "gh {} {} failed: {}",
                args[0],
                args[1],
                e.last_line().unwrap_or("no message")
            ),
        })
    }

    fn numbers(json: &str) -> Result<Vec<u64>> {
        let v: serde_json::Value = serde_json::from_str(json).context("bad JSON from gh")?;
        v.as_array()
            .context("gh did not return a list")?
            .iter()
            .map(|x| x["number"].as_u64().context("item without a number"))
            .collect()
    }
}

impl Forge for GhCli {
    fn list_open_prs(&self, repo: &str) -> Result<Vec<u64>> {
        let out = Self::gh(&[
            "pr", "list", "--repo", repo, "--state", "open", "--json", "number", "--limit", "1000",
        ])?;
        Self::numbers(&out)
    }

    fn close_pr(&self, repo: &str, number: u64, comment: &str) -> Result<()> {
        let n = number.to_string();
        Self::gh(&["pr", "close", &n, "--repo", repo, "--comment", comment])?;
        Ok(())
    }

    fn list_open_issues_with_label(&self, repo: &str, label: &str) -> Result<Vec<u64>> {
        let out = Self::gh(&[
            "issue", "list", "--repo", repo, "--state", "open", "--label", label, "--json",
            "number", "--limit", "1000",
        ])?;
        Self::numbers(&out)
    }

    fn list_open_issue_texts(&self, repo: &str, label: &str) -> Result<Vec<OpenIssue>> {
        let out = Self::gh(&[
            "issue",
            "list",
            "--repo",
            repo,
            "--state",
            "open",
            "--label",
            label,
            "--json",
            "number,title,body",
            "--limit",
            "1000",
        ])?;
        let v: serde_json::Value = serde_json::from_str(&out).context("bad JSON from gh")?;
        v.as_array()
            .context("gh did not return a list")?
            .iter()
            .map(|x| {
                Ok(OpenIssue {
                    number: x["number"].as_u64().context("item without a number")?,
                    title: x["title"].as_str().unwrap_or_default().to_string(),
                    body: x["body"].as_str().unwrap_or_default().to_string(),
                })
            })
            .collect()
    }

    fn close_issue(&self, repo: &str, number: u64, comment: &str) -> Result<()> {
        let n = number.to_string();
        Self::gh(&["issue", "close", &n, "--repo", repo, "--comment", comment])?;
        Ok(())
    }

    fn ensure_label(&self, repo: &str, label: &str) -> Result<()> {
        let out = Self::gh(&[
            "label", "list", "--repo", repo, "--json", "name", "--limit", "1000",
        ])?;
        let v: serde_json::Value = serde_json::from_str(&out).context("bad JSON from gh")?;
        let has = v
            .as_array()
            .context("gh did not return a list")?
            .iter()
            .any(|x| x["name"].as_str() == Some(label));
        if !has {
            Self::gh(&[
                "label", "create", label, "--repo", repo, "--color", "d73a4a",
            ])?;
        }
        Ok(())
    }

    fn create_issue(&self, repo: &str, title: &str, body: &str, label: &str) -> Result<NewIssue> {
        let out = Self::gh(&[
            "issue", "create", "--repo", repo, "--title", title, "--body", body, "--label", label,
        ])?;
        let url = out.lines().last().unwrap_or("").trim().to_string();
        let number = url
            .rsplit('/')
            .next()
            .and_then(|s| s.parse().ok())
            .with_context(|| format!("cannot read the issue number from `{url}`"))?;
        Ok(NewIssue { number, url })
    }
}

/// An issue in the in-memory fake.
#[derive(Debug, Clone)]
pub struct FakeIssue {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub labels: Vec<String>,
    pub open: bool,
}

#[derive(Default)]
struct FakeState {
    next: u64,
    open_prs: Vec<u64>,
    closed_prs: Vec<u64>,
    issues: Vec<FakeIssue>,
    labels: Vec<String>,
    comments: Vec<(u64, String)>,
}

/// An in-memory forge for tests. PRs and issues share one number sequence.
#[derive(Default)]
pub struct FakeForge(Mutex<FakeState>);

impl FakeForge {
    pub fn add_pr(&self) -> u64 {
        let mut s = self.0.lock().unwrap();
        s.next += 1;
        let n = s.next;
        s.open_prs.push(n);
        n
    }

    pub fn add_issue(&self, labels: &[&str]) -> u64 {
        let mut s = self.0.lock().unwrap();
        s.next += 1;
        let number = s.next;
        s.issues.push(FakeIssue {
            number,
            title: "t".into(),
            body: String::new(),
            labels: labels.iter().map(|l| l.to_string()).collect(),
            open: true,
        });
        number
    }

    pub fn open_prs(&self) -> Vec<u64> {
        self.0.lock().unwrap().open_prs.clone()
    }

    pub fn closed_prs(&self) -> Vec<u64> {
        self.0.lock().unwrap().closed_prs.clone()
    }

    pub fn issues(&self) -> Vec<FakeIssue> {
        self.0.lock().unwrap().issues.clone()
    }

    pub fn labels(&self) -> Vec<String> {
        self.0.lock().unwrap().labels.clone()
    }

    /// `(number, text)` of every comment made when closing.
    pub fn comments(&self) -> Vec<(u64, String)> {
        self.0.lock().unwrap().comments.clone()
    }
}

impl Forge for FakeForge {
    fn list_open_prs(&self, _repo: &str) -> Result<Vec<u64>> {
        Ok(self.open_prs())
    }

    fn close_pr(&self, _repo: &str, number: u64, comment: &str) -> Result<()> {
        let mut s = self.0.lock().unwrap();
        s.open_prs.retain(|n| *n != number);
        s.closed_prs.push(number);
        s.comments.push((number, comment.to_string()));
        Ok(())
    }

    fn list_open_issues_with_label(&self, _repo: &str, label: &str) -> Result<Vec<u64>> {
        let s = self.0.lock().unwrap();
        Ok(s.issues
            .iter()
            .filter(|i| i.open && i.labels.iter().any(|l| l == label))
            .map(|i| i.number)
            .collect())
    }

    fn list_open_issue_texts(&self, _repo: &str, label: &str) -> Result<Vec<OpenIssue>> {
        let s = self.0.lock().unwrap();
        Ok(s.issues
            .iter()
            .filter(|i| i.open && i.labels.iter().any(|l| l == label))
            .map(|i| OpenIssue {
                number: i.number,
                title: i.title.clone(),
                body: i.body.clone(),
            })
            .collect())
    }

    fn close_issue(&self, _repo: &str, number: u64, comment: &str) -> Result<()> {
        let mut s = self.0.lock().unwrap();
        for i in s.issues.iter_mut().filter(|i| i.number == number) {
            i.open = false;
        }
        s.comments.push((number, comment.to_string()));
        Ok(())
    }

    fn ensure_label(&self, _repo: &str, label: &str) -> Result<()> {
        let mut s = self.0.lock().unwrap();
        if !s.labels.iter().any(|l| l == label) {
            s.labels.push(label.to_string());
        }
        Ok(())
    }

    fn create_issue(&self, repo: &str, title: &str, body: &str, label: &str) -> Result<NewIssue> {
        let mut s = self.0.lock().unwrap();
        s.next += 1;
        let number = s.next;
        s.issues.push(FakeIssue {
            number,
            title: title.into(),
            body: body.into(),
            labels: vec![label.into()],
            open: true,
        });
        Ok(NewIssue {
            number,
            url: format!("https://github.com/{repo}/issues/{number}"),
        })
    }
}
