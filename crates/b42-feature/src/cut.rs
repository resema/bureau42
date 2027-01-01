//! The Cut step of a feature, T2 and the merge of the design pull request
//! (SYS-22 to SYS-24, SYS-25).
//!
//! `designed`: Cut runs, adds `docs/features/<n>/stories.toml` to the design
//! pull request and moves the feature to `cut`. `cut`: T2 auto-passes or
//! raises one Inbox item of kind `cut`; approve or auto-pass moves to
//! `cut-ok`. `cut-ok`: the pull request goes into the merge queue; when it
//! is merged, the plan is loaded into Postgres and the feature is `planned`.
//! When the queue fails with a conflict, Rebase (rebase.rs) merges the
//! default branch in and the pull request is queued again.
//!
//! Failures follow Shape: a rejected result or an agent error is rerun once
//! with the reason as new input, then an `exception` item (SYS-9).

use crate::check::{Gate, Note, Stage};
use crate::ids;
use crate::names;
use crate::ports::read_answer;
use crate::rebase::QUEUE_CONFLICT;
use crate::shape::{APPROVE, DROP, FeatureLane, Outcome, SEND_BACK, branch, feature_md};
use crate::state::State;
use crate::store::{self, Feature};
use crate::story::{has_word, named_test};
use anyhow::{Context, Result, bail};
use b42_bug::handoff::{self, Work};
use b42_bug::playbook;
use b42_bug::policy::Policy;
use b42_bug::ports::{CommitInfo, FailReason, QueueState, RepoRef, Step, StepRequest, StepStatus};
use b42_pack::{DEFAULT_LIMIT, Id, Inputs, Kind, Layout, Part, build_pack};
use globset::Glob;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

pub const CUT: &str = include_str!("../../../playbooks/cut.md");

/// The state a story has when it is loaded. ASSUMPTION: the docs name no
/// story states (G3 decides them); `waiting` is the one value F5 writes.
pub const STORY_WAITING: &str = "waiting";

pub fn stories_toml(issue: i32) -> String {
    format!("docs/features/{issue}/stories.toml")
}

/// What T2 needs to show the owner: why it asks, the plan, the ADRs the feature adds.
pub(crate) struct T2Facts {
    pub why: Vec<String>,
    pub stories: Vec<Story>,
    /// (path, text) of each ADR the feature adds.
    pub adrs: Vec<(String, String)>,
    /// What the Check step said (SYS-31): its first line and the findings still open.
    pub check: Note,
}

/// The body of the T2 item: the whole plan, the reasons, what each answer does.
pub(crate) fn t2_body(n: i32, title: &str, facts: &T2Facts) -> String {
    let mut out = format!(
        "{}\n\nFeature F{n} \"{title}\" is cut into {} stories.\n\nWhy you are asked: {}.\n",
        facts.check.first_line(),
        facts.stories.len(),
        facts.why.join("; ")
    );
    for (path, text) in &facts.adrs {
        out.push_str(&format!("\nADR added ({path}):\n\n{}\n", text.trim()));
    }
    out.push_str("\nThe stories:\n");
    for s in &facts.stories {
        let after = if s.after.is_empty() {
            "none".to_owned()
        } else {
            s.after.join(", ")
        };
        let name = s.n.map_or(s.id.clone(), |k| names::story(n, k, &s.id));
        out.push_str(&format!(
            "\n{name}: {}\n  After: {after}\n  Builds: {}\n  Paths: {}\n  What it does: {}\n",
            s.title,
            if s.builds.is_empty() {
                "none".to_owned()
            } else {
                s.builds.join(", ")
            },
            s.paths.join(", "),
            s.spec.trim()
        ));
        if !s.changes_tests.is_empty() {
            out.push_str(&format!(
                "  Changes existing tests: {}\n",
                s.changes_tests.join(", ")
            ));
        }
    }
    out.push_str(&facts.check.section());
    out.push_str(&format!(
        "\nWhat each answer does:\n\
         - {APPROVE}: the plan goes into the merge queue and, once merged, its stories are loaded\n\
         - {SEND_BACK}: Cut runs again with your note\n\
         - {DROP}: the feature is dropped\n"
    ));
    out
}

/// One story of the plan (ADR-0007).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Story {
    pub id: String,
    /// The story's number in the feature's plan, `F54.2` (ADR-0020). A plan loaded before the
    /// field existed may leave it out; [`check_cut`] does not.
    #[serde(default)]
    pub n: Option<i32>,
    /// The system requirements the story builds, `SYS-1` (SYS-58).
    #[serde(default)]
    pub builds: Vec<String>,
    pub title: String,
    /// ASSUMPTION: a story with no predecessor may leave `after` out.
    #[serde(default)]
    pub after: Vec<String>,
    pub paths: Vec<String>,
    pub spec: String,
    /// Existing tests on the default branch that pin behaviour this story changes, as
    /// `path::name` (owner's decision, 25 Dec; no ID). Test changes them and they must fail
    /// until Build.
    #[serde(default)]
    pub changes_tests: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct RawPlan {
    #[serde(default)]
    story: Vec<Story>,
}

/// Parse and validate `stories.toml` (SYS-22). `Err` is the text fed back to
/// the agent as new input.
///
/// ASSUMPTIONS: the file is an array of `[[story]]` tables; an id is one or
/// more of letters, digits, `-`, `_`, `.`; title and spec are not blank and
/// `paths` is not empty (the docs say each story has them, not what empty
/// means).
pub fn parse_plan(text: &str) -> Result<Vec<Story>, String> {
    let plan: RawPlan = toml::from_str(text).map_err(|e| {
        format!(
            "stories.toml is not valid: {}. It needs one [[story]] table per story with the \
             keys id, n, title, after, builds, paths and spec (changes_tests is optional).",
            e.message()
        )
    })?;
    let stories = plan.story;
    if stories.is_empty() {
        return Err("stories.toml has no story. Write at least one [[story]] table.".into());
    }
    let mut ids: BTreeSet<&str> = BTreeSet::new();
    let mut errs: Vec<String> = Vec::new();
    let mut numbers: BTreeSet<i32> = BTreeSet::new();
    for s in &stories {
        if let Some(k) = s.n {
            if k < 1 {
                errs.push(format!(
                    "story {:?}: n = {k} is not a positive number",
                    s.id
                ));
            } else if !numbers.insert(k) {
                errs.push(format!("story {:?}: n = {k} is used twice", s.id));
            }
        }
        for b in &s.builds {
            if sys_number(b).is_none() {
                errs.push(format!("story {:?}: builds {b:?} is not `SYS-n`", s.id));
            }
        }
        if s.id.is_empty()
            || !s
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        {
            errs.push(format!(
                "story id {:?} is not valid: use letters, digits, '-', '_' and '.'",
                s.id
            ));
        } else if !ids.insert(&s.id) {
            errs.push(format!("story id {:?} is used twice", s.id));
        }
        if s.title.trim().is_empty() || s.spec.trim().is_empty() {
            errs.push(format!("story {:?} needs a title and a spec outline", s.id));
        }
        if s.paths.is_empty() {
            errs.push(format!("story {:?} has no paths", s.id));
        }
        for p in &s.paths {
            if let Err(e) = Glob::new(p) {
                errs.push(format!(
                    "story {:?}: path glob {p:?} is invalid ({})",
                    s.id,
                    e.kind()
                ));
            }
        }
    }
    for s in &stories {
        for a in &s.after {
            if !ids.contains(a.as_str()) {
                errs.push(format!(
                    "story {:?} comes after {a:?}, which is not a story of the plan",
                    s.id
                ));
            }
        }
    }
    if !errs.is_empty() {
        return Err(format!("stories.toml is rejected: {}.", errs.join("; ")));
    }
    // A cycle: peel off stories whose predecessors are all peeled; what is
    // left is on or behind a cycle.
    let mut done: BTreeSet<&str> = BTreeSet::new();
    loop {
        let ready: Vec<&str> = stories
            .iter()
            .filter(|s| !done.contains(s.id.as_str()))
            .filter(|s| s.after.iter().all(|a| done.contains(a.as_str())))
            .map(|s| s.id.as_str())
            .collect();
        if ready.is_empty() {
            break;
        }
        done.extend(ready);
    }
    if done.len() < stories.len() {
        let stuck: Vec<&str> = stories
            .iter()
            .map(|s| s.id.as_str())
            .filter(|i| !done.contains(i))
            .collect();
        return Err(format!(
            "The `after` links of stories.toml form a cycle among: {}. Break the cycle.",
            stuck.join(", ")
        ));
    }
    Ok(stories)
}

fn sys_number(id: &str) -> Option<u32> {
    Id::parse(id)
        .filter(|id| id.kind == Kind::Sys)
        .map(|id| id.n)
}

/// SYS-58: every story builds a SYS that the branch's system.md has, and every SYS the design
/// pull request adds (in `branch_sys`, not in `main_sys`) is built by a story. A reused SYS
/// may be named but needs no story (ADR-0020 Q5 A).
pub fn check_builds(stories: &[Story], branch_sys: &str, main_sys: &str) -> Result<(), String> {
    let have = ids::headings(branch_sys, Kind::Sys);
    let mut built = BTreeSet::new();
    let mut errs: Vec<String> = Vec::new();
    for s in stories {
        for b in &s.builds {
            match sys_number(b) {
                Some(n) if have.contains(&n) => {
                    built.insert(n);
                }
                _ => errs.push(format!(
                    "story {:?} builds {b}, which docs/requirements/system.md does not have",
                    s.id
                )),
            }
        }
    }
    let main = ids::headings(main_sys, Kind::Sys);
    let left: Vec<String> = have
        .difference(&main)
        .filter(|n| !built.contains(n))
        .map(|n| format!("SYS-{n}"))
        .collect();
    if !left.is_empty() {
        errs.push(format!(
            "no story builds {}, which the design pull request adds",
            left.join(", ")
        ));
    }
    if errs.is_empty() {
        Ok(())
    } else {
        Err(format!("stories.toml is rejected: {}.", errs.join("; ")))
    }
}

/// SYS-59: `given` holds the (number, slug) pairs of the feature's earlier plans; none of the
/// numbers may now name another story.
pub fn check_numbers(stories: &[Story], given: &[(i32, String)]) -> Result<(), String> {
    let errs: Vec<String> = stories
        .iter()
        .filter_map(|s| {
            let k = s.n?;
            let (_, old) = given.iter().find(|(n, id)| *n == k && *id != s.id)?;
            Some(format!(
                "story {:?}: n = {k} was given to {old:?} by an earlier plan and is never reused",
                s.id
            ))
        })
        .collect();
    if errs.is_empty() {
        Ok(())
    } else {
        Err(format!("stories.toml is rejected: {}.", errs.join("; ")))
    }
}

/// Check what Cut committed (SYS-22): only `stories.toml` of this feature,
/// and a valid plan, each story with its `n` and what it builds. `file` is the text as the clone holds it, when it can be
/// read; else the lines the commits added stand in.
pub fn check_cut(
    issue: i32,
    commits: &[CommitInfo],
    file: Option<String>,
) -> Result<Vec<Story>, String> {
    if commits.is_empty() {
        return Err("Cut left no commit.".into());
    }
    let path = stories_toml(issue);
    let outside: Vec<&str> = commits
        .iter()
        .flat_map(|c| c.files.iter())
        .map(String::as_str)
        .filter(|f| *f != path)
        .collect();
    if !outside.is_empty() {
        return Err(format!(
            "The commit touches files Cut may not touch: {}. Only {path} is allowed.",
            outside.join(", ")
        ));
    }
    let text = file.unwrap_or_else(|| {
        commits
            .iter()
            .filter_map(|c| c.added.get(&path))
            .flatten()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    });
    if text.trim().is_empty() {
        return Err(format!("{path} is missing or empty."));
    }
    let stories = parse_plan(&text)?;
    let errs: Vec<String> = stories
        .iter()
        .flat_map(|s| {
            [
                s.n.is_none()
                    .then(|| format!("story {:?} has no number `n`", s.id)),
                s.builds
                    .is_empty()
                    .then(|| format!("story {:?} builds no SYS (`builds = [\"SYS-n\"]`)", s.id)),
            ]
        })
        .flatten()
        .collect();
    if errs.is_empty() {
        Ok(stories)
    } else {
        Err(format!("stories.toml is rejected: {}.", errs.join("; ")))
    }
}

/// Check every `changes_tests` entry of the plan. `on_main` holds the default branch's text of
/// the files the entries name (a missing file has no entry). The test must exist as
/// [`check_satisfied`](crate::story::check_satisfied) judges it: the file is there and the
/// function name is found in it.
///
/// ASSUMPTION: the file must also lie under the policy's test paths and inside the story's
/// `paths`; else the Test step could not edit it (SYS-39).
pub fn check_changes_tests(
    policy: &Policy,
    stories: &[Story],
    on_main: &BTreeMap<String, String>,
) -> Result<(), String> {
    let mut errs: Vec<String> = Vec::new();
    for s in stories {
        let mut set = globset::GlobSetBuilder::new();
        for p in &s.paths {
            set.add(Glob::new(p).map_err(|e| e.to_string())?);
        }
        let set = set.build().map_err(|e| e.to_string())?;
        for id in &s.changes_tests {
            let why = match named_test(id) {
                None => Some(format!("is not `{}`", policy.test_id_form())),
                Some((file, name)) if !on_main.get(file).is_some_and(|c| has_word(c, name)) => {
                    Some("does not exist on the default branch".to_owned())
                }
                Some((file, _)) if !policy.is_test_path(file) => {
                    Some("is not under the test paths".to_owned())
                }
                Some((file, _)) if !set.is_match(file) => {
                    Some("is in a file outside the story's paths".to_owned())
                }
                Some(_) => None,
            };
            if let Some(why) = why {
                errs.push(format!("story {:?}: changes_tests {id:?} {why}", s.id));
            }
        }
    }
    if errs.is_empty() {
        Ok(())
    } else {
        Err(format!("stories.toml is rejected: {}.", errs.join("; ")))
    }
}

/// The text before the first wildcard of a glob.
fn literal_prefix(p: &str) -> &str {
    &p[..p.find(['*', '?', '[', '{']).unwrap_or(p.len())]
}

/// Whether the globs `a` and `b` can name the same file.
///
/// ASSUMPTION: the docs say "match" and name no test. Two globs overlap when
/// either matches the other written as a path, or when their fixed leading
/// directories are nested (`src/**` and `src/secret/*.rs`). That errs towards
/// "overlap", so T2 is asked rather than skipped; a glob that cannot be read
/// counts as an overlap.
pub fn globs_overlap(a: &str, b: &str) -> bool {
    let (Ok(ga), Ok(gb)) = (Glob::new(a), Glob::new(b)) else {
        return true;
    };
    if ga.compile_matcher().is_match(b) || gb.compile_matcher().is_match(a) {
        return true;
    }
    let (pa, pb) = (literal_prefix(a), literal_prefix(b));
    pa.starts_with(pb) || pb.starts_with(pa)
}

/// The stories and the `never:` path they overlap, as `(story id, glob, never)`.
pub fn never_overlaps(stories: &[Story], never: &[String]) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for s in stories {
        for p in &s.paths {
            for n in never {
                if globs_overlap(p, n) {
                    out.push((s.id.clone(), p.clone(), n.clone()));
                }
            }
        }
    }
    out
}

/// Prompt of the Cut step: the `prompt` section, plus `retry` when there is
/// a note or a rejection to act on.
fn prompt(
    f: &Feature,
    issue_block: &str,
    previous: Option<&str>,
    handoff: &str,
    policy: &Policy,
) -> String {
    // What the playbook's examples look like in this repository.
    let (paths, changed) = if policy.is_rust() {
        (
            r#"["crates/export/src/**", "crates/export/tests/csv.rs"]"#,
            r#"["crates/export/tests/render.rs::render_empty"]"#,
        )
    } else {
        (
            r#"["src/export/**", "tests/test_export.py"]"#,
            r#"["tests/test_render.py::test_render_empty"]"#,
        )
    };
    let n = f.issue_number.to_string();
    let vars = [
        ("issue", issue_block),
        ("n", n.as_str()),
        ("title", f.title.as_str()),
        ("handoff", handoff),
        ("test_form", policy.test_id_form()),
        ("paths_example", paths),
        ("changes_example", changed),
        (
            "previous_attempt",
            previous.unwrap_or("(none: the earlier attempt left no commit)"),
        ),
        ("owner_note", f.input.as_deref().unwrap_or("(none)")),
    ];
    let mut p = playbook::render(
        playbook::section(CUT, "prompt").expect("cut playbook"),
        &vars,
    )
    .expect("cut playbook renders");
    if f.input.is_some() {
        p.push_str(
            &playbook::render(
                playbook::section(CUT, "retry").expect("cut playbook"),
                &vars,
            )
            .expect("cut playbook renders"),
        );
    }
    p
}

impl FeatureLane {
    // designed: run Cut, check the commit, add it to the pull request.
    pub(crate) async fn cut(&self, f: &mut Feature, repo: &RepoRef) -> Result<Outcome> {
        let n = f.issue_number;
        let br = branch(n);
        let pr = f.pr_number.context("designed without a pull request")?;
        if self.held(f, repo).await? {
            return Ok(Outcome::Waiting);
        }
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
        // The previous result is the plan of an earlier attempt, when there
        // is one (a send-back or a rerun).
        let previous = code.read_file(repo, &br, &stories_toml(n)).await?;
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
        let mut files = pack.files();
        files.extend(answers);
        // The intent and the design commits' files (SYS-25: "the previous
        // step's result"). ASSUMPTION: every `docs/arc42/` file the pull
        // request changes; added in path order while the size limit allows.
        let mut used: usize = answered + pack.parts.iter().map(Part::chars).sum::<usize>();
        let mut extra: Vec<(String, String)> = Vec::new();
        if let Some(t) = code.read_file(repo, &br, &feature_md(n)).await? {
            extra.push(("12-feature.md".into(), t));
        }
        let mut design_paths = self.ports.code.pr_files(repo, pr).await?;
        design_paths.retain(|p| p.starts_with("docs/arc42/") && p.ends_with(".md"));
        design_paths.sort();
        for path in design_paths {
            if let Some(t) = code.read_file(repo, &br, &path).await? {
                extra.push((format!("15-design-{}", path.replace('/', "_")), t));
            }
        }
        let mut left_out = Vec::new();
        for (name, text) in extra {
            let len = text.chars().count();
            if used + len <= DEFAULT_LIMIT {
                used += len;
                files.push((name, text));
            } else {
                left_out.push(name);
            }
        }
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let left = if left_out.is_empty() {
            "nothing left out".to_owned()
        } else {
            format!("left out for size: {}", left_out.join(", "))
        };
        eprintln!(
            "b42: feature {} (#{n}) cut: {}\n  in all: {} files, {used} chars; {left}",
            f.id,
            pack.listing(),
            files.len(),
        );

        let hpath = handoff::path(Work::Feature, n, Step::Cut).expect("cut has a handoff");
        let policy = self.policy(repo).await?;
        b42_store::unsaved::mark(&self.pool).await?;
        let res = self
            .ports
            .runner
            .run(&StepRequest {
                repo: repo.clone(),
                step: Step::Cut,
                bug_id: f.id,
                story_id: None,
                prompt: prompt(f, &issue_block, previous.as_deref(), &hpath, &policy),
                context_pack: files,
                base_branch: br.clone(),
                merge_branch: None,
                handoff: Some(hpath.clone()),
            })
            .await?;
        if let StepStatus::Failed { reason, detail } = res.status {
            let title = match reason {
                FailReason::Budget => "Cut step over budget",
                FailReason::Timeout => "Cut step timed out",
                FailReason::SameInput => "Cut step refused: same input",
                FailReason::AgentError => "Cut step failed",
            };
            return match reason {
                FailReason::AgentError => self.retry_or_raise(f, "Cut", title, detail).await,
                _ => self.raise(f, "Cut", title, detail).await,
            };
        }
        let file = b42_confined::read_to_string(&res.repo_dir, stories_toml(n)).ok();
        // The handoff is the step's own output (SYS-32), not part of what Cut may touch.
        let commits = handoff::strip(&res.commits, &hpath);
        let stories = match check_cut(n, &commits, file) {
            Ok(s) => s,
            Err(m) => return self.retry_or_raise(f, "Cut", "Cut rejected", m).await,
        };
        // The branch's system.md is as Design left it: Cut may only add the plan.
        let sys = Layout::default().sys_file;
        let branch_sys = code.read_file(repo, &br, &sys).await?.unwrap_or_default();
        let main_sys = code
            .read_file(repo, &repo.default_branch, &sys)
            .await?
            .unwrap_or_default();
        let given: Vec<(i32, String)> =
            sqlx::query_as("select n, story_id from story_numbers where feature_id = $1")
                .bind(f.id)
                .fetch_all(&self.pool)
                .await?;
        if let Err(m) = check_builds(&stories, &branch_sys, &main_sys)
            .and_then(|()| check_numbers(&stories, &given))
        {
            return self.retry_or_raise(f, "Cut", "Cut rejected", m).await;
        }
        let mut on_main = BTreeMap::new();
        for (path, _) in stories
            .iter()
            .flat_map(|s| &s.changes_tests)
            .filter_map(|id| named_test(id))
        {
            if let Some(t) = code.read_file(repo, &repo.default_branch, path).await? {
                on_main.insert(path.to_owned(), t);
            }
        }
        if stories.iter().any(|s| !s.changes_tests.is_empty()) {
            let policy = self.policy(repo).await?;
            if let Err(m) = check_changes_tests(&policy, &stories, &on_main) {
                return self.retry_or_raise(f, "Cut", "Cut rejected", m).await;
            }
        }
        let brief = match handoff::read(&res.repo_dir, &res.commits, &hpath) {
            Ok(t) => t,
            Err(m) => return self.retry_or_raise(f, "Cut", "Cut rejected", m).await,
        };
        // The branch holds the reviewed draft: only add, never force.
        code.push_branch(repo, &res.repo_dir, &br, false).await?;
        for s in &stories {
            sqlx::query(
                "insert into story_numbers (feature_id, n, story_id) values ($1, $2, $3) \
                 on conflict do nothing",
            )
            .bind(f.id)
            .bind(s.n)
            .bind(&s.id)
            .execute(&self.pool)
            .await?;
        }
        self.refresh_brief(f, repo, &br, Step::Cut).await;
        self.ports
            .forge
            .comment(repo, n, &format!("Story plan added to #{pr}."))
            .await?;
        f.input = None;
        f.retries = 0;
        f.transition(State::Cut)?;
        self.save_step(f, Step::Cut, &hpath, &brief).await?;
        Ok(Outcome::Advanced)
    }

    /// The `bureau42.toml` of the repository, from its default branch.
    async fn policy(&self, repo: &RepoRef) -> Result<Policy> {
        let toml = self
            .ports
            .code
            .read_file(repo, &repo.default_branch, "bureau42.toml")
            .await?;
        Policy::from_toml(toml.as_deref())
    }

    /// Why T2 cannot auto-pass (SYS-23); empty when it can. The daemon
    /// checks it on the pull request's files and `stories.toml`, not an agent.
    pub(crate) async fn t2_reasons(
        &self,
        f: &Feature,
        repo: &RepoRef,
        check: Note,
    ) -> Result<T2Facts> {
        let n = f.issue_number;
        let pr = f.pr_number.context("cut without a pull request")?;
        let adr_dir = Layout::default().adr_dir;
        // The pull request's files against the default branch: an ADR file in
        // it is one the feature adds (Design adds new ADRs only).
        let files = self.ports.code.pr_files(repo, pr).await?;
        let str_file = Layout::default().str_file;
        let changes_str = files.contains(&str_file);
        let adrs: Vec<String> = files
            .into_iter()
            .filter(|p| {
                p.strip_prefix(&format!("{adr_dir}/"))
                    .is_some_and(|name| name.starts_with("ADR-") && name.ends_with(".md"))
            })
            .collect();
        let text = self
            .ports
            .code
            .read_file(repo, &branch(n), &stories_toml(n))
            .await?
            .with_context(|| format!("{} is missing on the branch", stories_toml(n)))?;
        let stories = parse_plan(&text).map_err(|e| anyhow::anyhow!(e))?;
        let policy = self.policy(repo).await?;
        let mut adr_texts = Vec::new();
        for path in &adrs {
            let text = self
                .ports
                .code
                .read_file(repo, &branch(n), path)
                .await?
                .unwrap_or_default();
            adr_texts.push((path.clone(), text));
        }
        let mut why = Vec::new();
        if !adrs.is_empty() {
            why.push(format!("the pull request adds ADRs: {}", adrs.join(", ")));
        }
        // ADR-0035 point 8: no owner saw this StR change.
        if changes_str && self.bureau42_approved_t1(f).await? {
            why.push(format!(
                "the pull request changes {str_file} and bureau42 approved T1, unconfirmed"
            ));
        }
        for (id, glob, never) in never_overlaps(&stories, &policy.never) {
            why.push(format!(
                "story {id} may touch {glob}, which overlaps the never path {never}"
            ));
        }
        // SYS-31: T2 does not pass on its own while a finding is open, or when nothing checked
        // the plan.
        match &check {
            Note::NotChecked(why_not) => {
                why.push(format!("the Check step did not run: {}", why_not.trim()))
            }
            Note::Checked { open, .. } if !open.is_empty() => why.push(format!(
                "the Check step left {} finding(s) open",
                open.len()
            )),
            Note::Checked { .. } => {}
        }
        Ok(T2Facts {
            why,
            stories,
            adrs: adr_texts,
            check,
        })
    }

    /// Did bureau42 approve a T1 of this feature that the owner has not kept?
    /// ASSUMPTION: any such approval counts, also one before a later T1. The subject of an item
    /// names no repository, so this errs towards asking.
    async fn bureau42_approved_t1(&self, f: &Feature) -> Result<bool> {
        let items: Vec<i64> = sqlx::query_scalar(
            "select id from inbox_items \
             where kind = 'intent' and subject = $1 and answer = $2",
        )
        .bind(Self::subject(f))
        .bind(APPROVE)
        .fetch_all(&self.pool)
        .await?;
        for item in items {
            if b42_inbox::store::answered_by(&self.pool, item)
                .await?
                .unconfirmed
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    // cut: auto-pass, or raise T2 once and wait for the answer (SYS-23).
    pub(crate) async fn t2(&self, f: &mut Feature, repo: &RepoRef) -> Result<Outcome> {
        let n = f.issue_number;
        f.pr_number.context("cut without a pull request")?;
        let Some(item) = f.inbox_item_id else {
            // Before Check and before T2 is raised or passed.
            if self.held(f, repo).await? {
                return Ok(Outcome::Waiting);
            }
            // SYS-31: the design and the plan are checked before T2 is decided; a revise round
            // sends the feature back once to the earliest step a finding names.
            let check = match self.gate(f, repo, Stage::T2).await? {
                Gate::Done(note) => note,
                Gate::Revised => return Ok(Outcome::Advanced),
            };
            let facts = self.t2_reasons(f, repo, check).await?;
            if facts.why.is_empty() {
                // Auto-pass: no ADR and no overlap with a `never:` path.
                self.ports
                    .forge
                    .comment(
                        repo,
                        n,
                        "T2 passed on its own: no ADR, no `never` path, no open Check finding.",
                    )
                    .await?;
                f.retries = 0;
                f.transition(State::CutOk)?;
                return Ok(Outcome::Advanced);
            }
            let body = t2_body(n, &f.title, &facts);
            let id = self
                .ports
                .inbox
                .raise(
                    "cut",
                    &Self::subject(f),
                    &format!("Cut of F{n}: {}", f.title),
                    &body,
                    &[APPROVE, SEND_BACK, DROP],
                )
                .await?;
            // Persist at once: a crash after this must not raise a second item.
            f.inbox_item_id = Some(id);
            store::save(&self.pool, f).await?;
            return Ok(Outcome::Waiting);
        };
        let Some(a) = read_answer(self.ports.inbox.as_ref(), &self.pool, item).await? else {
            return Ok(Outcome::Waiting);
        };
        match a.option.as_str() {
            APPROVE => {
                f.input = None;
                f.retries = 0;
                f.inbox_item_id = None;
                f.transition(State::CutOk)?;
                Ok(Outcome::Advanced)
            }
            SEND_BACK => {
                let note = a.note().context("`send back` answered without a note")?;
                // The note is the next run's new input (SYS-9, SYS-20).
                f.input = Some(a.passed_on(note));
                f.retries = 0;
                f.inbox_item_id = None;
                f.transition(State::Designed)?;
                Ok(Outcome::Advanced)
            }
            DROP => self.drop_feature(f, repo).await,
            other => bail!("unknown answer {other:?} to the cut of feature {}", f.id),
        }
    }

    // cut-ok: queue the design pull request once; when it is merged, load the
    // plan and move to `planned` (SYS-24).
    // ASSUMPTION: "demo project only" is as for bugs (ADR-0002): the daemon
    // works on the registered repositories, which are the demo project; there
    // is no further check in code.
    pub(crate) async fn merge_plan(&self, f: &mut Feature, repo: &RepoRef) -> Result<Outcome> {
        let n = f.issue_number;
        let pr = f.pr_number.context("cut-ok without a pull request")?;
        let Some(entry) = f.queue_entry_id else {
            if self.held(f, repo).await? {
                return Ok(Outcome::Waiting);
            }
            let id = self.ports.queue.enqueue(repo, pr, &branch(n)).await?;
            // Persist at once: a crash after this must not queue a second entry.
            f.queue_entry_id = Some(id);
            store::save(&self.pool, f).await?;
            return Ok(Outcome::Advanced);
        };
        let e = self.ports.queue.entry(entry).await?;
        match e.state {
            // SYS-62: as `send back` at T2: the note is Cut's new input.
            QueueState::SentBack => {
                f.input = Some(e.detail);
                f.retries = 0;
                f.queue_entry_id = None;
                f.inbox_item_id = None;
                f.transition(State::Designed)?;
                Ok(Outcome::Advanced)
            }
            QueueState::Dropped => self.drop_feature(f, repo).await,
            QueueState::Queued | QueueState::Updating | QueueState::Checking => {
                Ok(Outcome::Waiting)
            }
            // ASSUMPTION: at most one automatic rebase per queue failure. A
            // conflict right after a rebase (`rebased` is still set) raises the
            // exception; its `retry` clears `rebased`, so the owner's retry
            // gets a rebase on the next conflict.
            QueueState::Failed if e.detail == QUEUE_CONFLICT && !f.rebased => {
                self.rebase(f, repo).await
            }
            QueueState::Failed | QueueState::Cancelled => {
                self.raise(
                    f,
                    "the merge of the design pull request",
                    "Merge queue ended without a merge",
                    format!("The merge queue ended {:?}: {}", e.state, e.detail),
                )
                .await
            }
            QueueState::Merged => {
                let Some(sha) = self.ports.code.pr_merge_sha(repo, pr).await? else {
                    return Ok(Outcome::Waiting);
                };
                let path = stories_toml(n);
                let text = self
                    .ports
                    .code
                    .read_file(repo, &sha, &path)
                    .await?
                    .with_context(|| format!("{path} is not in the merge commit {sha}"))?;
                let stories = match parse_plan(&text) {
                    Ok(s) => s,
                    Err(m) => {
                        return self
                            .raise(f, "the load of the plan", "The merged plan is invalid", m)
                            .await;
                    }
                };
                load_stories(&self.pool, f.id, &stories).await?;
                self.ports
                    .forge
                    .comment(
                        repo,
                        n,
                        &format!("Plan merged in #{pr}: {} stories.", stories.len()),
                    )
                    .await?;
                f.input = None;
                f.rebased = false;
                f.transition(State::Planned)?;
                Ok(Outcome::Stopped)
            }
        }
    }
}

/// Load the plan of feature `feature_id` into `stories`. A story that is
/// already there is left as it is (its state may have moved on), so loading
/// twice adds nothing.
pub async fn load_stories(pool: &sqlx::PgPool, feature_id: i64, stories: &[Story]) -> Result<()> {
    let mut tx = pool.begin().await?;
    for (i, s) in stories.iter().enumerate() {
        sqlx::query(
            "insert into stories (feature_id, story_id, position, title, after, paths, spec, state, \
             changes_tests, n, builds) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
             on conflict (feature_id, story_id) do nothing",
        )
        .bind(feature_id)
        .bind(&s.id)
        .bind(i as i32)
        .bind(&s.title)
        .bind(&s.after)
        .bind(&s.paths)
        .bind(&s.spec)
        .bind(STORY_WAITING)
        .bind(&s.changes_tests)
        .bind(s.n.unwrap_or(i as i32 + 1))
        .bind(&s.builds)
        .execute(&mut *tx)
        .await
        .context("cannot load story")?;
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use b42_bug::fakes::commit;

    const PLAN: &str = "[[story]]\nid = \"a\"\nn = 1\nbuilds = [\"SYS-1\"]\ntitle = \"A\"\nafter = []\npaths = [\"src/a/**\"]\n\
                        spec = \"Do a.\"\n\n[[story]]\nid = \"b\"\nn = 2\nbuilds = [\"SYS-1\"]\ntitle = \"B\"\nafter = [\"a\"]\n\
                        paths = [\"src/b.py\"]\nspec = \"Do b.\"\n";

    fn one(extra: &str) -> String {
        format!("[[story]]\nid = \"a\"\ntitle = \"A\"\npaths = [\"x\"]\nspec = \"s\"\n{extra}")
    }

    #[test]
    fn sys22_a_valid_plan_parses_in_order() {
        let p = parse_plan(PLAN).unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(
            (p[1].id.as_str(), p[1].after.clone()),
            ("b", vec!["a".to_string()])
        );
        // `after` may be left out.
        assert!(parse_plan(&one("")).is_ok());
    }

    #[test]
    fn sys22_cycles_unknown_links_duplicates_and_empty_plans_are_rejected() {
        let e = parse_plan(&PLAN.replace("after = []", "after = [\"b\"]")).unwrap_err();
        assert!(e.contains("cycle") && e.contains("a, b"), "{e}");
        let e = parse_plan(&one("after = [\"a\"]")).unwrap_err();
        assert!(e.contains("cycle"), "{e}");
        let e = parse_plan(&PLAN.replace("[\"a\"]", "[\"zzz\"]")).unwrap_err();
        assert!(e.contains("zzz"), "{e}");
        let e = parse_plan(&format!("{}\n{}", one(""), one(""))).unwrap_err();
        assert!(e.contains("used twice"), "{e}");
        assert!(parse_plan("").unwrap_err().contains("no story"));
        assert!(parse_plan("not toml [").is_err());
        let e = parse_plan(&one("").replace("[\"x\"]", "[\"src/[\"]")).unwrap_err();
        assert!(e.contains("invalid"), "{e}");
        assert!(parse_plan(&one("").replace("[\"x\"]", "[]")).is_err());
        assert!(parse_plan(&one("").replace("id = \"a\"", "id = \"a b\"")).is_err());
    }

    fn linked(k: i32, id: &str, builds: &str) -> String {
        format!(
            "[[story]]\nid = \"{id}\"\nn = {k}\nbuilds = [{builds}]\ntitle = \"t\"\npaths = [\"x\"]\n\
             spec = \"s\"\n"
        )
    }

    #[test]
    fn sys58_every_story_builds_a_sys_and_every_added_sys_is_built() {
        let main = "### SYS-1 Old\n";
        let branch = "### SYS-1 Old\n### SYS-2 New\n### SYS-3 New\n";
        let check = |toml: &str| check_builds(&parse_plan(toml).unwrap(), branch, main);
        // A reused SYS may be named; it needs no story (Q5 A).
        assert_eq!(check(&linked(1, "a", "\"SYS-2\", \"SYS-3\"")), Ok(()));
        assert_eq!(
            check(&linked(1, "a", "\"SYS-1\", \"SYS-2\", \"SYS-3\"")),
            Ok(())
        );
        let e = check(&linked(1, "a", "\"SYS-2\", \"SYS-9\"")).unwrap_err();
        assert!(
            e.contains("builds SYS-9") && e.contains("no story builds SYS-3"),
            "{e}"
        );
    }

    #[test]
    fn sys58_cut_needs_a_number_and_a_sys_per_story() {
        let ok = [commit(
            "Cut #3: t",
            &[("docs/features/3/stories.toml", &["x"])],
        )];
        let e = check_cut(3, &ok, Some(one(""))).unwrap_err();
        assert!(
            e.contains("no number `n`") && e.contains("builds no SYS"),
            "{e}"
        );
        assert!(check_cut(3, &ok, Some(linked(1, "a", "\"SYS-1\""))).is_ok());
        let e = check_cut(3, &ok, Some(linked(1, "a", "\"StR-1\""))).unwrap_err();
        assert!(e.contains("is not `SYS-n`"), "{e}");
    }

    #[test]
    fn sys59_a_number_is_positive_unique_and_never_given_to_another_story() {
        let e = parse_plan(&linked(0, "a", "")).unwrap_err();
        assert!(e.contains("not a positive number"), "{e}");
        let two = format!("{}\n{}", linked(1, "a", ""), linked(1, "b", ""));
        assert!(
            parse_plan(&two)
                .unwrap_err()
                .contains("n = 1 is used twice")
        );
        let plan = parse_plan(&linked(2, "c", "")).unwrap();
        let given = [(1, "c".to_owned()), (2, "b".to_owned())];
        let e = check_numbers(&plan, &given).unwrap_err();
        assert!(e.contains("n = 2 was given to \"b\""), "{e}");
        assert_eq!(check_numbers(&plan, &[(2, "c".to_owned())]), Ok(()));
    }

    #[test]
    fn sys22_only_stories_toml_may_change() {
        let ok = vec![commit(
            "Cut #3: t",
            &[("docs/features/3/stories.toml", &["x"])],
        )];
        assert!(check_cut(3, &ok, Some(PLAN.into())).is_ok());
        let bad = vec![commit(
            "Cut #3: t",
            &[
                ("docs/features/3/stories.toml", &["x"]),
                ("src/lib.rs", &["x"]),
            ],
        )];
        let e = check_cut(3, &bad, Some(PLAN.into())).unwrap_err();
        assert!(e.contains("src/lib.rs"), "{e}");
        let other = vec![commit(
            "Cut #3: t",
            &[("docs/features/4/stories.toml", &["x"])],
        )];
        assert!(check_cut(3, &other, Some(PLAN.into())).is_err());
        assert!(check_cut(3, &[], None).is_err());
        assert!(check_cut(3, &ok, Some(" \n".into())).is_err());
    }

    #[test]
    fn sys22_changes_tests_is_optional_in_the_plan() {
        assert!(parse_plan(&one("")).unwrap()[0].changes_tests.is_empty());
        let p = parse_plan(&one("changes_tests = [\"tests/test_a.py::test_x\"]")).unwrap();
        assert_eq!(p[0].changes_tests, ["tests/test_a.py::test_x"]);
    }

    #[test]
    fn sys22_a_changes_test_must_exist_on_the_default_branch_inside_the_story() {
        let policy = Policy::from_toml(None).unwrap();
        let on_main = BTreeMap::from([
            ("tests/test_a.py".to_string(), "def test_x():\n".to_string()),
            ("tests/test_b.py".to_string(), "def test_x():\n".to_string()),
        ]);
        let check = |id: &str| {
            let toml = one(&format!("changes_tests = [{id:?}]"))
                .replace("[\"x\"]", "[\"tests/test_a.py\"]");
            check_changes_tests(&policy, &parse_plan(&toml).unwrap(), &on_main)
        };
        assert!(check("tests/test_a.py::test_x").is_ok());
        assert!(check("tests/test_a.py::TestC::test_x[1]").is_ok());
        for bad in [
            "tests/test_a.py::test_gone",
            "tests/test_c.py::test_x",
            "tests/test_a.py",
            "../test_a.py::test_x",
        ] {
            assert!(check(bad).unwrap_err().contains(bad), "{bad}");
        }
        let e = check("tests/test_b.py::test_x").unwrap_err();
        assert!(e.contains("outside the story's paths"), "{e}");
    }

    #[test]
    fn sys23_globs_overlap_when_one_matches_the_other_or_their_roots_nest() {
        assert!(globs_overlap("src/payments/**", "src/payments/**"));
        assert!(globs_overlap("src/payments/pay.py", "src/payments/**"));
        assert!(globs_overlap("src/**", "src/secret/*.py"));
        assert!(globs_overlap("**", "infra/**"));
        assert!(!globs_overlap("src/a.py", "src/b/**"));
        assert!(!globs_overlap("tests/**", "infra/**"));
    }

    #[test]
    fn sys22_the_cut_prompt_forbids_tests_that_pin_interim_behaviour() {
        let p = playbook::section(CUT, "prompt").unwrap();
        assert!(
            p.contains("pins behaviour a later story of this plan changes"),
            "{p}"
        );
        assert!(
            p.contains("\"unchanged in this story\"") && p.contains("\"not yet\""),
            "{p}"
        );
    }

    #[test]
    fn sys22_the_cut_prompt_names_tests_as_the_repository_does() {
        let f = Feature {
            id: 1,
            repo_id: 1,
            issue_number: 3,
            title: "t".into(),
            repo_name: "r".into(),
            body: String::new(),
            state: "designed".into(),
            resume_state: None,
            pr_number: None,
            inbox_item_id: None,
            retries: 0,
            input: None,
            queue_entry_id: None,
            rebased: false,
            detail: String::new(),
        };
        let rust = Policy::from_toml(Some("acceptance = \"crates/a/tests/f<n>.rs\"")).unwrap();
        let p = prompt(&f, "i", None, "h.md", &rust);
        assert!(
            p.contains("`crates/<crate>/tests/<file>.rs::test_name`"),
            "{p}"
        );
        assert!(!p.contains(".py"), "{p}");
        let p = prompt(&f, "i", None, "h.md", &Policy::from_toml(None).unwrap());
        assert!(p.contains(
            "as `path/to/test_file.py::test_name`, for example \
             `[\"tests/test_render.py::test_render_empty\"]`"
        ));
    }

    #[test]
    fn sys22_the_cut_playbook_renders_with_no_placeholder_left() {
        for s in ["prompt", "retry"] {
            let out = playbook::render(
                playbook::section(CUT, s).unwrap(),
                &[
                    ("issue", "Feature #1: t"),
                    ("n", "1"),
                    ("handoff", "docs/features/1/handoffs/x.md"),
                    ("title", "t"),
                    ("previous_attempt", "old"),
                    ("test_form", "f"),
                    ("paths_example", "p"),
                    ("changes_example", "c"),
                    ("owner_note", "note"),
                ],
            )
            .unwrap();
            assert!(!out.contains("{n}") && !out.contains("{title}"), "{out}");
        }
    }
}
