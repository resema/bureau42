//! The repository's `bureau42.toml` and the red and green proofs (SYS-2 to
//! SYS-5). All checks are pure: they look at what a step reports.

use crate::ports::{CommitInfo, FailedTest, TestCase, TestOutcome};
use crate::stubs;
use crate::testid::{self, Acceptance};
use anyhow::{Context, Result};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use serde::Deserialize;
use std::time::Duration;

/// ASSUMPTION: when `bureau42.toml` has no `tests` key, the test paths are
/// `tests/**` (the demo project's layout). The owner has not confirmed this.
pub const DEFAULT_TEST_PATHS: &[&str] = &["tests/**"];
/// ASSUMPTION: fallback when `bureau42.toml` has no `test` key.
pub const DEFAULT_TEST_COMMAND: &str = "pytest --junitxml=junit.xml";
/// ASSUMPTION: where the acceptance tests of feature `<n>` are when `bureau42.toml` has no
/// `acceptance` key: a folder (trailing `/`) or one file.
pub const DEFAULT_ACCEPTANCE: &str = "tests/acceptance/<n>/";

/// ASSUMPTION: how long the lane waits for CI on a pushed commit before it
/// raises an exception. No doc fixes the value; it matches the merge queue's
/// default check timeout (`b42_queue::RunOpts`, 30 minutes). The owner has not
/// confirmed this.
/// ASSUMPTION (G3 design Q3): at most 3 stories build at once per repository; the owner has not
/// confirmed this. `story_cap` in `bureau42.toml` overrides it.
pub const DEFAULT_STORY_CAP: usize = 3;

/// ASSUMPTION (ADR-0030): at most 2 features are in `now` per repository before
/// the lane claims no further one; the owner has not confirmed this.
/// `feature_cap` in `bureau42.toml` overrides it.
pub const DEFAULT_FEATURE_CAP: usize = 2;

/// ASSUMPTION (#441): at most 2 bug agent steps run at once per repository; the
/// owner has not confirmed the default or the key. `bug_cap` in
/// `bureau42.toml` overrides it.
pub const DEFAULT_BUG_CAP: usize = 2;

pub const DEFAULT_CI_TIMEOUT: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, Deserialize, Default)]
struct RawConfig {
    test: Option<String>,
    tests: Option<Vec<String>>,
    never: Option<Vec<String>>,
    ask: Option<Vec<String>>,
    checks: Option<Vec<String>>,
    /// Minutes.
    ci_timeout_minutes: Option<u64>,
    story_cap: Option<usize>,
    feature_cap: Option<usize>,
    bug_cap: Option<usize>,
    image: Option<String>,
    allow: Option<Vec<String>>,
    acceptance: Option<String>,
    stubs: Option<String>,
    notes: Option<String>,
}

/// ASSUMPTION: the longest `notes`: they go into every prompt.
const MAX_NOTES: usize = 2000;

#[derive(Debug, Clone)]
pub struct Policy {
    pub test_command: String,
    /// Give up on pending CI for a pushed commit after this long.
    pub ci_timeout: Duration,
    /// SYS-37: most stories in `testing` or `building` at once per repository.
    pub story_cap: usize,
    /// The lane claims from `next` while fewer features are in `now`.
    pub feature_cap: usize,
    /// Read through [`Policy::bug_cap`].
    bug_cap: usize,
    pub test_paths: Vec<String>,
    pub never: Vec<String>,
    /// The agent image of the repository's runs; `None`: the runner's own.
    pub image: Option<String>,
    /// Tools an interactive run may use without asking, besides the adapter's list.
    pub allow: Vec<String>,
    /// A Test step may add empty stubs outside the test paths (SYS-68).
    pub stubs: bool,
    /// The repository's own rules, put into the prompt of every step (SYS-69).
    pub notes: Option<String>,
    /// The `acceptance` pattern, with `<n>` for the feature's issue number.
    acceptance: String,
    tests: GlobSet,
    never_set: GlobSet,
    /// Globs of the protected paths (SYS-62).
    pub ask: Vec<String>,
    ask_set: GlobSet,
    /// Checks that must succeed on a lane branch's commit (SYS-63); empty: none.
    pub checks: Vec<String>,
}

/// `fold`: ignore case, as the file system a release is built on does (`never`, `ask`).
fn globs(patterns: &[String], fold: bool) -> Result<GlobSet> {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        let glob = GlobBuilder::new(p).case_insensitive(fold).build();
        b.add(glob.with_context(|| format!("bad glob {p:?} in bureau42.toml"))?);
    }
    Ok(b.build()?)
}

impl Policy {
    /// SYS-221: most bug agent steps at once per repository.
    pub fn bug_cap(&self) -> usize {
        self.bug_cap
    }

    /// `toml` is the content of `bureau42.toml`, `None` when the repo has none.
    pub fn from_toml(toml: Option<&str>) -> Result<Policy> {
        let raw: RawConfig = match toml {
            Some(t) => toml::from_str(t).context("invalid bureau42.toml")?,
            None => RawConfig::default(),
        };
        let test_paths = raw
            .tests
            .unwrap_or_else(|| DEFAULT_TEST_PATHS.iter().map(|s| s.to_string()).collect());
        let story_cap = raw.story_cap.unwrap_or(DEFAULT_STORY_CAP);
        anyhow::ensure!(
            story_cap >= 1,
            "story_cap in bureau42.toml must be at least 1"
        );
        let feature_cap = raw.feature_cap.unwrap_or(DEFAULT_FEATURE_CAP);
        anyhow::ensure!(
            feature_cap >= 1,
            "feature_cap in bureau42.toml must be at least 1"
        );
        let bug_cap = raw.bug_cap.unwrap_or(DEFAULT_BUG_CAP);
        anyhow::ensure!(bug_cap >= 1, "bug_cap in bureau42.toml must be at least 1");
        let never = raw.never.unwrap_or_default();
        let ask = raw.ask.unwrap_or_default();
        if let Some(image) = &raw.image {
            anyhow::ensure!(
                is_local_image(image),
                "image in bureau42.toml must be a local image `b42-<name>[:<tag>]`, got {image:?}"
            );
        }
        let allow = raw.allow.unwrap_or_default();
        // They go on the CLI's command line, where a leading `-` would be a flag.
        anyhow::ensure!(
            !allow.iter().any(|t| t.starts_with('-')),
            "allow in bureau42.toml names tools, not flags: {allow:?}"
        );
        let acceptance = raw.acceptance.unwrap_or_else(|| DEFAULT_ACCEPTANCE.into());
        anyhow::ensure!(
            acceptance.contains("<n>")
                && !acceptance.starts_with('/')
                && !acceptance.contains("..")
                && ["/", ".py", ".rs"].iter().any(|e| acceptance.ends_with(e)),
            "acceptance in bureau42.toml must be a relative folder (ending in /) or a .py or .rs \
             file, with <n> for the feature number"
        );
        anyhow::ensure!(
            raw.stubs.as_deref().is_none_or(|s| s == "todo!()"),
            "stubs in bureau42.toml takes only \"todo!()\""
        );
        let notes = raw
            .notes
            .map(|n| n.trim().to_owned())
            .filter(|n| !n.is_empty());
        anyhow::ensure!(
            notes
                .as_ref()
                .is_none_or(|n| n.chars().count() <= MAX_NOTES),
            "notes in bureau42.toml must be at most {MAX_NOTES} characters"
        );
        Ok(Policy {
            stubs: raw.stubs.is_some(),
            notes,
            image: raw.image,
            allow,
            test_command: raw.test.unwrap_or_else(|| DEFAULT_TEST_COMMAND.into()),
            ci_timeout: raw
                .ci_timeout_minutes
                .map_or(DEFAULT_CI_TIMEOUT, |m| Duration::from_secs(m * 60)),
            story_cap,
            feature_cap,
            bug_cap,
            tests: globs(&test_paths, false)?,
            never_set: globs(&never, true)?,
            ask_set: globs(&ask, true)?,
            ask,
            checks: raw.checks.unwrap_or_default(),
            test_paths,
            never,
            acceptance,
        })
    }

    /// ASSUMPTION: a repository whose acceptance tests are `.rs` files is Rust; only the
    /// wording of prompts and errors depends on it.
    pub fn is_rust(&self) -> bool {
        self.acceptance.ends_with(".rs")
    }

    /// How a test is named in a story plan and a verdict.
    pub fn test_id_form(&self) -> &'static str {
        if self.is_rust() {
            "crates/<crate>/tests/<file>.rs::test_name"
        } else {
            "path/to/test_file.py::test_name"
        }
    }

    pub fn is_test_path(&self, path: &str) -> bool {
        self.tests.is_match(path)
    }

    pub fn is_never_path(&self, path: &str) -> bool {
        self.never_set.is_match(path)
    }

    /// A protected path (G5.Q2 A, SYS-62): a change to it merges only after the owner's word.
    /// `never` wins, so check [`Policy::is_never_path`] first.
    /// Where `ask` or `never` is set, a path with non-ASCII characters is protected too: the
    /// same file has more than one Unicode form, and no glob is matched against them all.
    pub fn is_ask_path(&self, path: &str) -> bool {
        let guarded = !(self.ask.is_empty() && self.never.is_empty());
        self.ask_set.is_match(path) || (guarded && !path.is_ascii())
    }

    /// Where the acceptance tests of feature issue `n` are.
    pub fn acceptance(&self, n: i32) -> Acceptance {
        Acceptance::new(&self.acceptance, n)
    }

    /// Whether the test case is an acceptance test of any feature.
    pub fn is_acceptance(&self, classname: &str) -> bool {
        Acceptance::any(&self.acceptance, classname)
    }
}

/// `b42-<name>[:<tag>]`: no registry, no namespace, no digest.
fn is_local_image(image: &str) -> bool {
    let (name, tag) = image.split_once(':').unwrap_or((image, "latest"));
    let ok = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    name.starts_with("b42-") && ok(name) && ok(tag)
}

/// What the reproduce commit looks like once accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedCommit {
    /// The files under the test paths.
    pub files: Vec<String>,
    /// The files outside them that hold stubs (SYS-68).
    pub stubs: Vec<String>,
}

/// Structural red proof (SYS-2), of a reproduce commit and of a Test commit: exactly one
/// commit, only under the test paths, and not empty. Whether it adds a test is seen in its CI
/// report ([`testid::added`]). `Err` is the text fed back as new input.
pub fn check_test_commit(policy: &Policy, commits: &[CommitInfo]) -> Result<RedCommit, String> {
    let [c] = commits else {
        return Err(format!(
            "The reproduce step must produce exactly one commit, it produced {}.",
            commits.len()
        ));
    };
    let outside: Vec<_> = c.files.iter().filter(|f| !policy.is_test_path(f)).collect();
    if !outside.is_empty() {
        return Err(format!(
            "The reproduce commit may only touch the test paths ({}), it touched: {}.",
            policy.test_paths.join(", "),
            outside
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if c.files.is_empty() {
        return Err("The reproduce commit adds no test.".into());
    }
    Ok(RedCommit {
        files: c.files.clone(),
        stubs: Vec::new(),
    })
}

/// [`check_test_commit`] for the Test step of a story: where the policy allows stubs, the
/// commit may also add them outside the test paths (SYS-68). It may only add lines there, on no
/// `never` path: in `.rs` files only what [`stubs::check_added`] takes, and in
/// `crates/<name>/Cargo.toml` only the whole minimal manifest of a new crate
/// ([`is_new_crate_manifest`]). A protected (`ask`) path is left to the merge queue, which asks
/// the owner anyway (ASSUMPTION).
pub fn check_story_test_commit(
    policy: &Policy,
    commits: &[CommitInfo],
) -> Result<RedCommit, String> {
    let [c] = commits else {
        return check_test_commit(policy, commits);
    };
    if !policy.stubs {
        return check_test_commit(policy, commits);
    }
    let (files, stubs): (Vec<String>, Vec<String>) = c
        .files
        .iter()
        .cloned()
        .partition(|f| policy.is_test_path(f));
    let reject = |why: String| {
        Err(format!(
            "Outside the test paths ({}) the Test commit may only add empty stubs: {why}",
            policy.test_paths.join(", ")
        ))
    };
    // A renamed path is only here, not in `files`.
    let removed: Vec<&str> = c
        .removed
        .keys()
        .map(String::as_str)
        .filter(|f| !policy.is_test_path(f))
        .collect();
    if !removed.is_empty() {
        return reject(format!(
            "it removes, changes or renames lines in {}. Only add lines.",
            removed.join(", ")
        ));
    }
    for f in &stubs {
        if policy.is_never_path(f) {
            return reject(format!("{f} is a path that is never to change."));
        }
        let added = c.added.get(f).map(Vec::as_slice).unwrap_or_default();
        if is_new_crate_manifest(f, added) {
            continue;
        }
        if !f.ends_with(".rs") {
            return reject(format!(
                "{f} is not a `.rs` file. The only exception is the manifest of a new crate, \
                 `crates/<name>/Cargo.toml`, with `[package]`, `name = \"<name>\"` and the \
                 `.workspace = true` keys {}, and nothing else.",
                MANIFEST_KEYS.join(", ")
            ));
        }
        if added.is_empty() {
            return reject(format!("{f} gains no line."));
        }
        if let Err(line) = stubs::check_added(added) {
            return reject(format!(
                "{f} adds {line}, which is not a declaration or a stub. Allowed: signatures, \
                 type, trait, impl and mod items, `use`, `#[derive]`, comments and braces; \
                 every function body is exactly `todo!()` or `unimplemented!()`."
            ));
        }
    }
    if files.is_empty() {
        return Err("The reproduce commit adds no test.".into());
    }
    Ok(RedCommit { files, stubs })
}

/// ASSUMPTION: "the workspace keys" of a new crate's manifest.
const MANIFEST_KEYS: [&str; 4] = ["version", "edition", "license", "publish"];

/// Whether `added` is the whole minimal manifest of the new crate at `path` (bug #268):
/// `[package]`, its folder's name and workspace keys; no dependencies, no other table. The
/// caller has refused removed lines. An existing member has a `[package]` already, so a commit
/// that only adds lines cannot pass one off as new: a second `[package]` does not load.
fn is_new_crate_manifest(path: &str, added: &[String]) -> bool {
    let Some(name) = path
        .strip_prefix("crates/")
        .and_then(|p| p.strip_suffix("/Cargo.toml"))
        .filter(|n| !n.contains('/'))
    else {
        return false;
    };
    let mut lines = added.iter().map(|l| l.trim()).filter(|l| !l.is_empty());
    if lines.next() != Some("[package]") {
        return false;
    }
    let name_line = format!("name = \"{name}\"");
    let mut named = false;
    let only_known = lines.all(|l| {
        if l == name_line {
            named = true;
            return true;
        }
        l.strip_suffix(".workspace = true")
            .is_some_and(|k| MANIFEST_KEYS.contains(&k))
    });
    named && only_known
}

/// Does a send-back note ask for a test?ASSUMPTION: it does when it has the word `test` or
/// `tests`; the owner has not confirmed this.
pub fn asks_for_test(note: &str) -> bool {
    note.split(|c: char| !c.is_alphanumeric())
        .any(|w| w.eq_ignore_ascii_case("test") || w.eq_ignore_ascii_case("tests"))
}

/// The red acceptance test an issue body's hidden marker names
/// (`<!-- b42:acceptance feature=<n> test=<path>::<name> -->`, written by
/// `b42_feature::accept::bug_marker`).
pub fn marked_test(body: &str) -> Option<String> {
    let (_, rest) = body.split_once("<!-- b42:acceptance feature=")?;
    let (_, rest) = rest.split_once(" test=")?;
    rest.split_once(" -->").map(|(test, _)| test.to_owned())
}

/// Did the test `id` (parametrization suffix included) run and pass? Absent or skipped is no;
/// so is one failed case among several of that name (in two classes).
pub fn passed(cases: &[TestCase], id: &str) -> bool {
    let mut found = cases
        .iter()
        .filter(|c| testid::names(id, &c.classname, &c.name) && full_name(id, &c.name))
        .peekable();
    found.peek().is_some() && found.all(|c| c.outcome == TestOutcome::Passed)
}

/// An id without a parametrization suffix is passed only by an unparametrized case.
fn full_name(id: &str, name: &str) -> bool {
    id.ends_with(name)
}

/// The failing case under the form `id` names it in: the report's, or `<path>::<test>`.
fn named_form(id: &str, classname: &str, name: &str) -> String {
    let base = testid::base_name(name);
    let suffix = &name[base.len()..];
    if id == testid::test_id(classname, name) {
        return id.to_owned();
    }
    if id == testid::test_id(classname, base) {
        return format!("{id}{suffix}");
    }
    let (file, rest) = id.split_once("::").unwrap_or((id, ""));
    let test = testid::base_name(rest.rsplit("::").next().unwrap_or(rest));
    format!("{file}::{test}{suffix}")
}

/// Red proof on CI (SYS-3): CI failed, and every failing test is one the commit added (not in
/// `base`, the report of its base commit) or one of `named` (stored ids the owner or a story
/// plan named). Returns the failing test ids, parametrization suffix kept.
pub fn check_red_ci(
    failed: &[FailedTest],
    named: &[String],
    base: &[TestCase],
) -> Result<Vec<String>, String> {
    if failed.is_empty() {
        return Err(
            "CI failed on the reproduce commit but no test failed in the JUnit report.".into(),
        );
    }
    let mut ids = Vec::new();
    let mut old = Vec::new();
    for f in failed {
        let (class, name) = (f.classname.as_str(), f.name.as_str());
        if let Some(id) = named.iter().find(|id| testid::names(id, class, name)) {
            ids.push(named_form(id, class, name));
        } else if testid::is_added(class, name, base) {
            ids.push(testid::test_id(class, name));
        } else {
            old.push(format!("{class}::{name}"));
        }
    }
    if old.is_empty() {
        Ok(ids)
    } else {
        Err(format!(
            "CI fails on tests the reproduce commit did not add: {}.",
            old.join(", ")
        ))
    }
}

/// [`check_red_ci`] for a bug marked with the red acceptance test `marked` (SYS-54): a test red
/// in `base`, before the reproduce commit, is tolerated unless it is in `known` (the marked
/// tests). One added test or `marked` must be red, so tests that were red already are no
/// proof. The ids returned include the tolerated ones: the fix has to turn those green too.
pub fn check_marked_red_ci(
    failed: &[FailedTest],
    known: &[String],
    marked: &str,
    base: &[TestCase],
) -> Result<Vec<String>, String> {
    let named = |f: &FailedTest, id: &str| testid::names(id, &f.classname, &f.name);
    let (rest, tolerated): (Vec<FailedTest>, Vec<FailedTest>) =
        failed.iter().cloned().partition(|f| {
            known.iter().any(|id| named(f, id))
                || !base.iter().any(|b| {
                    b.outcome == TestOutcome::Failed
                        && b.classname == f.classname
                        && b.name == f.name
                })
        });
    if !failed.is_empty()
        && !failed
            .iter()
            .any(|f| named(f, marked) || testid::is_added(&f.classname, &f.name, base))
    {
        return Err(format!(
            "CI fails neither on a test the reproduce commit added nor on `{marked}`."
        ));
    }
    let mut ids = check_red_ci(&rest, known, base)?;
    ids.extend(
        tolerated
            .iter()
            .map(|f| format!("{}::{}", f.classname, f.name)),
    );
    Ok(ids)
}

#[derive(Debug, PartialEq, Eq)]
pub enum FixVerdict {
    Accept,
    /// Fed back as new input for one retry.
    Reject(String),
    /// A `never` path was touched: SYS-8, no retry.
    Never(String),
}

/// Green proof, file rules (SYS-4, SYS-5). Fix commits may not touch a
/// `never` path, any file the reproduce commit touched, or any file under the
/// test paths (the prompt says "without changing any test file").
pub fn check_fix(policy: &Policy, commits: &[CommitInfo], repro_files: &[String]) -> FixVerdict {
    check_fix_allowing(policy, commits, repro_files, &[])
}

/// [`check_fix`] after a send-back that asks for a test: the test files in `allowed` may be
/// changed too, never one of `repro_files`.
pub fn check_fix_allowing(
    policy: &Policy,
    commits: &[CommitInfo],
    repro_files: &[String],
    allowed: &[String],
) -> FixVerdict {
    if commits.is_empty() {
        return FixVerdict::Reject("The fix step produced no commit.".into());
    }
    // A renamed path is only in `removed`, not in `files`.
    let mut files: Vec<&String> = commits
        .iter()
        .flat_map(|c| c.files.iter().chain(c.removed.keys()))
        .collect();
    files.sort_unstable();
    files.dedup();
    let never: Vec<_> = files.iter().filter(|f| policy.is_never_path(f)).collect();
    if !never.is_empty() {
        return FixVerdict::Never(format!(
            "The fix touches paths that are never to change: {}.",
            never
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let tests: Vec<_> = files
        .iter()
        .filter(|f| repro_files.contains(f) || (policy.is_test_path(f) && !allowed.contains(f)))
        .collect();
    if !tests.is_empty() {
        return FixVerdict::Reject(format!(
            "The fix must not change test files, it changed: {}.",
            tests
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    FixVerdict::Accept
}

/// What a Test or Reproduce run for an approved test change committed (bug #366): exactly one
/// commit that changes only test files the approved questions name (`approved`). Returns the
/// changed files; `Err` is the text fed back as new input.
pub fn check_test_change(
    policy: &Policy,
    commits: &[CommitInfo],
    approved: &[String],
) -> Result<Vec<String>, String> {
    let [c] = commits else {
        return Err(format!(
            "The test change must be exactly one commit, there are {}.",
            commits.len()
        ));
    };
    if c.parents.len() > 1 {
        return Err("The test change must not be a merge commit.".into());
    }
    // A renamed path is only in `removed`, not in `files`.
    let mut files: Vec<String> = c.files.iter().chain(c.removed.keys()).cloned().collect();
    files.sort();
    files.dedup();
    if files.is_empty() {
        return Err("The commit changes no test file.".into());
    }
    let other: Vec<&str> = files
        .iter()
        .filter(|f| !approved.contains(f) || !policy.is_test_path(f) || policy.is_never_path(f))
        .map(String::as_str)
        .collect();
    if !other.is_empty() {
        return Err(format!(
            "The test change may only change the test files the owner approved ({}), it changed: \
             {}.",
            approved.join(", "),
            other.join(", ")
        ));
    }
    Ok(files)
}

/// A line a conflict leaves in a file. ASSUMPTION: a line that is exactly
/// seven `=` counts too, so a Markdown heading underline of exactly seven
/// `=` is rejected; that is the price of catching a half-cleaned conflict.
pub fn is_marker(line: &str) -> bool {
    line.starts_with("<<<<<<<") || line.starts_with(">>>>>>>") || line == "======="
}

/// What the Fix step committed to bring the default branch into a bug branch that the merge
/// queue found in conflict (bug #205): exactly one merge commit on top of `base_sha` whose
/// second parent is `merge_head`, without conflict markers. The files of a merge commit are
/// against its second parent, so they are the pull request's whole change: no `never` path,
/// no test file but the reproduce commit's, and each of those still there. The handoffs are
/// not in `commits` (strip them first).
pub fn check_merge(
    policy: &Policy,
    base_sha: &str,
    merge_head: Option<&str>,
    commits: &[CommitInfo],
    repro_files: &[String],
) -> FixVerdict {
    let reject = |why: &str| FixVerdict::Reject(why.to_owned());
    let Some(merge_head) = merge_head else {
        return reject("The runner did not make the default branch available.");
    };
    let [c] = commits else {
        return reject(
            "Leave exactly one new commit: the merge commit, with origin/<default branch> as its \
             second parent.",
        );
    };
    if c.parents != [base_sha, merge_head] {
        return reject(
            "The commit is not a merge of the default branch's head into the bug branch. Use \
             `git merge origin/<default branch>` on the bug branch.",
        );
    }
    let marked: Vec<&str> = c
        .added
        .iter()
        .filter(|(_, lines)| lines.iter().any(|l| is_marker(l)))
        .map(|(f, _)| f.as_str())
        .collect();
    if !marked.is_empty() {
        return FixVerdict::Reject(format!(
            "Conflict markers are left in: {}. Resolve them.",
            marked.join(", ")
        ));
    }
    let never: Vec<&str> = c
        .files
        .iter()
        .map(String::as_str)
        .filter(|f| policy.is_never_path(f))
        .collect();
    if !never.is_empty() {
        return FixVerdict::Never(format!(
            "The merged branch changes paths that are never to change: {}.",
            never.join(", ")
        ));
    }
    let tests: Vec<&str> = c
        .files
        .iter()
        .filter(|f| policy.is_test_path(f) && !repro_files.contains(f))
        .map(String::as_str)
        .collect();
    if !tests.is_empty() {
        return FixVerdict::Reject(format!(
            "The merged branch differs from the default branch in test files the bug did not \
             add: {}.",
            tests.join(", ")
        ));
    }
    let lost: Vec<&str> = repro_files
        .iter()
        .filter(|f| !c.files.contains(f))
        .map(String::as_str)
        .collect();
    if !lost.is_empty() {
        return FixVerdict::Reject(format!(
            "The merge lost the bug's test in: {}. Keep both sides' tests.",
            lost.join(", ")
        ));
    }
    FixVerdict::Accept
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn bug205_a_merge_of_main_keeps_the_tests_and_leaves_no_marker() {
        let p = Policy::from_toml(Some("never = [\"bureau42.toml\"]")).unwrap();
        let repro = vec!["tests/t.py".to_string()];
        let merge = |files: &[(&str, &[&str])]| {
            let mut c = commit(files);
            c.parents = vec!["bug1".into(), "main1".into()];
            vec![c]
        };
        let check = |c: &[CommitInfo]| check_merge(&p, "bug1", Some("main1"), c, &repro);
        let test = ("tests/t.py", &["x"][..]);
        let src = ("src/a.py", &["y"][..]);
        assert_eq!(check(&merge(&[test, src])), FixVerdict::Accept);
        for bad in [
            merge(&[test, ("src/a.py", &["<<<<<<< HEAD"])]),
            merge(&[test, ("tests/other.py", &["x"])]),
            merge(&[src]),
            vec![commit(&[test, src])],
            vec![],
        ] {
            assert!(matches!(check(&bad), FixVerdict::Reject(_)), "{bad:?}");
        }
        assert!(matches!(
            check(&merge(&[test, ("bureau42.toml", &["x"])])),
            FixVerdict::Never(_)
        ));
    }

    /// A release is built on a file system that ignores case and Unicode normal form.
    #[test]
    fn sys62_ask_and_never_ignore_case_and_distrust_non_ascii_paths() {
        let p = Policy::from_toml(Some(
            "ask = [\"crates/q/**\"]\nnever = [\"Secret/**\"]\ntests = [\"tests/**\"]",
        ))
        .unwrap();
        assert!(p.is_ask_path("crates/q/SRC/engine.rs") && p.is_ask_path("Crates/Q/a"));
        assert!(p.is_never_path("secret/k") && p.is_never_path("SECRET/k"));
        assert!(!p.is_test_path("Tests/a.py"));
        // Kelvin sign, and `e` with a combining accent.
        for path in ["crates/\u{212a}/a", "src/e\u{301}.rs"] {
            assert!(p.is_ask_path(path), "{path}");
        }
        assert!(!p.is_ask_path("src/a.rs"));
        let only_never = Policy::from_toml(Some("never = [\"x/**\"]")).unwrap();
        assert!(only_never.is_ask_path("src/\u{e9}.rs"));
        assert!(
            !Policy::from_toml(None)
                .unwrap()
                .is_ask_path("src/\u{e9}.rs")
        );
    }

    #[test]
    fn sys37_story_cap_defaults_to_three_and_refuses_zero() {
        assert_eq!(Policy::from_toml(None).unwrap().story_cap, 3);
        assert_eq!(
            Policy::from_toml(Some("story_cap = 2")).unwrap().story_cap,
            2
        );
        assert!(Policy::from_toml(Some("story_cap = 0")).is_err());
    }

    #[test]
    fn image_and_allow_default_to_nothing_and_take_only_local_images() {
        let p = Policy::from_toml(None).unwrap();
        assert!(p.image.is_none() && p.allow.is_empty());
        let p = Policy::from_toml(Some(
            "image = \"b42-agent-rust:dev\"\nallow = [\"Bash(cargo:*)\"]",
        ))
        .unwrap();
        assert_eq!(p.image.as_deref(), Some("b42-agent-rust:dev"));
        assert_eq!(p.allow, ["Bash(cargo:*)"]);
        for bad in [
            "rust:1",
            "ghcr.io/x/b42-a",
            "b42-a/b",
            "b42-a@sha256:00",
            "b42-a:",
            "-v",
        ] {
            let toml = format!("image = \"{bad}\"");
            assert!(Policy::from_toml(Some(&toml)).is_err(), "{bad}");
        }
        assert!(Policy::from_toml(Some("allow = [\"--x\"]")).is_err());
    }

    fn commit(files: &[(&str, &[&str])]) -> CommitInfo {
        CommitInfo {
            sha: "c1".into(),
            message: "m".into(),
            files: files.iter().map(|(f, _)| f.to_string()).collect(),
            added: files
                .iter()
                .map(|(f, l)| (f.to_string(), l.iter().map(|s| s.to_string()).collect()))
                .collect::<BTreeMap<_, _>>(),
            removed: BTreeMap::new(),
            parents: vec![],
        }
    }

    fn ft(c: &str, n: &str) -> FailedTest {
        FailedTest {
            classname: c.into(),
            name: n.into(),
            message: String::new(),
            details: String::new(),
        }
    }

    #[test]
    fn sys68_stubs_need_the_key_and_only_add_lines_of_rust() {
        let rust =
            "stubs = \"todo!()\"\ntests = [\"crates/*/tests/**\"]\nnever = [\"crates/x/**\"]";
        let p = Policy::from_toml(Some(rust)).unwrap();
        let test = ("crates/a/tests/t.rs", &["fn t() {}"][..]);
        let stub = (
            "crates/a/src/lib.rs",
            &["pub fn f() {", "    todo!()", "}"][..],
        );
        let red = check_story_test_commit(&p, &[commit(&[test, stub])]).unwrap();
        assert_eq!(red.files, ["crates/a/tests/t.rs"]);
        assert_eq!(red.stubs, ["crates/a/src/lib.rs"]);
        // The bug lane, and a repository without the key: test paths only.
        assert!(check_test_commit(&p, &[commit(&[test, stub])]).is_err());
        let off = Policy::from_toml(Some("tests = [\"crates/*/tests/**\"]")).unwrap();
        assert!(check_story_test_commit(&off, &[commit(&[test, stub])]).is_err());
        for (bad, why) in [
            (
                ("crates/a/src/lib.rs", &["pub fn f() {", "    1", "}"][..]),
                "adds `1`",
            ),
            (
                ("crates/a/Cargo.toml", &["serde = 1"][..]),
                "not a `.rs` file",
            ),
            (("crates/x/src/lib.rs", &["mod a;"][..]), "never to change"),
            (("crates/a/src/gone.rs", &[][..]), "gains no line"),
        ] {
            let e = check_story_test_commit(&p, &[commit(&[test, bad])]).unwrap_err();
            assert!(e.contains(why), "{why}: {e}");
        }
        let mut c = commit(&[test, stub]);
        c.removed
            .insert("crates/a/src/lib.rs".into(), vec!["x".into()]);
        let e = check_story_test_commit(&p, &[c]).unwrap_err();
        assert!(e.contains("Only add lines"), "{e}");
        assert!(check_story_test_commit(&p, &[commit(&[stub])]).is_err());
        assert!(Policy::from_toml(Some("stubs = \"panic!()\"")).is_err());
    }

    #[test]
    fn bug268_only_the_minimal_manifest_of_a_crate_passes() {
        let ok = ["[package]", "name = \"a\"", "", "edition.workspace = true"];
        let check = |path: &str, lines: &[&str]| {
            let lines: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
            is_new_crate_manifest(path, &lines)
        };
        assert!(check("crates/a/Cargo.toml", &ok));
        for path in ["Cargo.toml", "crates/b/Cargo.toml", "crates/a/x/Cargo.toml"] {
            assert!(!check(path, &ok), "{path}");
        }
        for extra in [
            "[dependencies]",
            "serde = \"1\"",
            "build = \"x.rs\"",
            "autotests.workspace = true",
        ] {
            let lines = [&ok[..], &[extra]].concat();
            assert!(!check("crates/a/Cargo.toml", &lines), "{extra}");
        }
        assert!(!check("crates/a/Cargo.toml", &ok[1..]));
        assert!(!check("crates/a/Cargo.toml", &["[package]"]));
        assert!(!check("crates/a/Cargo.toml", &[]));
    }

    #[test]
    fn sys69_notes_are_short() {
        let p = Policy::from_toml(Some("notes = \"\"\"\nUse uv.\n\"\"\"")).unwrap();
        assert_eq!(p.notes.as_deref(), Some("Use uv."));
        assert!(Policy::from_toml(None).unwrap().notes.is_none());
        let long = format!("notes = \"{}\"", "x".repeat(2001));
        assert!(Policy::from_toml(Some(&long)).is_err());
    }

    #[test]
    fn sys2_config_defaults_and_overrides() {
        let p = Policy::from_toml(None).unwrap();
        assert!(p.is_test_path("tests/test_a.py"));
        assert!(!p.is_test_path("src/a.py"));
        let p = Policy::from_toml(Some(
            "test = \"make t\"\ntests = [\"spec/**\"]\nnever = [\".github/**\", \"bureau42.toml\"]",
        ))
        .unwrap();
        assert_eq!(p.test_command, "make t");
        assert!(p.is_test_path("spec/a.py") && !p.is_test_path("tests/a.py"));
        assert!(p.is_never_path(".github/workflows/ci.yml") && p.is_never_path("bureau42.toml"));
    }

    #[test]
    fn sys47_the_acceptance_key_is_checked() {
        let p = Policy::from_toml(Some("acceptance = \"crates/a/tests/f<n>.rs\"")).unwrap();
        assert_eq!(p.acceptance(4).path, "crates/a/tests/f4.rs");
        assert_eq!(
            Policy::from_toml(None).unwrap().acceptance(4).path,
            "tests/acceptance/4/"
        );
        for bad in ["tests/acceptance/", "/x/<n>/", "../<n>/", "tests/<n>"] {
            let toml = format!("acceptance = {bad:?}");
            assert!(Policy::from_toml(Some(&toml)).is_err(), "{bad}");
        }
    }

    fn case(classname: &str, name: &str, outcome: TestOutcome) -> TestCase {
        TestCase {
            classname: classname.into(),
            name: name.into(),
            outcome,
        }
    }

    #[test]
    fn sys3_red_proof_over_the_base_report_for_pytest_and_nextest() {
        use TestOutcome::{Failed, Passed};
        // (base report, failing test, named ids, ids of the proof or `None`)
        type Row = (
            &'static [(&'static str, &'static str)],
            (&'static str, &'static str),
            &'static [&'static str],
            Option<&'static str>,
        );
        let table: [Row; 10] = [
            (
                &[("tests.test_m", "test_old")],
                ("tests.test_m", "test_vat[0.19]"),
                &[],
                Some("tests/test_m.py::test_vat[0.19]"),
            ),
            (
                &[("tests.test_m", "test_vat[0.07]")],
                ("tests.test_m", "test_vat[0.19]"),
                &[],
                None,
            ),
            (
                &[],
                ("tests.test_m.TestX", "test_vat"),
                &[],
                Some("tests/test_m.py::test_vat"),
            ),
            // A collection error is no test.
            (&[], ("", "tests.test_m"), &[], None),
            (
                &[("tests.test_m", "test_vat")],
                ("tests.test_m", "test_vat"),
                &["tests/test_m.py::test_vat"],
                Some("tests/test_m.py::test_vat"),
            ),
            (
                &[("tests.test_m", "test_vat[1]")],
                ("tests.test_m", "test_vat[1]"),
                &["tests/test_m.py::TestX::test_vat"],
                Some("tests/test_m.py::test_vat[1]"),
            ),
            (
                &[],
                ("b42-bug::lane", "sys1"),
                &[],
                Some("b42-bug::lane::sys1"),
            ),
            (
                &[("b42-bug::lane", "sys1")],
                ("b42-bug::lane", "sys1"),
                &[],
                None,
            ),
            (
                &[("b42-bug::lane", "sys1")],
                ("b42-bug", "policy::tests::sys1"),
                &[],
                Some("b42-bug::policy::tests::sys1"),
            ),
            (
                &[("b42-bug::lane", "sys1")],
                ("b42-bug::lane", "sys1"),
                &["crates/b42-bug/tests/lane.rs::sys1"],
                Some("crates/b42-bug/tests/lane.rs::sys1"),
            ),
        ];
        for (base, (class, name), named, want) in table {
            let base: Vec<_> = base.iter().map(|(c, n)| case(c, n, Passed)).collect();
            let named: Vec<String> = named.iter().map(|s| s.to_string()).collect();
            let got = check_red_ci(&[ft(class, name)], &named, &base);
            assert_eq!(
                got.ok(),
                want.map(|w| vec![w.to_string()]),
                "{class} {name}"
            );
        }
        assert!(check_red_ci(&[], &[], &[]).is_err());
        // A module the base could not collect makes nothing new.
        let broken = [case("", "tests.test_m", Failed)];
        assert!(check_red_ci(&[ft("tests.test_m", "test_a")], &[], &broken).is_err());
    }

    #[test]
    fn sys54_passed_takes_only_that_test_run_and_passed() {
        use TestOutcome::{Failed, Passed, Skipped};
        let case = |classname: &str, name: &str, outcome| TestCase {
            classname: classname.into(),
            name: name.into(),
            outcome,
        };
        let id = "tests/acceptance/3/test_a.py::test_x[1]";
        let m = "tests.acceptance.3.test_a";
        assert!(passed(&[case(m, "test_x[1]", Passed)], id));
        assert!(passed(
            &[case(&format!("{m}.TestA"), "test_x[1]", Passed)],
            id
        ));
        assert!(!passed(&[], id));
        assert!(!passed(&[case(m, "test_x[1]", Skipped)], id));
        assert!(!passed(&[case(m, "test_x[1]", Failed)], id));
        assert!(!passed(&[case(m, "test_x[2]", Passed)], id));
        assert!(!passed(
            &[case("tests.acceptance.4.test_a", "test_x[1]", Passed)],
            id
        ));
        assert!(!passed(
            &[
                case(m, "test_x[1]", Passed),
                case(&format!("{m}.TestA"), "test_x[1]", Failed)
            ],
            id
        ));
    }

    #[test]
    fn sys54_marked_red_proof_tolerates_only_tests_red_at_the_base() {
        use TestOutcome::{Failed, Passed};
        let marked = "tests/acceptance/3/test_a.py::test_x";
        let (acc, new, old) = (
            ft("tests.acceptance.3.test_a", "test_x"),
            ft("tests.test_bug", "test_new"),
            ft("tests.test_story", "test_old"),
        );
        let base = [
            case("tests.acceptance.3.test_a", "test_x", Failed),
            case("tests.test_story", "test_old", Failed),
            case("tests.test_story", "test_other", Passed),
        ];
        let known = [marked.to_string()];
        let check = |failed: &[FailedTest], base: &[TestCase]| {
            check_marked_red_ci(failed, &known, marked, base)
        };
        assert_eq!(
            check(&[acc.clone(), old.clone()], &base).unwrap(),
            [marked, "tests.test_story::test_old"]
        );
        assert!(check(&[new, old.clone()], &base).is_ok());
        assert!(check(std::slice::from_ref(&old), &base).is_err());
        assert!(check(&[acc, ft("tests.test_story", "test_other")], &base).is_err());
        assert!(check(&[], &base).is_err());
        // A marked parametrized case is that case only.
        let one = "tests/acceptance/3/test_a.py::test_x[1]";
        let failed = [ft("tests.acceptance.3.test_a", "test_x[1]")];
        let base = [case("tests.acceptance.3.test_a", "test_x[1]", Failed)];
        assert_eq!(
            check_marked_red_ci(&failed, &[one.into()], one, &base).unwrap(),
            [one]
        );
    }

    #[test]
    fn sys4_fix_rules_never_repro_files_and_test_paths() {
        let p = Policy::from_toml(Some("never = [\"bureau42.toml\"]")).unwrap();
        let repro = vec!["helpers/fixture.py".to_string()];
        let c = |f: &str| vec![commit(&[(f, &["x"])])];
        assert_eq!(check_fix(&p, &c("src/a.py"), &repro), FixVerdict::Accept);
        assert!(matches!(
            check_fix(&p, &c("bureau42.toml"), &repro),
            FixVerdict::Never(_)
        ));
        assert!(matches!(
            check_fix(&p, &c("helpers/fixture.py"), &repro),
            FixVerdict::Reject(_)
        ));
        assert!(matches!(
            check_fix(&p, &c("tests/test_a.py"), &repro),
            FixVerdict::Reject(_)
        ));
        assert!(matches!(check_fix(&p, &[], &repro), FixVerdict::Reject(_)));
    }
}
