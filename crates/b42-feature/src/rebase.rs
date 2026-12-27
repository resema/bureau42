//! The Rebase step of a feature: bring the design pull request up to date
//! with the default branch when the merge queue cannot (`cut-ok`).
//!
//! The merge queue ends an entry `failed` with "conflict with main" when
//! GitHub cannot update the branch. `merge_plan` (cut.rs) then runs this step
//! once for that failure: the agent merges the default branch's head into
//! `feature/<n>`, keeping both sides of every conflict (requirement and ADR
//! numbers are unique per feature, so a conflict between two features is
//! always "both added text" and nothing is renumbered). The branch is pushed
//! and the pull request is queued again. There is no state of its own: the
//! feature stays in `cut-ok`.
//!
//! Failures follow Shape: a rejected result or an agent error is rerun once
//! with the reason as new input, then an `exception` item (SYS-9).

use crate::design::section_of;
use crate::shape::{FeatureLane, Outcome, allowed_path, branch};
use crate::store::{self, Feature};
use anyhow::{Context, Result};
use b42_bug::handoff::{self, Work};
use b42_bug::playbook;
use b42_bug::ports::{CommitInfo, FailReason, RepoRef, Step, StepRequest, StepStatus};

pub const REBASE: &str = include_str!("../../../playbooks/rebase.md");

/// The detail the merge queue gives when GitHub cannot update the branch
/// (`b42-queue`, engine.rs). ASSUMPTION: this text is the whole contract; the
/// queue has no separate failure code.
pub const QUEUE_CONFLICT: &str = "conflict with main";

/// The paths a feature's design pull request may hold: what Shape (SYS-17),
/// Design (SYS-21) and Cut (SYS-22) may touch. ASSUMPTION: Design's rule that
/// no existing ADR is edited is not checked here; it needs the ADR folder as
/// it was, and the paths are against the default branch already.
fn allowed_in_pr(issue: i32, path: &str) -> bool {
    if path.split('/').any(|p| p == "..") {
        return false;
    }
    allowed_path(issue, path) || matches!(section_of(path), Some((3..=9, _)))
}

/// A line a conflict leaves in a file. ASSUMPTION: a line that is exactly
/// seven `=` counts too, so a Markdown heading underline of exactly seven
/// `=` is rejected; that is the price of catching a half-cleaned conflict.
pub(crate) fn is_marker(line: &str) -> bool {
    line.starts_with("<<<<<<<") || line.starts_with(">>>>>>>") || line == "======="
}

/// Check what Rebase committed: exactly one commit, a merge commit on top of
/// `base_sha` whose second parent is `merge_head` (the default branch's head
/// the runner fetched); no conflict marker; every path the pull request now
/// changes against the default branch is one the feature may change.
///
/// `files` and `added` of a merge commit are against its second parent (see
/// `CommitInfo::parents`), so they are the pull request's whole change.
pub fn check_rebase(
    issue: i32,
    base_sha: &str,
    merge_head: Option<&str>,
    commits: &[CommitInfo],
) -> Result<(), String> {
    let Some(merge_head) = merge_head else {
        return Err("The runner did not make the default branch available.".into());
    };
    let [c] = commits else {
        return Err(match commits.len() {
            0 => "Rebase left no commit. Merge `origin/<default branch>` and commit the merge."
                .to_owned(),
            n => format!(
                "Rebase left {n} commits. Leave exactly one: the merge commit, with \
                 origin/<default branch> as its second parent."
            ),
        });
    };
    if c.parents.len() != 2 {
        return Err(format!(
            "The commit is not a merge commit (it has {} parent(s)). Use `git merge`, not \
             a rebase or a cherry-pick.",
            c.parents.len()
        ));
    }
    if c.parents[1] != merge_head {
        return Err(format!(
            "The second parent of the merge is {}, not the default branch's head {merge_head}. \
             Merge origin/<default branch> into feature/{issue}, not the other way round.",
            c.parents[1]
        ));
    }
    if c.parents[0] != base_sha {
        return Err(format!(
            "The first parent of the merge is {}, not the feature branch's head {base_sha}.",
            c.parents[0]
        ));
    }
    let marked: Vec<&str> = c
        .added
        .iter()
        .filter(|(_, lines)| lines.iter().any(|l| is_marker(l)))
        .map(|(f, _)| f.as_str())
        .collect();
    if !marked.is_empty() {
        return Err(format!(
            "Conflict markers (<<<<<<<, ======= or >>>>>>>) are left in: {}. Resolve them by \
             keeping both sides.",
            marked.join(", ")
        ));
    }
    let outside: Vec<&str> = c
        .files
        .iter()
        .map(String::as_str)
        .filter(|f| !allowed_in_pr(issue, f))
        .collect();
    if !outside.is_empty() {
        return Err(format!(
            "The merged branch differs from the default branch in files the feature may not \
             touch: {}. Only docs/features/{issue}/, the requirement files, the arc42 sections \
             3 to 9 and new ADRs are allowed; touch nothing outside the files in conflict.",
            outside.join(", ")
        ));
    }
    Ok(())
}

/// Prompt of the Rebase step: the `prompt` section, plus `retry` when there
/// is a note or a rejection to act on.
fn prompt(
    f: &Feature,
    repo: &RepoRef,
    issue_block: &str,
    previous: Option<&str>,
    handoff: &str,
) -> String {
    let n = f.issue_number.to_string();
    let vars = [
        ("issue", issue_block),
        ("n", n.as_str()),
        ("title", f.title.as_str()),
        ("handoff", handoff),
        ("default_branch", repo.default_branch.as_str()),
        (
            "previous_attempt",
            previous.unwrap_or("(none: the earlier attempt left no commit)"),
        ),
        ("owner_note", f.input.as_deref().unwrap_or("(none)")),
    ];
    let mut p = playbook::render(
        playbook::section(REBASE, "prompt").expect("rebase playbook"),
        &vars,
    )
    .expect("rebase playbook renders");
    if f.input.is_some() {
        p.push_str(
            &playbook::render(
                playbook::section(REBASE, "retry").expect("rebase playbook"),
                &vars,
            )
            .expect("rebase playbook renders"),
        );
    }
    p
}

impl FeatureLane {
    // cut-ok, queue entry failed with a conflict: run Rebase, check the merge
    // commit, push it, and clear the entry so that the next tick queues the
    // pull request again.
    pub(crate) async fn rebase(&self, f: &mut Feature, repo: &RepoRef) -> Result<Outcome> {
        let n = f.issue_number;
        let br = branch(n);
        let pr = f.pr_number.context("cut-ok without a pull request")?;
        let code = &self.ports.code;

        let issue_block = format!("Feature #{n}: {}\n\n{}", f.title, f.body.trim());
        // The files the pull request changes: where the conflicts can be.
        let mut files = code.pr_files(repo, pr).await?;
        files.sort();
        let listing = format!(
            "The pull request #{pr} changes these files (against {}):\n\n{}\n",
            repo.default_branch,
            files
                .iter()
                .map(|p| format!("- {p}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
        let hpath = handoff::path(Work::Feature, n, Step::Rebase).expect("rebase has a handoff");
        b42_store::unsaved::mark(&self.pool).await?;
        let res = self
            .ports
            .runner
            .run(&StepRequest {
                repo: repo.clone(),
                step: Step::Rebase,
                bug_id: f.id,
                story_id: None,
                prompt: prompt(f, repo, &issue_block, None, &hpath),
                context_pack: vec![
                    ("00-issue.md".into(), issue_block.clone()),
                    ("10-pr-files.md".into(), listing),
                ],
                base_branch: br.clone(),
                merge_branch: Some(repo.default_branch.clone()),
                handoff: Some(hpath.clone()),
            })
            .await?;
        if let StepStatus::Failed { reason, detail } = res.status {
            let title = match reason {
                FailReason::Budget => "Rebase step over budget",
                FailReason::Timeout => "Rebase step timed out",
                FailReason::SameInput => "Rebase step refused: same input",
                FailReason::AgentError => "Rebase step failed",
            };
            return match reason {
                FailReason::AgentError => self.retry_or_raise(f, "Rebase", title, detail).await,
                _ => self.raise(f, "Rebase", title, detail).await,
            };
        }
        // The handoff is the step's own output (SYS-32), part of the merge commit.
        let commits = handoff::strip(&res.commits, &hpath);
        if let Err(m) = check_rebase(n, &res.base_sha, res.merge_head.as_deref(), &commits) {
            return self.retry_or_raise(f, "Rebase", "Rebase rejected", m).await;
        }
        let brief = match handoff::read(&res.repo_dir, &res.commits, &hpath) {
            Ok(t) => t,
            Err(m) => return self.retry_or_raise(f, "Rebase", "Rebase rejected", m).await,
        };
        self.keep_handoff(f, Step::Rebase, &brief).await?;
        // A merge on top of the branch: only add, never force.
        code.push_branch(repo, &res.repo_dir, &br, false).await?;
        self.refresh_brief(f, repo, &br, Step::Rebase).await;
        self.ports
            .forge
            .comment(
                repo,
                n,
                &format!(
                    "The merge queue found a conflict with {}; merged it into the branch of #{pr}.",
                    repo.default_branch
                ),
            )
            .await?;
        f.input = None;
        f.retries = 0;
        f.rebased = true;
        f.queue_entry_id = None;
        store::save(&self.pool, f).await?;
        Ok(Outcome::Advanced)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use b42_bug::fakes::merge_commit;

    fn merged(files: &[(&str, &[&str])]) -> Vec<CommitInfo> {
        let mut c = merge_commit("Merge", files, "main1");
        c.parents[0] = "feat1".into();
        vec![c]
    }

    fn check(commits: &[CommitInfo]) -> Result<(), String> {
        check_rebase(3, "feat1", Some("main1"), commits)
    }

    #[test]
    fn a_clean_merge_of_the_pr_files_passes() {
        let c = merged(&[
            ("docs/requirements/system.md", &["### SYS-9 x", "text"]),
            ("docs/features/3/feature.md", &["# F"]),
            ("docs/arc42/05-building-blocks/export.md", &["a"]),
            ("docs/arc42/09-decisions/ADR-0009-x.md", &["a"]),
            ("docs/features/3/stories.toml", &["a"]),
        ]);
        assert_eq!(check(&c), Ok(()));
    }

    #[test]
    fn markers_are_found_on_any_added_line() {
        for bad in ["<<<<<<< HEAD", "=======", ">>>>>>> origin/main"] {
            let c = merged(&[("docs/requirements/system.md", &["ok", bad])]);
            let e = check(&c).unwrap_err();
            assert!(e.contains("docs/requirements/system.md"), "{e}");
        }
        // `====` as an underline and `=======` inside text are not markers.
        let c = merged(&[("docs/features/3/feature.md", &["====", "a ======= b"])]);
        assert_eq!(check(&c), Ok(()));
    }

    #[test]
    fn the_commit_must_be_one_merge_from_the_branch_head_and_the_default_head() {
        assert!(check(&[]).unwrap_err().contains("no commit"));
        let two: Vec<CommitInfo> = merged(&[]).into_iter().chain(merged(&[])).collect();
        assert!(check(&two).unwrap_err().contains("2 commits"));
        let plain = vec![b42_bug::fakes::commit("x", &[])];
        assert!(check(&plain).unwrap_err().contains("not a merge commit"));
        let mut other_head = merged(&[]);
        other_head[0].parents[1] = "main0".into();
        assert!(check(&other_head).unwrap_err().contains("second parent"));
        let mut other_base = merged(&[]);
        other_base[0].parents[0] = "elsewhere".into();
        assert!(check(&other_base).unwrap_err().contains("first parent"));
        assert!(check_rebase(3, "feat1", None, &merged(&[])).is_err());
    }

    #[test]
    fn a_path_outside_what_the_feature_may_touch_is_rejected() {
        for bad in [
            "src/lib.rs",
            "docs/features/4/feature.md",
            "docs/arc42/01-introduction.md",
            "docs/features/3/../4/x.md",
        ] {
            let e = check(&merged(&[(bad, &["x"])])).unwrap_err();
            assert!(e.contains(bad), "{e}");
        }
    }

    #[test]
    fn the_rebase_playbook_renders_with_no_placeholder_left() {
        for s in ["prompt", "retry"] {
            let out = playbook::render(
                playbook::section(REBASE, s).unwrap(),
                &[
                    ("issue", "Feature #1: t"),
                    ("n", "1"),
                    ("handoff", "docs/features/1/handoffs/x.md"),
                    ("title", "t"),
                    ("default_branch", "main"),
                    ("previous_attempt", "old"),
                    ("owner_note", "note"),
                ],
            )
            .unwrap();
            assert!(
                !out.contains("{n}") && !out.contains("{default_branch}"),
                "{out}"
            );
            assert!(out.contains("origin/main"), "{out}");
        }
    }
}
