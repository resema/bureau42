//! An in-memory forge for tests.

use crate::ports::{Answer, AuthoredAnswer, DesignHost, FeatureForge, FeatureInbox};
use anyhow::Result;
use async_trait::async_trait;
use b42_bug::ports::{Issue, RepoRef};
use b42_inbox::{Answered, Author, author_words};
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

/// An in-memory Inbox and design host for tests: records what the lane
/// raised, hands out scripted answers, notes the pull requests it closed.
#[derive(Default)]
pub struct FakeDesign {
    state: Mutex<DesignState>,
}

#[derive(Default)]
pub struct DesignState {
    /// (kind, subject, title, body, options); item id = index + 1.
    pub items: Vec<(String, String, String, String, Vec<String>)>,
    pub answers: std::collections::HashMap<i64, Answer>,
    /// The author of each answer that is bureau42's.
    pub bureau42: std::collections::HashMap<i64, Answered>,
    /// (pr, comment)
    pub closed_prs: Vec<(i32, String)>,
    /// Branches `delete_branch` was asked to delete.
    pub deleted_branches: Vec<String>,
}

impl FakeDesign {
    pub fn with<R>(&self, f: impl FnOnce(&mut DesignState) -> R) -> R {
        f(&mut self.state.lock().unwrap())
    }

    /// Items of one kind raised so far, with their ids.
    pub fn of_kind(&self, kind: &str) -> Vec<i64> {
        self.with(|s| {
            s.items
                .iter()
                .enumerate()
                .filter(|(_, i)| i.0 == kind)
                .map(|(n, _)| n as i64 + 1)
                .collect()
        })
    }

    pub fn answer(&self, item: i64, option: &str, note: Option<&str>) {
        self.with(|s| {
            s.bureau42.remove(&item);
            s.answers.insert(
                item,
                Answer {
                    option: option.into(),
                    note: note.map(str::to_owned),
                },
            )
        });
    }
}

impl FakeDesign {
    /// bureau42's unkept answer to item `item`, recorded as decision `decision`.
    pub fn answer_as_bureau42(&self, item: i64, option: &str, note: Option<&str>, decision: i64) {
        self.answer(item, option, note);
        let words = author_words(Author::Bureau42 {
            decision,
            kept: false,
        });
        self.with(|s| {
            s.bureau42.insert(
                item,
                Answered {
                    words,
                    unconfirmed: true,
                },
            )
        });
    }
}

#[async_trait]
impl FeatureInbox for FakeDesign {
    async fn raise(
        &self,
        kind: &str,
        subject: &str,
        title: &str,
        body: &str,
        options: &[&str],
    ) -> Result<i64> {
        Ok(self.with(|s| {
            s.items.push((
                kind.into(),
                subject.into(),
                title.into(),
                body.into(),
                options.iter().map(|o| (*o).to_owned()).collect(),
            ));
            s.items.len() as i64
        }))
    }

    async fn answer(&self, item: i64) -> Result<Option<Answer>> {
        Ok(self.with(|s| s.answers.get(&item).cloned()))
    }

    async fn answer_with_author(&self, item: i64) -> Result<Option<AuthoredAnswer>> {
        Ok(self.with(|s| {
            let a = s.answers.get(&item)?.clone();
            let author = s.bureau42.get(&item).cloned().unwrap_or_else(|| Answered {
                words: author_words(Author::Owner),
                unconfirmed: false,
            });
            Some(AuthoredAnswer {
                option: a.option,
                note: a.note,
                author,
            })
        }))
    }
}

#[async_trait]
impl DesignHost for FakeDesign {
    async fn close_pr(&self, _repo: &RepoRef, pr: i32, comment: &str) -> Result<()> {
        self.with(|s| s.closed_prs.push((pr, comment.into())));
        Ok(())
    }

    async fn delete_branch(&self, _repo: &RepoRef, branch: &str) -> Result<()> {
        self.with(|s| s.deleted_branches.push(branch.into()));
        Ok(())
    }
}
