//! The Design step of a feature (SYS-21, SYS-25). It runs when the owner has
//! approved T1 (`intent-ok`), adds a commit with the changed arc42 sections
//! (3 to 9) and any new ADRs to the design pull request, and moves the
//! feature to `designed`. The owner cannot send Design back (SYS-20 names
//! only `shaped -> idea` and `cut -> designed`), but the Check before T2 can:
//! a finding that names Design moves `cut -> intent-ok` once (ADR-0011,
//! SYS-31). Cut (F5) picks up `designed`.
//!
//! Failures follow Shape: a rejected result or an agent error is rerun once
//! with the reason as new input, then an `exception` item (SYS-9).

use crate::ids::Block;
use crate::shape::{FeatureLane, Outcome, branch, feature_md};
use crate::state::State;
use crate::store::Feature;
use anyhow::Result;
use b42_bug::handoff::{self, Work};
use b42_bug::playbook;
use b42_bug::ports::{CommitInfo, FailReason, RepoRef, Step, StepRequest, StepStatus};
use b42_pack::{DEFAULT_LIMIT, Inputs, Layout, build_pack, cited_ids};
use std::collections::BTreeMap;

pub const DESIGN: &str = include_str!("../../../playbooks/design.md");

/// ASSUMPTION: the arc42 folders are `docs/arc42/NN-<name>/` (as
/// `09-decisions` is) or files `docs/arc42/NN-<name>.md`; the section is the
/// two-digit prefix. Only the docs fix `09-decisions`.
pub(crate) fn section_of(path: &str) -> Option<(u32, &str)> {
    let rest = path.strip_prefix("docs/arc42/")?;
    let (head, tail) = rest.split_once('/').unwrap_or((rest, ""));
    let digits = head.get(..2)?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) || !head[2..].starts_with('-') {
        return None;
    }
    Some((digits.parse().ok()?, tail))
}

/// The number of an ADR file name `ADR-nnnn-<slug>.md`.
pub(crate) fn adr_number(name: &str) -> Option<u32> {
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
/// ADR folder before the run; `block` is the feature's reserved ADR range:
/// new ADRs continue consecutively after the block's ADRs already on the
/// branch (from its first number when there are none).
pub fn check_design(
    commits: &[CommitInfo],
    existing: &[String],
    block: Block,
) -> Result<(), String> {
    if commits.is_empty() {
        return Err("Design left no commit.".into());
    }
    let adr_dir = Layout::default().adr_dir;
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
    // ADRs of this feature's block already on the branch the run started from
    // (a rerun after a revise round): the new ones continue after them.
    let mut used: Vec<u32> = existing
        .iter()
        .filter_map(|e| adr_number(e))
        .filter(|n| block.contains(*n))
        .collect();
    used.sort_unstable();
    let on_branch = if used.is_empty() {
        String::new()
    } else {
        let names: Vec<String> = used.iter().map(|n| format!("{n:04}")).collect();
        format!(
            " The branch already has the ADRs {} of this range.",
            names.join(", ")
        )
    };
    let mut want = block.first;
    for n in &new {
        while used.contains(&want) {
            want += 1;
        }
        if !block.contains(*n) {
            return Err(format!(
                "A new ADR has the number {n:04}, outside the numbers reserved for this \
                 feature: {:04} to {:04}. Number new ADRs in {adr_dir} consecutively from \
                 {want:04}.{on_branch}",
                block.first,
                block.last(),
            ));
        }
        if *n != want {
            return Err(format!(
                "A new ADR has the number {n:04}. The next number in this feature's range \
                 {:04} to {:04} is {want:04}: start at {want:04}, then one more for each \
                 further ADR.{on_branch}",
                block.first,
                block.last(),
            ));
        }
        want += 1;
    }
    Ok(())
}

/// Prompt of the Design step: the `prompt` section, plus `retry` when there
/// is a note or a rejection to act on.
fn prompt(
    f: &Feature,
    issue_block: &str,
    previous: Option<&str>,
    adr: Block,
    handoff: &str,
) -> String {
    let n = f.issue_number.to_string();
    let (adr_from, adr_to) = (format!("{:04}", adr.first), format!("{:04}", adr.last()));
    let vars = [
        ("adr_from", adr_from.as_str()),
        ("adr_to", adr_to.as_str()),
        ("issue", issue_block),
        ("n", n.as_str()),
        ("title", f.title.as_str()),
        ("handoff", handoff),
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
        if self.held(f, repo).await? {
            return Ok(Outcome::Waiting);
        }
        let layout = Layout::default();
        let code = &self.ports.code;
        let adr = self.adr_block(f, repo).await?;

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
        let answers = self.answers_file(f).await?;
        let answered = answers.as_ref().map_or(0, |(_, t)| t.chars().count());
        let pack = build_pack(&Inputs {
            issue: &issue_block,
            docs: &docs,
            layout,
            previous: previous.as_deref(),
            note: f.input.as_deref(),
            limit: DEFAULT_LIMIT.saturating_sub(answered),
        });
        eprintln!("b42: feature {} (#{n}) design: {}", f.id, pack.listing());
        let mut files = pack.files();
        files.extend(answers);
        let hpath = handoff::path(Work::Feature, n, Step::Design).expect("design has a handoff");

        b42_store::unsaved::mark(&self.pool).await?;
        let res = self
            .ports
            .runner
            .run(&StepRequest {
                repo: repo.clone(),
                step: Step::Design,
                bug_id: f.id,
                story_id: None,
                prompt: prompt(f, &issue_block, previous.as_deref(), adr, &hpath),
                context_pack: files,
                base_branch: br.clone(),
                merge_branch: None,
                handoff: Some(hpath.clone()),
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
        // The handoff is the step's own output (SYS-32), not part of what Design may touch.
        let commits = handoff::strip(&res.commits, &hpath);
        if let Err(m) = check_design(&commits, &adrs, adr) {
            return self.retry_or_raise(f, "Design", "Design rejected", m).await;
        }
        let brief = match handoff::read(&res.repo_dir, &res.commits, &hpath) {
            Ok(t) => t,
            Err(m) => return self.retry_or_raise(f, "Design", "Design rejected", m).await,
        };
        // The branch holds the reviewed draft: only add, never force.
        code.push_branch(repo, &res.repo_dir, &br, false).await?;
        self.refresh_brief(f, repo, &br, Step::Design).await;
        if let Some(pr) = f.pr_number {
            self.ports
                .forge
                .comment(repo, n, &format!("Design added to #{pr}."))
                .await?;
        }
        f.input = None;
        f.retries = 0;
        f.transition(State::Designed)?;
        self.save_step(f, Step::Design, &hpath, &brief).await?;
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

    /// The feature's ADR range: 0009 to 0013, after ADR-0007 and ADR-0008.
    fn block() -> Block {
        Block { first: 9, count: 5 }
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
        assert_eq!(check_design(&ok, &existing(), block()), Ok(()));
    }

    #[test]
    fn sys21_a_rerun_after_a_revise_round_continues_after_the_blocks_adrs_on_the_branch() {
        // Design run 1 already added ADR-0009 on the branch; the rerun adds ADR-0010.
        let mut on_branch = existing();
        on_branch.push("ADR-0009-csv.md".into());
        let ok = c(&["docs/arc42/09-decisions/ADR-0010-more.md"]);
        assert_eq!(check_design(&ok, &on_branch, block()), Ok(()));
        // 0011 with 0010 missing is a gap.
        let gap = c(&["docs/arc42/09-decisions/ADR-0011-x.md"]);
        let e = check_design(&gap, &on_branch, block()).unwrap_err();
        assert!(
            e.contains("is 0010") && e.contains("already has the ADRs 0009"),
            "{e}"
        );
        // Reuse of 0009 is an edit of an existing ADR; outside the block is rejected.
        let reuse = c(&["docs/arc42/09-decisions/ADR-0009-csv.md"]);
        assert!(
            check_design(&reuse, &on_branch, block())
                .unwrap_err()
                .contains("existing ADR")
        );
        let out = c(&["docs/arc42/09-decisions/ADR-0020-x.md"]);
        assert!(
            check_design(&out, &on_branch, block())
                .unwrap_err()
                .contains("outside")
        );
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
            let e = check_design(&c(&[p]), &existing(), block()).unwrap_err();
            assert!(e.contains(p), "{p}: {e}");
        }
    }

    #[test]
    fn sys21_an_existing_adr_is_not_edited_and_numbers_run_from_the_range_start() {
        let e = check_design(
            &c(&["docs/arc42/09-decisions/ADR-0008-b.md"]),
            &existing(),
            block(),
        );
        assert!(e.unwrap_err().contains("existing ADR"));
        let e = check_design(
            &c(&["docs/arc42/09-decisions/ADR-0020-x.md"]),
            &existing(),
            block(),
        );
        assert!(e.unwrap_err().contains("outside the numbers reserved"));
        let e = check_design(
            &c(&["docs/arc42/09-decisions/ADR-0010-x.md"]),
            &existing(),
            block(),
        );
        assert!(e.unwrap_err().contains("is 0009"));
        let e = check_design(
            &c(&["docs/arc42/09-decisions/ADR-0008-new.md"]),
            &existing(),
            block(),
        );
        assert!(e.is_err());
        assert!(check_design(&[], &existing(), block()).is_err());
    }

    #[test]
    fn ids_adrs_must_lie_in_the_range_and_start_at_its_first_number() {
        // Another feature holds 0009 to 0013: this one reserved 0014 to 0018,
        // although ADR-0008 is the highest file (gaps are allowed).
        let b = Block {
            first: 14,
            count: 5,
        };
        let adr = |n: &str| format!("docs/arc42/09-decisions/ADR-{n}-x.md");
        let ok = c(&[&adr("0014"), &adr("0015")]);
        assert_eq!(check_design(&ok, &existing(), b), Ok(()));
        // Not from the range start, and a hole between two new ADRs.
        assert!(check_design(&c(&[&adr("0015")]), &existing(), b).is_err());
        assert!(check_design(&c(&[&adr("0014"), &adr("0016")]), &existing(), b).is_err());
        // Max + 1 of the folder is no longer the rule, and past the end fails.
        let e = check_design(&c(&[&adr("0009")]), &existing(), b).unwrap_err();
        assert!(e.contains("0014 to 0018"), "{e}");
        let six = c(&["14", "15", "16", "17", "18", "19"]
            .map(|n| adr(&format!("00{n}")))
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>());
        assert!(check_design(&six, &existing(), b).is_err());
    }

    #[test]
    fn sys21_an_empty_commit_saying_no_arc42_change_passes_and_nothing_else_empty_does() {
        let none: &[(&str, &[&str])] = &[];
        let ok = vec![commit("Design #1: no arc42 change", none)];
        assert_eq!(check_design(&ok, &existing(), block()), Ok(()));
        let silent = vec![commit("Design #1: t", none)];
        assert!(
            check_design(&silent, &existing(), block())
                .unwrap_err()
                .contains(NO_CHANGE)
        );
        let two = vec![
            commit("Design #1: no arc42 change", none),
            commit("Design #1: no arc42 change", none),
        ];
        assert!(check_design(&two, &existing(), block()).is_err());
    }

    #[test]
    fn sys21_the_design_playbook_renders_with_no_placeholder_left() {
        for s in ["prompt", "retry"] {
            let out = playbook::render(
                playbook::section(DESIGN, s).unwrap(),
                &[
                    ("adr_from", "0009"),
                    ("adr_to", "0013"),
                    ("issue", "Feature #1: t"),
                    ("n", "1"),
                    ("handoff", "docs/features/1/handoffs/x.md"),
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
