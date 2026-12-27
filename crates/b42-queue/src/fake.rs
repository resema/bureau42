//! In-memory `QueueForge` for tests. Keyed by PR number; the repo is ignored.

use crate::forge::*;
use anyhow::{Result, bail};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;

#[derive(Debug, Clone)]
pub struct FakePr {
    pub head: String,
    pub merged: Option<String>,
    pub closed: bool,
    pub conflict: bool,
    /// Main has moved: the next update creates a new head.
    pub behind: bool,
    /// Results of successive `checks` calls; the last one repeats.
    pub checks: VecDeque<CheckStatus>,
    /// The next n merge calls find a changed head.
    pub head_changes_on_merge: u32,
    pub head_ref: String,
    pub base: String,
    /// What the pull request changes: what `diff` answers for its head.
    pub files: Vec<ChangedFile>,
    pub complete: bool,
}

impl FakePr {
    pub fn new(head: &str) -> Self {
        FakePr {
            head: head.into(),
            merged: None,
            closed: false,
            conflict: false,
            behind: true,
            checks: VecDeque::from([CheckStatus::Success]),
            head_changes_on_merge: 0,
            head_ref: "topic".into(),
            base: "main".into(),
            files: Vec::new(),
            complete: true,
        }
    }
}

#[derive(Default)]
struct State {
    prs: BTreeMap<i32, FakePr>,
    calls: Vec<String>,
    counter: u32,
    /// `bureau42.toml` of the default branch.
    config: Option<String>,
    /// The files of the default branch: what the merged pull requests left there.
    main: BTreeMap<String, String>,
    /// Contents of blobs; an unknown blob's content is its name.
    blobs: BTreeMap<String, Vec<u8>>,
}

fn apply(tree: &mut BTreeMap<String, String>, files: &[ChangedFile]) {
    for f in files {
        if let Some(old) = &f.previous {
            tree.remove(old);
        }
        match &f.blob {
            Some(b) => tree.insert(f.path.clone(), b.clone()),
            None => tree.remove(&f.path),
        };
    }
}

#[derive(Default)]
pub struct FakeForge(Mutex<State>);

impl FakeForge {
    pub fn with(prs: impl IntoIterator<Item = (i32, FakePr)>) -> Self {
        let f = FakeForge::default();
        f.0.lock().unwrap().prs.extend(prs);
        f
    }

    /// Change a pull request behind the queue's back.
    pub fn with_pr(&self, pr: i32, change: impl FnOnce(&mut FakePr)) {
        change(self.0.lock().unwrap().prs.get_mut(&pr).unwrap());
    }

    pub fn set_config(&self, toml: &str) {
        self.0.lock().unwrap().config = Some(toml.into());
    }

    pub fn calls(&self) -> Vec<String> {
        self.0.lock().unwrap().calls.clone()
    }

    pub fn calls_starting(&self, prefix: &str) -> Vec<String> {
        self.calls()
            .into_iter()
            .filter(|c| c.starts_with(prefix))
            .collect()
    }

    pub fn pr_state(&self, pr: i32) -> FakePr {
        self.0.lock().unwrap().prs[&pr].clone()
    }

    /// Mark a PR merged behind the queue's back (a crashed run did it).
    pub fn mark_merged(&self, pr: i32, sha: &str) {
        self.0.lock().unwrap().prs.get_mut(&pr).unwrap().merged = Some(sha.into());
    }

    fn info(p: &FakePr) -> PrInfo {
        PrInfo {
            state: match (&p.merged, p.closed) {
                (Some(sha), _) => PrState::Merged { sha: sha.clone() },
                (None, true) => PrState::Closed,
                _ => PrState::Open,
            },
            head_sha: p.head.clone(),
            head_ref: p.head_ref.clone(),
            title: format!("Change on {}", p.head_ref),
            body: "What it does.".into(),
            base: p.base.clone(),
            mergeable: Some(!p.conflict),
            fork: false,
        }
    }
}

impl QueueForge for FakeForge {
    async fn pr(&self, _repo: &str, pr: i32) -> Result<PrInfo> {
        let mut s = self.0.lock().unwrap();
        s.calls.push(format!("pr {pr}"));
        match s.prs.get(&pr) {
            Some(p) => Ok(Self::info(p)),
            None => bail!("no such pull request #{pr}"),
        }
    }

    async fn update_branch(&self, _repo: &str, pr: i32, info: &PrInfo) -> Result<UpdateResult> {
        let mut s = self.0.lock().unwrap();
        s.calls.push(format!("update {pr}"));
        s.counter += 1;
        let n = s.counter;
        let p = s.prs.get_mut(&pr).unwrap();
        assert_eq!(p.head, info.head_sha, "update_branch with a stale head");
        if p.conflict {
            return Ok(UpdateResult::Conflict);
        }
        if p.behind {
            p.behind = false;
            p.head = format!("{}-u{n}", p.head);
            Ok(UpdateResult::Updated(p.head.clone()))
        } else {
            Ok(UpdateResult::UpToDate(p.head.clone()))
        }
    }

    async fn checks(&self, _repo: &str, sha: &str, required: &[String]) -> Result<CheckStatus> {
        let mut s = self.0.lock().unwrap();
        let required = required
            .iter()
            .map(|r| format!(" +{r}"))
            .collect::<String>();
        s.calls.push(format!("checks {sha}{required}"));
        let Some(p) = s.prs.values_mut().find(|p| p.head == sha) else {
            bail!("no pull request with head {sha}");
        };
        Ok(if p.checks.len() > 1 {
            p.checks.pop_front().unwrap()
        } else {
            p.checks.front().cloned().unwrap_or(CheckStatus::Pending)
        })
    }

    async fn read_file(&self, _repo: &str, git_ref: &str, path: &str) -> Result<Option<String>> {
        let mut s = self.0.lock().unwrap();
        s.calls.push(format!("read {git_ref} {path}"));
        Ok(s.config.clone())
    }

    async fn diff(&self, _repo: &str, base: &str, head: &str) -> Result<Diff> {
        let mut s = self.0.lock().unwrap();
        s.calls.push(format!("diff {base} {head}"));
        let Some(p) = s.prs.values().find(|p| p.head == head) else {
            bail!("no pull request with head {head}");
        };
        Ok(Diff {
            files: p.files.clone(),
            complete: p.complete,
        })
    }

    async fn close(&self, _repo: &str, pr: i32) -> Result<()> {
        let mut s = self.0.lock().unwrap();
        s.calls.push(format!("close {pr}"));
        s.prs.get_mut(&pr).unwrap().closed = true;
        Ok(())
    }

    /// A pull request's head is main and its own changes; any other ref is main.
    async fn tree(&self, _repo: &str, git_ref: &str) -> Result<Tree> {
        let mut s = self.0.lock().unwrap();
        s.calls.push(format!("tree {git_ref}"));
        let mut files = s.main.clone();
        if let Some(p) = s.prs.values().find(|p| p.head == git_ref) {
            apply(&mut files, &p.files);
        }
        Ok(Tree {
            files,
            complete: true,
        })
    }

    async fn blob(&self, _repo: &str, sha: &str) -> Result<Vec<u8>> {
        let s = self.0.lock().unwrap();
        Ok(s.blobs
            .get(sha)
            .cloned()
            .unwrap_or_else(|| sha.as_bytes().to_vec()))
    }

    async fn commit(
        &self,
        _repo: &str,
        pr: i32,
        info: &PrInfo,
        message: &str,
        changes: &[FileChange],
    ) -> Result<CommitResult> {
        let mut s = self.0.lock().unwrap();
        s.calls.push(format!("commit {pr} {message}"));
        s.counter += 1;
        let n = s.counter;
        let State { prs, blobs, .. } = &mut *s;
        let p = prs.get_mut(&pr).unwrap();
        if p.head != info.head_sha {
            return Ok(CommitResult::HeadChanged);
        }
        for (i, change) in changes.iter().enumerate() {
            match change {
                FileChange::Rename { from, to, .. } => {
                    let Some(f) = p.files.iter_mut().find(|f| f.path == *from) else {
                        bail!("#{pr} does not change {from}");
                    };
                    f.path = to.clone();
                }
                FileChange::Write { path, content } => {
                    let blob = format!("blob{n}-{i}");
                    blobs.insert(blob.clone(), content.clone());
                    match p.files.iter_mut().find(|f| f.path == *path) {
                        Some(f) => f.blob = Some(blob),
                        None => p.files.push(ChangedFile {
                            path: path.clone(),
                            previous: None,
                            blob: Some(blob),
                        }),
                    }
                }
            }
        }
        p.head = format!("{}-r{n}", p.head);
        Ok(CommitResult::Committed(p.head.clone()))
    }

    async fn merge(&self, _repo: &str, pr: i32, sha: &str) -> Result<MergeResult> {
        let mut s = self.0.lock().unwrap();
        s.calls.push(format!("merge {pr} {sha}"));
        s.counter += 1;
        let n = s.counter;
        let p = s.prs.get_mut(&pr).unwrap();
        if p.merged.is_some() {
            bail!("pull request #{pr} is merged already");
        }
        if p.head_changes_on_merge > 0 {
            p.head_changes_on_merge -= 1;
            p.head = format!("{}-x{n}", p.head);
            p.behind = true;
            return Ok(MergeResult::HeadChanged);
        }
        if p.head != sha {
            return Ok(MergeResult::HeadChanged);
        }
        let m = format!("merge{n}");
        p.merged = Some(m.clone());
        let files = p.files.clone();
        apply(&mut s.main, &files);
        // Main moved: every other open pull request is behind now.
        for (k, o) in s.prs.iter_mut() {
            if *k != pr && o.merged.is_none() {
                o.behind = true;
            }
        }
        Ok(MergeResult::Merged(m))
    }
}
