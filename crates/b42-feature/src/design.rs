//! The Design step of a feature (SYS-21, SYS-25). It runs when the owner has
//! approved T1 (`intent-ok`), adds a commit with the changed arc42 sections
//! (3 to 9) and any new ADRs to the design pull request, and moves the
//! feature to `designed`. There is no send-back of Design in G2 (SYS-20 names
//! only `shaped -> idea` and `cut -> designed`); Cut (F5) picks up `designed`.
//!
//! Failures follow Shape: a rejected result or an agent error is rerun once
//! with the reason as new input, then an `exception` item (SYS-9).

use crate::shape::{FeatureLane, Outcome, branch, feature_md};
use crate::state::State;
use crate::store::{self, Feature};
use anyhow::Result;
use b42_bug::playbook;
use b42_bug::ports::{CommitInfo, FailReason, RepoRef, Step, StepRequest, StepStatus};
use b42_pack::{DEFAULT_LIMIT, Inputs, Layout, build_pack, cited_ids};
use std::collections::BTreeMap;

pub const DESIGN: &str = include_str!("../../../playbooks/design.md");

/// ASSUMPTION: the arc42 folders are `docs/arc42/NN-<name>/` (as
/// `09-decisions` is) or files `docs/arc42/NN-<name>.md`; the section is the
/// two-digit prefix. Only the docs fix `09-decisions`.
fn section_of(path: &str) -> Option<(u32, &str)> {
    let rest = path.strip_prefix("docs/arc42/")?;
    let (head, tail) = rest.split_once('/').unwrap_or((rest, ""));
    let digits = head.get(..2)?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) || !head[2..].starts_with('-') {
        return None;
    }
    Some((digits.parse().ok()?, tail))
}

/// The number of an ADR file name `ADR-nnnn-<slug>.md`.
fn adr_number(name: &str) -> Option<u32> {
    if !name.ends_with(".md") || !name.starts_with("ADR-") {
        return None;
    }
    match cited_ids(name).first() {
        Some(id) if id.kind == b42_pack::Kind::Adr => Some(id.n),
        _ => None,
    }
}

/// The message of Design's empty commit when a feature needs no arc42 change.
pub const NO_CHANGE: &str = "no arc42 change";

/// Check what Design committed (SYS-21). `existing` are the file names in the
/// ADR folder before the run.
pub fn check_design(commits: &[CommitInfo], existing: &[String]) -> Result<(), String> {
    if commits.is_empty() {
        return Err("Design left no commit.".into());
    }
    let adr_dir = Layout::default().adr_dir;
    let max = existing
        .iter()
        .filter_map(|n| adr_number(n))
        .max()
        .unwrap_or(0);
    let mut bad: Vec<String> = Vec::new();
    let mut new: Vec<u32> = Vec::new();
    let mut seen = 0;
    for path in commits.iter().flat_map(|c| c.files.iter()) {
        seen += 1;
        if path.split('/').any(|p| p == "..") {
            bad.push(path.clone());
            continue;
        }
        match section_of(path) {
            // ASSUMPTION: sections 3 to 8 may change in any file.
            Some((3..=8, _)) => {}
            // Section 9 holds the ADRs: only new ADR files, none edited.
            Some((9, _)) if path.strip_prefix(&format!("{adr_dir}/")).is_some() => {
                let name = &path[adr_dir.len() + 1..];
                match adr_number(name) {
                    Some(_) if existing.iter().any(|e| e == name) => {
                        return Err(format!(
                            "The commit changes the existing ADR {path}. Design may only add new \
                             ADRs; write a new one that replaces it."
                        ));
                    }
                    Some(n) if !name.contains('/') => {
                        if !new.contains(&n) {
                            new.push(n);
                        }
                    }
                    _ => bad.push(path.clone()),
                }
            }
            _ => bad.push(path.clone()),
        }
    }
    if !bad.is_empty() {
        return Err(format!(
            "The commit touches files Design may not touch: {}. Only the arc42 sections 3 to 9 \
             under docs/arc42/ and new ADR files {adr_dir}/ADR-nnnn-<slug>.md are allowed.",
            bad.join(", ")
        ));
    }
    if seen == 0 {
        // The owner's rule (2026-12-23): an ADR only for a real decision. A
        // feature that needs no arc42 change ends with one empty commit that
        // says so, instead of an ADR that only records "no change".
        if commits.len() == 1 && commits[0].message.contains(NO_CHANGE) {
            return Ok(());
        }
        return Err(format!(
            "Design changed no file. If the feature needs no arc42 change, make \
             one empty commit whose message contains \"{NO_CHANGE}\"."
        ));
    }
    new.sort_unstable();
    for (i, n) in new.iter().enumerate() {
        let want = max + 1 + i as u32;
        if *n != want {
            return Err(format!(
                "A new ADR has the number {n:04}. The next free number is {want:04}: one more \
                 than the highest ADR in {adr_dir}, then one more for each further ADR."
            ));
        }
    }
    Ok(())
}

/// Prompt of the Design step: the `prompt` section, plus `retry` when there
/// is a note or a rejection to act on.
fn prompt(f: &Feature, issue_block: &str, previous: Option<&str>) -> String {
    let n = f.issue_number.to_string();
    let vars = [
        ("issue", issue_block),
        ("n", n.as_str()),
        ("title", f.title.as_str()),
        (
            "previous_attempt",
            previous.unwrap_or("(none: the earlier attempt left no commit)"),
        ),
        ("owner_note", f.input.as_deref().unwrap_or("(none)")),
    ];
    let mut p = playbook::render(
        playbook::section(DESIGN, "prompt").expect("design playbook"),
        &vars,
    )
    .expect("design playbook renders");
    if f.input.is_some() {
        p.push_str(
            &playbook::render(
                playbook::section(DESIGN, "retry").expect("design playbook"),
                &vars,
            )
            .expect("design playbook renders"),
        );
    }
    p
}

impl FeatureLane {
    // intent-ok: run Design, check the commit, add it to the pull request.
    pub(crate) async fn design(&self, f: &mut Feature, repo: &RepoRef) -> Result<Outcome> {
        let n = f.issue_number;
        let br = branch(n);
        let layout = Layout::default();
        let code = &self.ports.code;

        // The documents the feature may cite, as the design branch has them.
        let mut docs = BTreeMap::new();
        for path in [&layout.sys_file, &layout.str_file] {
            if let Some(t) = code.read_file(repo, &br, path).await? {
                docs.insert(path.clone(), t);
            }
        }
        let adrs = code.list_dir(repo, &br, &layout.adr_dir).await?;
        for name in adrs.iter().filter(|a| a.ends_with(".md")) {
            let path = format!("{}/{name}", layout.adr_dir);
            if let Some(t) = code.read_file(repo, &br, &path).await? {
                docs.insert(path, t);
            }
        }
        // The intent: the feature's design document from the design PR.
        let previous = code.read_file(repo, &br, &feature_md(n)).await?;
        let issue_block = format!("Feature #{n}: {}\n\n{}", f.title, f.body.trim());
        let pack = build_pack(&Inputs {
            issue: &issue_block,
            docs: &docs,
            layout,
            previous: previous.as_deref(),
            note: f.input.as_deref(),
            limit: DEFAULT_LIMIT,
        });
        eprintln!("b42: feature {} (#{n}) design: {}", f.id, pack.listing());

        let res = self
            .ports
            .runner
            .run(&StepRequest {
                repo: repo.clone(),
                step: Step::Design,
                bug_id: f.id,
                prompt: prompt(f, &issue_block, previous.as_deref()),
                context_pack: pack.files(),
                base_branch: br.clone(),
            })
            .await?;
        if let StepStatus::Failed { reason, detail } = res.status {
            let title = match reason {
                FailReason::Budget => "Design step over budget",
                FailReason::Timeout => "Design step timed out",
                FailReason::SameInput => "Design step refused: same input",
                FailReason::AgentError => "Design step failed",
            };
            return match reason {
                FailReason::AgentError => self.retry_or_raise(f, "Design", title, detail).await,
                _ => self.raise(f, "Design", title, detail).await,
            };
        }
        if let Err(m) = check_design(&res.commits, &adrs) {
            return self.retry_or_raise(f, "Design", "Design rejected", m).await;
        }
        // The branch holds the reviewed draft: only add, never force.
        code.push_branch(repo, &res.repo_dir, &br, false).await?;
        if let Some(pr) = f.pr_number {
            self.ports
                .forge
                .comment(repo, n, &format!("Design added to #{pr}."))
                .await?;
        }
        f.input = None;
        f.retries = 0;
        f.transition(State::Designed)?;
        store::save(&self.pool, f).await?;
        Ok(Outcome::Advanced)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use b42_bug::fakes::commit;

    fn c(files: &[&str]) -> Vec<CommitInfo> {
        let f: Vec<(&str, &[&str])> = files.iter().map(|p| (*p, &["x"][..])).collect();
        vec![commit("Design #1: t", &f)]
    }

    fn existing() -> Vec<String> {
        vec!["ADR-0007-a.md".into(), "ADR-0008-b.md".into()]
    }

    #[test]
    fn sys21_arc42_sections_3_to_8_and_the_next_adr_pass() {
        let ok = c(&[
            "docs/arc42/05-building-blocks/export.md",
            "docs/arc42/08-concepts.md",
            "docs/arc42/09-decisions/ADR-0009-csv.md",
            "docs/arc42/09-decisions/ADR-0010-more.md",
        ]);
        assert_eq!(check_design(&ok, &existing()), Ok(()));
    }

    #[test]
    fn sys21_other_paths_and_sections_are_rejected() {
        for p in [
            "src/lib.rs",
            "docs/requirements/system.md",
            "docs/features/1/feature.md",
            "docs/arc42/01-introduction/x.md",
            "docs/arc42/10-quality/x.md",
            "docs/arc42/05-x/../../../etc/passwd",
            "docs/arc42/09-decisions/README.md",
        ] {
            let e = check_design(&c(&[p]), &existing()).unwrap_err();
            assert!(e.contains(p), "{p}: {e}");
        }
    }

    #[test]
    fn sys21_an_existing_adr_is_not_edited_and_numbers_are_the_next_free() {
        let e = check_design(&c(&["docs/arc42/09-decisions/ADR-0008-b.md"]), &existing());
        assert!(e.unwrap_err().contains("existing ADR"));
        let e = check_design(&c(&["docs/arc42/09-decisions/ADR-0012-x.md"]), &existing());
        assert!(e.unwrap_err().contains("next free number is 0009"));
        let e = check_design(
            &c(&["docs/arc42/09-decisions/ADR-0008-new.md"]),
            &existing(),
        );
        assert!(e.is_err());
        assert!(check_design(&[], &existing()).is_err());
    }

    #[test]
    fn sys21_an_empty_commit_saying_no_arc42_change_passes_and_nothing_else_empty_does() {
        let none: &[(&str, &[&str])] = &[];
        let ok = vec![commit("Design #1: no arc42 change", none)];
        assert_eq!(check_design(&ok, &existing()), Ok(()));
        let silent = vec![commit("Design #1: t", none)];
        assert!(
            check_design(&silent, &existing())
                .unwrap_err()
                .contains(NO_CHANGE)
        );
        let two = vec![
            commit("Design #1: no arc42 change", none),
            commit("Design #1: no arc42 change", none),
        ];
        assert!(check_design(&two, &existing()).is_err());
    }

    #[test]
    fn sys21_the_design_playbook_renders_with_no_placeholder_left() {
        for s in ["prompt", "retry"] {
            let out = playbook::render(
                playbook::section(DESIGN, s).unwrap(),
                &[
                    ("issue", "Feature #1: t"),
                    ("n", "1"),
                    ("title", "t"),
                    ("previous_attempt", "old"),
                    ("owner_note", "note"),
                ],
            )
            .unwrap();
            assert!(!out.contains("{n}") && !out.contains("{title}"), "{out}");
        }
    }
}
