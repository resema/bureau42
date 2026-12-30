//! The handoff of an agent step and the brief on the pull request (SYS-32).
//!
//! Every step that commits to a pull request branch writes a handoff file in it, with the four
//! sections of [`SECTIONS`]. The description of the pull request is built from the commits of
//! the branch and those files, like v1's `pr_body()`: a run line, the commits, each handoff in
//! full. The pieces here are pure, except [`build_body`] and [`refresh`], which read the branch
//! through the code host.

use crate::ports::{BranchCommit, CodeHost, CommitInfo, RepoRef, Step};
use sqlx::PgPool;
use std::path::Path;

/// The sections of a handoff, in order.
pub const SECTIONS: [&str; 4] = ["State", "Assumptions", "Owner answers", "Next"];

/// GitHub's limit for a description is 65 536 characters; the brief stays below it.
pub const BODY_LIMIT: usize = 60_000;

/// Whose branch a handoff is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Work {
    Feature,
    /// ASSUMPTION: `docs/bugs/<n>/handoffs/<step>.md`; the owner named the feature path only.
    Bug,
}

/// The folder of the handoffs of issue `issue`.
pub fn dir(work: Work, issue: i32) -> String {
    match work {
        Work::Feature => format!("docs/features/{issue}/handoffs"),
        Work::Bug => format!("docs/bugs/{issue}/handoffs"),
    }
}

/// Where `step` writes its handoff. `None` for Check: it makes no commit (ADR-0011), so it
/// has nowhere to write one.
pub fn path(work: Work, issue: i32, step: Step) -> Option<String> {
    (step != Step::Check).then(|| format!("{}/{}.md", dir(work, issue), step.as_str()))
}

/// The handoff of a run, with `path` taken out of the commits' file lists so that the checks
/// of the step (the paths it may touch) do not see it. A commit is never dropped.
pub fn strip(commits: &[CommitInfo], path: &str) -> Vec<CommitInfo> {
    commits
        .iter()
        .map(|c| {
            let mut c = c.clone();
            c.files.retain(|f| f != path);
            c.added.remove(path);
            c.removed.remove(path);
            c
        })
        .collect()
}

/// The text of the handoff the run left: the file of the clone when it can be read, else the
/// lines the commits added. `Err` is the text fed back as new input: the file is missing, or
/// lacks one of the four sections.
pub fn read(dir: &Path, commits: &[CommitInfo], path: &str) -> Result<String, String> {
    let text = b42_confined::read_to_string(dir, path).unwrap_or_else(|_| {
        commits
            .iter()
            .filter_map(|c| c.added.get(path))
            .flatten()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    });
    check(&text, path)?;
    Ok(text)
}

/// The text has the four sections, each as a `## ` heading.
pub fn check(text: &str, path: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err(format!(
            "The handoff file {path} is missing or empty. Write it in the same commit, with the \
             sections {}.",
            sections_list()
        ));
    }
    let missing: Vec<&str> = SECTIONS
        .into_iter()
        .filter(|s| {
            !text.lines().any(|l| {
                l.trim()
                    .strip_prefix("##")
                    .is_some_and(|h| !h.starts_with('#') && h.trim().eq_ignore_ascii_case(s))
            })
        })
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "The handoff file {path} lacks the sections: {}. It needs {}.",
            missing
                .iter()
                .map(|s| format!("`## {s}`"))
                .collect::<Vec<_>>()
                .join(", "),
            sections_list()
        ))
    }
}

fn sections_list() -> String {
    SECTIONS
        .iter()
        .map(|s| format!("`## {s}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The order the handoffs are shown in: the order the steps run.
const STEP_ORDER: [&str; 6] = ["shape", "design", "cut", "rebase", "reproduce", "fix"];

fn order_key(path: &str) -> (usize, String) {
    let stem = path
        .rsplit('/')
        .next()
        .unwrap_or(path)
        .trim_end_matches(".md")
        .to_owned();
    (
        STEP_ORDER
            .iter()
            .position(|s| *s == stem)
            .unwrap_or(STEP_ORDER.len()),
        stem,
    )
}

/// Subject and body of a commit message, without its `Co-Authored-By:` lines.
fn subject_and_body(message: &str) -> (String, String) {
    let mut lines = message.lines().filter(|l| {
        !l.trim_start()
            .to_ascii_lowercase()
            .starts_with("co-authored-by:")
    });
    let subject = lines.next().unwrap_or("").trim().to_owned();
    let body: Vec<&str> = lines.collect();
    (subject, body.join("\n").trim().to_owned())
}

/// The description of a pull request. `top` comes first (the decision-first section of a
/// design pull request, owner decision 3), then `run_line`, then `## Commits` with each
/// commit's subject and body, oldest first, no merge commits, no `Co-Authored-By:` lines, then
/// each handoff in full under `## Handoff `<path>``. Cut at [`BODY_LIMIT`] characters.
pub fn pr_body(
    top: &str,
    run_line: &str,
    commits: &[BranchCommit],
    handoffs: &[(String, String)],
) -> String {
    let mut out = String::new();
    if !top.trim().is_empty() {
        out.push_str(top.trim_end());
        out.push_str("\n\n");
    }
    out.push_str(run_line.trim_end());
    out.push_str("\n\n## Commits\n");
    for c in commits.iter().filter(|c| !c.merge) {
        let (subject, body) = subject_and_body(&c.message);
        out.push_str(&format!("\n### {subject}\n\n"));
        if !body.is_empty() {
            out.push_str(&body);
            out.push('\n');
        }
    }
    let mut sorted: Vec<&(String, String)> = handoffs.iter().collect();
    sorted.sort_by_key(|(p, _)| order_key(p));
    for (path, text) in sorted {
        out.push_str(&format!("\n## Handoff `{path}`\n\n{}\n", text.trim_end()));
    }
    if out.chars().count() > BODY_LIMIT {
        const NOTE: &str = "\n\n(cut: the brief is longer than the limit)";
        let keep = BODY_LIMIT - NOTE.chars().count();
        out = out.chars().take(keep).collect::<String>() + NOTE;
    }
    out
}

/// The run line: the step and, when known, its run.
pub fn run_line(step: Step, run: Option<i64>) -> String {
    match run {
        Some(r) => format!("Step {} run {r}. Brief by bureau42.", step.as_str()),
        None => format!("Step {}. Brief by bureau42.", step.as_str()),
    }
}

/// The newest run of `step` for a feature or a bug, for the run line.
pub async fn last_run(pool: &PgPool, work: Work, id: i64, step: Step) -> Option<i64> {
    let col = match work {
        Work::Feature => "feature_id",
        Work::Bug => "bug_id",
    };
    sqlx::query_scalar(&format!(
        "select max(id) from step_runs where {col} = $1 and step = $2"
    ))
    .bind(id)
    .bind(step.as_str())
    .fetch_one(pool)
    .await
    .ok()
    .flatten()
}

/// The description built from what the branch holds now: its commits against the default
/// branch and every handoff file in `dir`.
pub async fn build_body(
    code: &dyn CodeHost,
    repo: &RepoRef,
    branch: &str,
    dir: &str,
    top: &str,
    run_line: &str,
) -> anyhow::Result<String> {
    let commits = code.branch_commits(repo, branch).await?;
    let mut handoffs = Vec::new();
    for name in code.list_dir(repo, branch, dir).await? {
        if !name.ends_with(".md") {
            continue;
        }
        let p = format!("{dir}/{name}");
        if let Some(t) = code.read_file(repo, branch, &p).await? {
            handoffs.push((p, t));
        }
    }
    Ok(pr_body(top, run_line, &commits, &handoffs))
}

/// Rebuild the description of pull request `pr`. Best effort: a step has already pushed when
/// this runs, and failing here must not make the lane run it again, so an error is logged.
pub async fn refresh(
    code: &dyn CodeHost,
    repo: &RepoRef,
    pr: i32,
    branch: &str,
    dir: &str,
    top: &str,
    run_line: &str,
) {
    let done = async {
        let body = build_body(code, repo, branch, dir, top, run_line).await?;
        code.edit_pr_body(repo, pr, &body).await
    };
    if let Err(e) = done.await {
        eprintln!("b42: brief of pull request #{pr}: {e:#}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::commit;

    const GOOD: &str =
        "## State\nx\n\n## Assumptions\nnone\n\n## Owner answers\nnone\n\n## Next\ny\n";

    fn bc(m: &str, merge: bool) -> BranchCommit {
        BranchCommit {
            message: m.into(),
            merge,
        }
    }

    #[test]
    fn sys32_the_paths_follow_the_lane_and_check_has_none() {
        assert_eq!(
            path(Work::Feature, 7, Step::Cut).unwrap(),
            "docs/features/7/handoffs/cut.md"
        );
        assert_eq!(
            path(Work::Bug, 3, Step::Fix).unwrap(),
            "docs/bugs/3/handoffs/fix.md"
        );
        assert_eq!(path(Work::Feature, 7, Step::Check), None);
    }

    #[test]
    fn sys32_a_handoff_needs_all_four_sections() {
        assert!(check(GOOD, "p").is_ok());
        assert!(check("", "p").unwrap_err().contains("missing or empty"));
        let e = check("## State\nx\n## Next\ny\n", "p").unwrap_err();
        assert!(
            e.contains("`## Assumptions`") && e.contains("`## Owner answers`"),
            "{e}"
        );
        assert!(!e.contains("lacks the sections: `## State`"), "{e}");
        // `###` is not a section.
        assert!(check(&GOOD.replace("## Next", "### Next"), "p").is_err());
    }

    #[test]
    fn sys32_the_handoff_is_read_from_the_added_lines_when_the_clone_has_no_file() {
        let lines: Vec<&str> = GOOD.lines().collect();
        let c = vec![commit("m", &[("docs/x/h.md", &lines)])];
        let t = read(Path::new("/nonexistent"), &c, "docs/x/h.md").unwrap();
        assert!(t.contains("## Owner answers"));
        assert!(read(Path::new("/nonexistent"), &c, "docs/x/other.md").is_err());
    }

    #[test]
    fn sys32_strip_takes_the_handoff_out_of_the_checked_files_and_keeps_every_commit() {
        let c = vec![
            commit("a", &[("t.py", &["x"]), ("h.md", &["y"])]),
            commit("b", &[("h.md", &["y"])]),
        ];
        let s = strip(&c, "h.md");
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].files, ["t.py"]);
        assert!(s[1].files.is_empty() && s[1].added.is_empty());
    }

    #[test]
    fn sys32_the_body_has_commits_oldest_first_without_merges_and_trailers_and_the_handoffs() {
        let commits = [
            bc("Shape #1: t\n\nWhy.\n\nCo-Authored-By: Claude <x@y>", false),
            bc("Merge main into feature/1", true),
            bc("Design #1: t", false),
        ];
        let handoffs = [
            ("d/design.md".to_owned(), "## State\nD\n".to_owned()),
            ("d/shape.md".to_owned(), "## State\nS\n".to_owned()),
        ];
        let b = pr_body("TOP", "Step design run 4.", &commits, &handoffs);
        assert!(
            b.starts_with("TOP\n\nStep design run 4.\n\n## Commits\n"),
            "{b}"
        );
        let (s, d) = (
            b.find("### Shape #1: t").unwrap(),
            b.find("### Design #1: t").unwrap(),
        );
        assert!(s < d && b.contains("Why."));
        assert!(
            !b.contains("Co-Authored-By") && !b.contains("Merge main"),
            "{b}"
        );
        // handoffs in step order, not the order given
        let (hs, hd) = (
            b.find("## Handoff `d/shape.md`").unwrap(),
            b.find("## Handoff `d/design.md`").unwrap(),
        );
        assert!(hs < hd);
        assert!(b.contains("## Handoff `d/shape.md`\n\n## State\nS\n"));
    }

    #[test]
    fn sys32_the_body_is_cut_at_the_limit_in_characters() {
        let big = "ä".repeat(70_000);
        let b = pr_body("", "r", &[], &[("p".into(), big)]);
        assert_eq!(b.chars().count(), BODY_LIMIT);
        assert!(b.ends_with("longer than the limit)"));
        let small = pr_body("", "r", &[], &[]);
        assert_eq!(small, "r\n\n## Commits\n");
    }
}
