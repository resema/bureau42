//! In-memory implementations of all five ports for tests. One `Fake` plays
//! forge, code host, runner, queue and Inbox; tests script it and read back
//! what the lane did.

use crate::ports::*;
use anyhow::{Result, bail};
use async_trait::async_trait;
use b42_auto::undo::{MergedPull, Revert};
use b42_inbox::{Answered, answered};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// What the fake agent writes as its handoff file (SYS-32).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandoffScript {
    /// A good handoff, added to the first commit of the run.
    Auto,
    /// No handoff file.
    Missing,
    /// This text.
    Text(String),
}

/// A handoff with the four sections.
pub const GOOD_HANDOFF: &str = "## State\n\nDone.\n\n## Assumptions\n\nNone.\n\n## Owner answers\n\nNone.\n\n## Next\n\nThe next step.\n";

pub struct StepScript {
    pub status: StepStatus,
    pub commits: Vec<CommitInfo>,
    pub handoff: HandoffScript,
    /// For a Check run: the text the fake writes to `.b42/check.json` of the run's work dir.
    /// `None`: no file.
    pub check_json: Option<String>,
    /// For a Test run that makes no commit: files the fake writes into the run's work dir
    /// (path, text), besides the handoff. Empty: the dir is the fixed fake path.
    pub work_files: Vec<(String, String)>,
}

impl StepScript {
    pub fn ok(commits: Vec<CommitInfo>) -> StepScript {
        StepScript {
            status: StepStatus::Succeeded,
            commits,
            handoff: HandoffScript::Auto,
            check_json: None,
            work_files: vec![],
        }
    }

    /// A Check run that succeeds, makes no commit and writes `json` as its report.
    pub fn check(json: &str) -> StepScript {
        StepScript {
            check_json: Some(json.into()),
            ..StepScript::ok(vec![])
        }
    }

    /// A run without commit that leaves `files` (path, text) in its work dir: the clone's
    /// existing tests and `.b42/test.json` of a Test run that finds the story satisfied.
    pub fn with_work_files(mut self, files: &[(&str, &str)]) -> StepScript {
        self.work_files = files
            .iter()
            .map(|(p, t)| ((*p).into(), (*t).into()))
            .collect();
        self
    }

    /// The run writes no handoff file.
    pub fn without_handoff(mut self) -> StepScript {
        self.handoff = HandoffScript::Missing;
        self
    }

    /// The run writes `text` as its handoff file.
    pub fn with_handoff(mut self, text: &str) -> StepScript {
        self.handoff = HandoffScript::Text(text.into());
        self
    }

    pub fn failed(reason: FailReason, detail: &str) -> StepScript {
        StepScript {
            status: StepStatus::Failed {
                reason,
                detail: detail.into(),
            },
            commits: vec![],
            handoff: HandoffScript::Missing,
            check_json: None,
            work_files: vec![],
        }
    }
}

/// A commit touching `files`, each with its added lines. The sha is assigned
/// by the fake runner.
pub fn commit(message: &str, files: &[(&str, &[&str])]) -> CommitInfo {
    CommitInfo {
        sha: String::new(),
        message: message.into(),
        files: files.iter().map(|(f, _)| f.to_string()).collect(),
        added: files
            .iter()
            .map(|(f, l)| (f.to_string(), l.iter().map(|s| s.to_string()).collect()))
            .collect::<BTreeMap<_, _>>(),
        removed: BTreeMap::new(),
        parents: vec![],
    }
}

/// A merge commit: `files` are against `second_parent` (see `CommitInfo::parents`). The first
/// parent is the head before the run; the fake runner fills it in.
pub fn merge_commit(message: &str, files: &[(&str, &[&str])], second_parent: &str) -> CommitInfo {
    CommitInfo {
        parents: vec![String::new(), second_parent.into()],
        ..commit(message, files)
    }
}

pub fn failed_test(classname: &str, name: &str) -> FailedTest {
    FailedTest {
        classname: classname.into(),
        name: name.into(),
        message: "assert 1 == 2".into(),
        details: "E   assert 1 == 2".into(),
    }
}

/// A test of a report that passed.
pub fn passing(classname: &str, name: &str) -> TestCase {
    TestCase {
        classname: classname.into(),
        name: name.into(),
        outcome: TestOutcome::Passed,
    }
}

pub fn ci_red(tests: Vec<FailedTest>) -> CiStatus {
    CiStatus::Failure {
        url: "https://ci/red".into(),
        failed: tests,
        log: String::new(),
    }
}

pub fn ci_green() -> CiStatus {
    CiStatus::Success {
        url: "https://ci/green".into(),
    }
}

pub struct FakeState {
    pub issues: Vec<Issue>,
    pub comments: Vec<(i32, String)>,
    pub closed: Vec<(i32, String)>,
    /// Content of `bureau42.toml` on the default branch.
    pub config: Option<String>,
    /// Other files of the target repo by path, whatever the ref (feature lane).
    pub files: HashMap<String, String>,
    pub reproduce: VecDeque<StepScript>,
    pub fix: VecDeque<StepScript>,
    pub shape: VecDeque<StepScript>,
    pub design: VecDeque<StepScript>,
    pub cut: VecDeque<StepScript>,
    pub rebase: VecDeque<StepScript>,
    /// Scripts by (step, story id), for tests whose runs go on at the same time: such a run
    /// takes the script of its step and story, not the next one in call order. Its commits
    /// come on top of its own base branch, and pushing its work dir pushes its own head.
    pub story_scripts: HashMap<(String, String), VecDeque<StepScript>>,
    /// CI results of the next pushes to a branch, before `ci_for_pushes`.
    pub ci_for_branches: HashMap<String, VecDeque<CiStatus>>,
    /// How long a run of `story_scripts` takes.
    pub run_time: Duration,
    /// Such runs going on now, and the most there were at once.
    pub running: usize,
    pub max_running: usize,
    /// The head of each work dir and of each pushed branch of `story_scripts`.
    heads: HashMap<PathBuf, String>,
    branch_heads: HashMap<String, String>,
    /// What [`Fake::reverts`] and [`Fake::reapplied`] answer.
    reverted: Vec<(i64, Vec<(i32, String)>)>,
    reapplied: Vec<(String, String)>,
    /// Scripts of a story's Test and Build steps.
    pub test: VecDeque<StepScript>,
    pub build: VecDeque<StepScript>,
    /// Scripts of a story's Resolve step.
    pub resolve: VecDeque<StepScript>,
    /// Scripts of a feature.s Accept step.
    pub accept: VecDeque<StepScript>,
    /// Scripts of the Check step; with none left the fake reports "pass" with no finding.
    pub check: VecDeque<StepScript>,
    /// Files by path on the default branch, when it differs from `files` (read with the ref
    /// `main`).
    pub main_files: HashMap<String, String>,
    /// The head of the default branch.
    pub main_head: String,
    /// The head `pr_head_sha` reports: the sha of the last push.
    pub pr_head: String,
    /// The head of the branch a Rebase run is asked to make available.
    pub merge_head: String,
    /// What `pr_files` reports for every pull request.
    pub pr_files: Vec<String>,
    /// What `conflict_files` reports for every branch.
    pub conflict_files: Vec<String>,
    pub runs: Vec<StepRequest>,
    /// When set, every run is refused as the plan window is held (SYS-38), with this message.
    pub hold_runs: Option<String>,
    /// CI results handed to the next pushes, in order; a push without one is
    /// pending.
    pub ci_for_pushes: VecDeque<CiStatus>,
    pub ci: HashMap<String, CiStatus>,
    pub main_ci: CiStatus,
    /// `main_ci_status` of one sha, where it differs from `main_ci`.
    pub main_ci_at: HashMap<String, CiStatus>,
    /// The sha of every `restart_ci`, in order.
    pub restarted: Vec<String>,
    /// The JUnit cases of every green run; `None`: there is no report.
    pub ci_cases: Option<Vec<TestCase>>,
    /// [`CodeHost::test_report`] of one sha. Without an entry: the tests of `main_suite`, plus
    /// the failures of the sha's CI result.
    pub reports: HashMap<String, Report>,
    /// The tests of every commit's report: what the default branch has.
    pub main_suite: Vec<TestCase>,
    /// The parent of every commit the scripted runs made.
    parents: HashMap<String, String>,
    /// (branch, sha, force)
    pub pushes: Vec<(String, String, bool)>,
    /// (title, body)
    pub prs: Vec<(String, String)>,
    /// (pull request, body) of every `edit_pr_body`.
    pub pr_edits: Vec<(i32, String)>,
    /// Every commit pushed, oldest first. `branch_commits` answers those of the branch asked
    /// for. A test may seed it: a seeded commit is on every branch.
    pub branch_commits: Vec<BranchCommit>,
    /// The branch of a commit in `branch_commits`, by its index; a seeded one has none.
    commit_branches: HashMap<usize, String>,
    /// The commits of each work dir's last run that made any, until the dir is pushed.
    unpushed: HashMap<PathBuf, Vec<BranchCommit>>,
    /// Outcome of the next enqueued entries; default `Merged`.
    pub queue_outcomes: VecDeque<QueueEntryState>,
    pub enqueued: Vec<(i32, String)>,
    entries: HashMap<i64, QueueEntryState>,
    /// (subject, title, body, options)
    pub inbox: Vec<(String, String, String, Vec<String>)>,
    pub answers: HashMap<i64, String>,
    /// Note and author of the answers scripted with them.
    notes: HashMap<i64, (Option<String>, Answered)>,
    last_head: String,
    counter: u32,
}

pub struct Fake {
    pub state: Mutex<FakeState>,
}

impl Default for Fake {
    fn default() -> Self {
        Fake {
            state: Mutex::new(FakeState {
                issues: vec![],
                comments: vec![],
                closed: vec![],
                config: None,
                files: HashMap::new(),
                reproduce: VecDeque::new(),
                fix: VecDeque::new(),
                shape: VecDeque::new(),
                design: VecDeque::new(),
                cut: VecDeque::new(),
                rebase: VecDeque::new(),
                test: VecDeque::new(),
                build: VecDeque::new(),
                resolve: VecDeque::new(),
                accept: VecDeque::new(),
                check: VecDeque::new(),
                story_scripts: HashMap::new(),
                ci_for_branches: HashMap::new(),
                run_time: Duration::ZERO,
                running: 0,
                max_running: 0,
                heads: HashMap::new(),
                branch_heads: HashMap::new(),
                reverted: vec![],
                reapplied: vec![],
                main_files: HashMap::new(),
                main_head: "main0".into(),
                pr_head: "base0".into(),
                merge_head: "main0".into(),
                pr_files: vec![],
                conflict_files: vec![],
                runs: vec![],
                hold_runs: None,
                ci_for_pushes: VecDeque::new(),
                ci: HashMap::new(),
                main_ci: ci_green(),
                main_ci_at: HashMap::new(),
                restarted: vec![],
                ci_cases: None,
                reports: HashMap::new(),
                main_suite: Vec::new(),
                parents: HashMap::new(),
                pushes: vec![],
                prs: vec![],
                pr_edits: vec![],
                branch_commits: vec![],
                commit_branches: HashMap::new(),
                unpushed: HashMap::new(),
                queue_outcomes: VecDeque::new(),
                enqueued: vec![],
                entries: HashMap::new(),
                inbox: vec![],
                answers: HashMap::new(),
                notes: HashMap::new(),
                last_head: "base0".into(),
                counter: 0,
            }),
        }
    }
}

impl Fake {
    pub fn with<R>(&self, f: impl FnOnce(&mut FakeState) -> R) -> R {
        f(&mut self.state.lock().unwrap())
    }
}

impl Fake {
    /// The owner's answer to item `item`, with its note.
    pub fn answer_with_note(&self, item: i64, option: &str, note: Option<&str>) {
        self.script_answer(item, option, note, answered("owner", None, None));
    }

    /// bureau42's unkept answer to item `item`, recorded as decision `decision`.
    pub fn answer_as_bureau42(&self, item: i64, option: &str, note: Option<&str>, decision: i64) {
        let author = answered("bureau42", Some(decision), None);
        self.script_answer(item, option, note, author);
    }

    fn script_answer(&self, item: i64, option: &str, note: Option<&str>, author: Answered) {
        self.with(|s| {
            s.answers.insert(item, option.into());
            s.notes.insert(item, (note.map(str::to_owned), author));
        });
    }
}

#[async_trait]
impl Undo for Fake {
    /// The revert takes the next pull request number; the caller queues it.
    async fn revert(
        &self,
        _repo: &RepoRef,
        decision: i64,
        merged: &[MergedPull],
    ) -> Result<Revert> {
        Ok(self.with(|s| {
            let pulls = merged.iter().map(|p| (p.number, p.sha.clone())).collect();
            s.reverted.push((decision, pulls));
            s.prs
                .push((format!("Undo decision {decision}"), String::new()));
            Revert::Opened(100 + s.prs.len() as i32)
        }))
    }

    async fn put_back(&self, _repo: &RepoRef, branch: &str, head: &str) -> Result<()> {
        self.with(|s| {
            s.branch_heads.insert(branch.into(), head.into());
            s.last_head = head.into();
        });
        Ok(())
    }

    /// A new head, which takes the next CI result as a push does.
    async fn reapply(
        &self,
        _repo: &RepoRef,
        head: &str,
        _merge_sha: &str,
        branch: &str,
    ) -> Result<std::result::Result<String, String>> {
        Ok(Ok(self.with(|s| {
            s.counter += 1;
            let sha = format!("sha{}", s.counter);
            s.reapplied.push((branch.into(), head.into()));
            s.branch_heads.insert(branch.into(), sha.clone());
            s.last_head = sha.clone();
            s.pr_head = sha.clone();
            if let Some(ci) = s.ci_for_pushes.pop_front() {
                s.ci.insert(sha.clone(), ci);
            }
            sha
        })))
    }

    async fn reopen_issue(&self, _repo: &RepoRef, issue: i32) -> Result<()> {
        self.with(|s| s.closed.retain(|c| c.0 != issue));
        Ok(())
    }

    async fn remove_container(&self, _run: &str) -> Result<()> {
        Ok(())
    }
}

impl Fake {
    /// Every revert an undo asked for: the decision, and the merged pull requests with their
    /// merge commits.
    pub fn reverts(&self) -> Vec<(i64, Vec<(i32, String)>)> {
        self.with(|s| s.reverted.clone())
    }

    /// Every change applied again on a fresh branch after a revert: the branch, and the judged
    /// head whose change it holds.
    pub fn reapplied(&self) -> Vec<(String, String)> {
        self.with(|s| s.reapplied.clone())
    }

    /// The head of `branch` as last pushed or put back.
    pub fn branch_head(&self, branch: &str) -> Option<String> {
        self.with(|s| s.branch_heads.get(branch).cloned())
    }
}

#[async_trait]
impl IssueForge for Fake {
    /// Only what `close` closed is closed, as completed.
    async fn closed_as(&self, _repo: &RepoRef, issue: i32) -> Result<Option<Closed>> {
        Ok(self.with(|s| {
            s.closed
                .iter()
                .any(|c| c.0 == issue)
                .then_some(Closed::Completed)
        }))
    }

    async fn open_bugs(&self, _repo: &RepoRef) -> Result<Vec<Issue>> {
        Ok(self.with(|s| s.issues.clone()))
    }

    /// Every issue is accepted.
    async fn intake_bugs(&self, _repo: &RepoRef) -> Result<Vec<Issue>> {
        Ok(self.with(|s| s.issues.clone()))
    }

    /// Numbers from 1001 on.
    async fn create_bug(&self, _repo: &RepoRef, title: &str, body: &str) -> Result<i32> {
        Ok(self.with(|s| {
            let number = 1001 + s.issues.len() as i32;
            s.issues.push(Issue {
                number,
                title: title.into(),
                body: body.into(),
            });
            number
        }))
    }

    async fn comment(&self, _repo: &RepoRef, issue: i32, body: &str) -> Result<()> {
        self.with(|s| s.comments.push((issue, body.into())));
        Ok(())
    }

    async fn close(&self, _repo: &RepoRef, issue: i32, comment: &str) -> Result<()> {
        self.with(|s| s.closed.push((issue, comment.into())));
        Ok(())
    }

    async fn reopen(&self, _repo: &RepoRef, issue: i32) -> Result<()> {
        self.with(|s| s.closed.retain(|c| c.0 != issue));
        Ok(())
    }
}

#[async_trait]
impl CodeHost for Fake {
    async fn read_file(
        &self,
        _repo: &RepoRef,
        git_ref: &str,
        path: &str,
    ) -> Result<Option<String>> {
        Ok(self.with(|s| {
            if path == "bureau42.toml" {
                s.config.clone()
            } else if git_ref == "main" && s.main_files.contains_key(path) {
                s.main_files.get(path).cloned()
            } else {
                s.files.get(path).cloned()
            }
        }))
    }

    async fn list_dir(&self, _repo: &RepoRef, _git_ref: &str, dir: &str) -> Result<Vec<String>> {
        let prefix = format!("{}/", dir.trim_end_matches('/'));
        Ok(self.with(|s| {
            let mut v: Vec<String> = s
                .files
                .keys()
                .filter_map(|k| k.strip_prefix(&prefix))
                .filter(|rest| !rest.contains('/'))
                .map(str::to_owned)
                .collect();
            v.sort();
            v
        }))
    }

    async fn commit_file(
        &self,
        _repo: &RepoRef,
        branch: &str,
        path: &str,
        read: &str,
        text: &str,
        message: &str,
    ) -> Result<()> {
        self.with(|s| {
            if s.files.get(path).map(String::as_str) != Some(read) {
                anyhow::bail!("{path} on {branch} is not as it was read");
            }
            s.files.insert(path.into(), text.into());
            s.commit_branches
                .insert(s.branch_commits.len(), branch.into());
            s.branch_commits.push(BranchCommit {
                message: message.into(),
                merge: false,
            });
            Ok(())
        })
    }

    async fn pr_files(&self, _repo: &RepoRef, _pr: i32) -> Result<Vec<String>> {
        Ok(self.with(|s| s.pr_files.clone()))
    }

    async fn conflict_files(&self, _repo: &RepoRef, _branch: &str) -> Result<Vec<String>> {
        Ok(self.with(|s| s.conflict_files.clone()))
    }

    async fn push_branch(
        &self,
        _repo: &RepoRef,
        dir: &Path,
        branch: &str,
        force: bool,
    ) -> Result<String> {
        Ok(self.with(|s| {
            let sha = s.heads.get(dir).unwrap_or(&s.last_head).clone();
            s.branch_heads.insert(branch.into(), sha.clone());
            s.pushes.push((branch.into(), sha.clone(), force));
            let pushed = s.unpushed.remove(dir).unwrap_or_default();
            for c in pushed {
                s.commit_branches
                    .insert(s.branch_commits.len(), branch.into());
                s.branch_commits.push(c);
            }
            s.pr_head = sha.clone();
            let by_branch = s.ci_for_branches.get_mut(branch);
            if let Some(ci) = by_branch
                .and_then(VecDeque::pop_front)
                .or_else(|| s.ci_for_pushes.pop_front())
            {
                s.ci.insert(sha.clone(), ci);
            }
            sha
        }))
    }

    async fn main_head(&self, _repo: &RepoRef) -> Result<String> {
        Ok(self.with(|s| s.main_head.clone()))
    }

    async fn pr_head_sha(&self, _repo: &RepoRef, _pr: i32) -> Result<String> {
        Ok(self.with(|s| s.pr_head.clone()))
    }

    async fn ci_status(&self, _repo: &RepoRef, sha: &str) -> Result<CiStatus> {
        Ok(self.with(|s| s.ci.get(sha).cloned().unwrap_or(CiStatus::Pending)))
    }

    async fn ci_tests(&self, _repo: &RepoRef, _sha: &str) -> Result<Result<Vec<TestCase>, String>> {
        Ok(self.with(|s| {
            s.ci_cases
                .clone()
                .ok_or_else(|| "fake: no junit report".to_string())
        }))
    }

    async fn test_report(&self, _repo: &RepoRef, sha: &str) -> Result<Report> {
        Ok(self.with(|s| {
            if let Some(r) = s.reports.get(sha) {
                return r.clone();
            }
            let failed = match s.main_ci_at.get(sha).or_else(|| s.ci.get(sha)) {
                Some(CiStatus::Pending) => return Report::Pending,
                Some(CiStatus::NotStarted { url, reason }) => {
                    return Report::NotStarted {
                        url: url.clone(),
                        reason: reason.clone(),
                    };
                }
                Some(CiStatus::Failure { failed, .. }) => failed.clone(),
                _ => Vec::new(),
            };
            let mut cases = s.main_suite.clone();
            for f in failed {
                cases.retain(|c| c.classname != f.classname || c.name != f.name);
                cases.push(TestCase {
                    classname: f.classname,
                    name: f.name,
                    outcome: TestOutcome::Failed,
                });
            }
            Report::Cases(cases)
        }))
    }

    async fn parent_sha(&self, _repo: &RepoRef, sha: &str) -> Result<String> {
        Ok(self.with(|s| {
            s.parents
                .get(sha)
                .cloned()
                .unwrap_or_else(|| "base0".into())
        }))
    }

    async fn open_pr(
        &self,
        _repo: &RepoRef,
        _branch: &str,
        title: &str,
        body: &str,
    ) -> Result<i32> {
        Ok(self.with(|s| {
            s.prs.push((title.into(), body.into()));
            100 + s.prs.len() as i32
        }))
    }

    async fn edit_pr_body(&self, _repo: &RepoRef, pr: i32, body: &str) -> Result<()> {
        self.with(|s| s.pr_edits.push((pr, body.into())));
        Ok(())
    }

    async fn branch_commits(&self, _repo: &RepoRef, branch: &str) -> Result<Vec<BranchCommit>> {
        Ok(self.with(|s| {
            s.branch_commits
                .iter()
                .enumerate()
                .filter(|(i, _)| s.commit_branches.get(i).is_none_or(|b| b == branch))
                .map(|(_, c)| c.clone())
                .collect()
        }))
    }

    async fn pr_merge_sha(&self, _repo: &RepoRef, _pr: i32) -> Result<Option<String>> {
        Ok(Some("mergesha".into()))
    }

    async fn main_ci_status(&self, _repo: &RepoRef, sha: &str) -> Result<CiStatus> {
        Ok(self.with(|s| s.main_ci_at.get(sha).unwrap_or(&s.main_ci).clone()))
    }

    async fn restart_ci(&self, _repo: &RepoRef, sha: &str) -> Result<()> {
        self.with(|s| s.restarted.push(sha.into()));
        Ok(())
    }
}

#[async_trait]
impl StepRunner for Fake {
    async fn run(&self, req: &StepRequest) -> Result<StepResult> {
        let key = req
            .story_id
            .clone()
            .map(|id| (req.step.as_str().to_owned(), id));
        let wait = self.with(|s| {
            let keyed = key
                .as_ref()
                .is_some_and(|k| s.story_scripts.contains_key(k));
            keyed.then(|| {
                s.running += 1;
                s.max_running = s.max_running.max(s.running);
                s.run_time
            })
        });
        if let Some(t) = wait {
            tokio::time::sleep(t).await;
            self.with(|s| s.running -= 1);
        }
        self.with(|s| {
            if let Some(m) = &s.hold_runs {
                return Err(PlanWindowHeld(m.clone()).into());
            }
            s.runs.push(req.clone());
            let by_story = key.as_ref().and_then(|k| s.story_scripts.get_mut(k));
            let keyed = by_story.is_some();
            let script = match by_story {
                Some(q) => q.pop_front(),
                None => match req.step {
                    Step::Reproduce => s.reproduce.pop_front(),
                    Step::Fix => s.fix.pop_front(),
                    Step::Shape => s.shape.pop_front(),
                    Step::Design => s.design.pop_front(),
                    Step::Cut => s.cut.pop_front(),
                    Step::Rebase => s.rebase.pop_front(),
                    Step::Test => s.test.pop_front(),
                    Step::Build => s.build.pop_front(),
                    Step::Resolve => s.resolve.pop_front(),
                    Step::Accept => s.accept.pop_front(),
                    Step::Check => Some(s.check.pop_front().unwrap_or_else(|| {
                        StepScript::check(r#"{"verdict":"pass","findings":[]}"#)
                    })),
                },
            };
            let Some(mut script) = script else {
                bail!("fake: no {} script left", req.step.as_str());
            };
            let base_sha = if keyed {
                s.branch_heads
                    .get(&req.base_branch)
                    .cloned()
                    .unwrap_or_else(|| "base0".into())
            } else if matches!(req.step, Step::Reproduce | Step::Test) {
                // These start at the head of the default branch, whatever ran before.
                "base0".into()
            } else {
                s.last_head.clone()
            };
            let mut head = base_sha.clone();
            // The agent's handoff file, in the first commit of the run (SYS-32).
            if let Some(path) = &req.handoff {
                let text = match &script.handoff {
                    HandoffScript::Auto => Some(GOOD_HANDOFF.to_owned()),
                    HandoffScript::Text(t) => Some(t.clone()),
                    HandoffScript::Missing => None,
                };
                if let (Some(text), Some(c)) = (text, script.commits.first_mut()) {
                    c.files.push(path.clone());
                    c.added
                        .insert(path.clone(), text.lines().map(str::to_owned).collect());
                    s.files.insert(path.clone(), text);
                }
            }
            let mut made = Vec::new();
            for c in &mut script.commits {
                s.counter += 1;
                if c.parents.first().is_some_and(String::is_empty) {
                    c.parents[0] = head.clone();
                }
                c.sha = format!("sha{}", s.counter);
                s.parents.insert(c.sha.clone(), head.clone());
                made.push(BranchCommit {
                    message: c.message.clone(),
                    merge: c.parents.len() > 1,
                });
                head = c.sha.clone();
                if !keyed {
                    s.last_head = head.clone();
                }
            }
            let repo_dir = match (&script.check_json, req.step) {
                _ if keyed => {
                    s.counter += 1;
                    let dir = PathBuf::from(format!("/fake/run-{}", s.counter));
                    s.heads.insert(dir.clone(), head);
                    dir
                }
                (Some(json), Step::Check) => {
                    static DIRS: std::sync::atomic::AtomicU32 =
                        std::sync::atomic::AtomicU32::new(0);
                    let n = DIRS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let dir = std::env::temp_dir()
                        .join(format!("b42-fake-check-{}-{n}", std::process::id()));
                    std::fs::create_dir_all(dir.join(".b42"))?;
                    std::fs::write(dir.join(".b42/check.json"), json)?;
                    dir
                }
                _ if !script.work_files.is_empty() => {
                    static DIRS: std::sync::atomic::AtomicU32 =
                        std::sync::atomic::AtomicU32::new(0);
                    let n = DIRS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let dir = std::env::temp_dir()
                        .join(format!("b42-fake-work-{}-{n}", std::process::id()));
                    let mut files = script.work_files.clone();
                    if let Some(path) = &req.handoff {
                        match &script.handoff {
                            HandoffScript::Auto => files.push((path.clone(), GOOD_HANDOFF.into())),
                            HandoffScript::Text(t) => files.push((path.clone(), t.clone())),
                            HandoffScript::Missing => {}
                        }
                    }
                    for (path, text) in files {
                        let f = dir.join(path);
                        std::fs::create_dir_all(f.parent().unwrap())?;
                        std::fs::write(f, text)?;
                    }
                    dir
                }
                _ => PathBuf::from(format!("/fake/bug-{}", req.bug_id)),
            };
            if !made.is_empty() {
                s.unpushed.insert(repo_dir.clone(), made);
            }
            Ok(StepResult {
                status: script.status,
                repo_dir,
                base_sha,
                commits: script.commits,
                merge_head: req.merge_branch.as_ref().map(|_| s.merge_head.clone()),
            })
        })
    }
}

#[async_trait]
impl Queue for Fake {
    async fn enqueue(&self, _repo: &RepoRef, pr: i32, branch: &str) -> Result<i64> {
        Ok(self.with(|s| {
            let id = s.entries.len() as i64 + 1;
            let outcome = s.queue_outcomes.pop_front().unwrap_or(QueueEntryState {
                state: QueueState::Merged,
                detail: String::new(),
            });
            s.entries.insert(id, outcome);
            s.enqueued.push((pr, branch.into()));
            id
        }))
    }

    async fn entry(&self, id: i64) -> Result<QueueEntryState> {
        self.with(|s| match s.entries.get(&id) {
            Some(e) => Ok(e.clone()),
            None => bail!("fake: no queue entry {id}"),
        })
    }
}

#[async_trait]
impl Inbox for Fake {
    async fn raise_exception(
        &self,
        subject: &str,
        title: &str,
        body: &str,
        options: &[&str],
    ) -> Result<i64> {
        Ok(self.with(|s| {
            s.inbox.push((
                subject.into(),
                title.into(),
                body.into(),
                options.iter().map(|o| o.to_string()).collect(),
            ));
            s.inbox.len() as i64
        }))
    }

    async fn answer(&self, item: i64) -> Result<Option<String>> {
        Ok(self.with(|s| s.answers.get(&item).cloned()))
    }

    async fn answer_with_author(&self, item: i64) -> Result<Option<Answer>> {
        Ok(self.with(|s| {
            let option = s.answers.get(&item)?.clone();
            let (note, author) = match s.notes.get(&item) {
                Some(n) => n.clone(),
                None => (None, answered("owner", None, None)),
            };
            Some(Answer {
                option,
                note,
                author,
            })
        }))
    }
}
