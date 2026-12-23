//! An in-memory forge for tests.

use crate::ports::FeatureForge;
use anyhow::Result;
use async_trait::async_trait;
use b42_bug::ports::{Issue, RepoRef};
use std::sync::Mutex;

#[derive(Debug, Clone)]
pub struct FakeIssue {
    pub issue: Issue,
    pub labels: Vec<String>,
    pub open: bool,
}

/// Holds issues of any label and state; `open_features` returns the open
/// ones labelled `feature`, as GitHub's filter does.
#[derive(Default)]
pub struct FakeForge {
    issues: Mutex<Vec<FakeIssue>>,
}

impl FakeForge {
    pub fn add(&self, number: i32, title: &str, labels: &[&str], open: bool) {
        self.issues.lock().unwrap().push(FakeIssue {
            issue: Issue {
                number,
                title: title.into(),
                body: format!("body of {number}"),
            },
            labels: labels.iter().map(|l| (*l).to_owned()).collect(),
            open,
        });
    }
}

#[async_trait]
impl FeatureForge for FakeForge {
    async fn open_features(&self, _repo: &RepoRef) -> Result<Vec<Issue>> {
        Ok(self
            .issues
            .lock()
            .unwrap()
            .iter()
            .filter(|i| i.open && i.labels.iter().any(|l| l == "feature"))
            .map(|i| i.issue.clone())
            .collect())
    }
}
