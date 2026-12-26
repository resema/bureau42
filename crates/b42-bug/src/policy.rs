//! The repository's `bureau42.toml` and the red and green proofs (SYS-2 to
//! SYS-5). All checks are pure: they look at what a step reports.

use crate::ports::{CommitInfo, FailedTest, TestCase, TestOutcome};
use anyhow::{Context, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};
use serde::Deserialize;
use std::time::Duration;

/// ASSUMPTION: when `bureau42.toml` has no `tests` key, the test paths are
/// `tests/**` (the demo project's layout). The owner has not confirmed this.
pub const DEFAULT_TEST_PATHS: &[&str] = &["tests/**"];
/// ASSUMPTION: fallback when `bureau42.toml` has no `test` key.
pub const DEFAULT_TEST_COMMAND: &str = "pytest --junitxml=junit.xml";

/// ASSUMPTION: how long the lane waits for CI on a pushed commit before it
/// raises an exception. No doc fixes the value; it matches the merge queue's
/// default check timeout (`b42_queue::RunOpts`, 30 minutes). The owner has not
/// confirmed this.
/// ASSUMPTION (G3 design Q3): at most 3 stories build at once per repository; the owner has not
/// confirmed this. `story_cap` in `bureau42.toml` overrides it.
pub const DEFAULT_STORY_CAP: usize = 3;

pub const DEFAULT_CI_TIMEOUT: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, Deserialize, Default)]
struct RawConfig {
    test: Option<String>,
    tests: Option<Vec<String>>,
    never: Option<Vec<String>>,
    /// Minutes.
    ci_timeout_minutes: Option<u64>,
    story_cap: Option<usize>,
    image: Option<String>,
    allow: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct Policy {
    pub test_command: String,
    /// Give up on pending CI for a pushed commit after this long.
    pub ci_timeout: Duration,
    /// SYS-37: most stories in `testing` or `building` at once per repository.
    pub story_cap: usize,
    pub test_paths: Vec<String>,
    pub never: Vec<String>,
    /// The agent image of the repository's runs; `None`: the runner's own.
    pub image: Option<String>,
    /// Tools an interactive run may use without asking, besides the adapter's list.
    pub allow: Vec<String>,
    tests: GlobSet,
    never_set: GlobSet,
}

fn globs(patterns: &[String]) -> Result<GlobSet> {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        b.add(Glob::new(p).with_context(|| format!("bad glob {p:?} in bureau42.toml"))?);
    }
    Ok(b.build()?)
}

impl Policy {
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
        let never = raw.never.unwrap_or_default();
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
        Ok(Policy {
            image: raw.image,
            allow,
            test_command: raw.test.unwrap_or_else(|| DEFAULT_TEST_COMMAND.into()),
            ci_timeout: raw
                .ci_timeout_minutes
                .map_or(DEFAULT_CI_TIMEOUT, |m| Duration::from_secs(m * 60)),
            story_cap,
            tests: globs(&test_paths)?,
            never_set: globs(&never)?,
            test_paths,
            never,
        })
    }

    pub fn is_test_path(&self, path: &str) -> bool {
        self.tests.is_match(path)
    }

    pub fn is_never_path(&self, path: &str) -> bool {
        self.never_set.is_match(path)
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

/// A test the reproduce commit added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddedTest {
    pub file: String,
    pub name: String,
}

impl AddedTest {
    /// `tests/test_model.py::test_x`, the form stored and shown.
    pub fn id(&self) -> String {
        format!("{}::{}", self.file, self.name)
    }
}

/// pytest: an added `def test_<name>` line in a `.py` file.
pub fn added_tests(commit: &CommitInfo) -> Vec<AddedTest> {
    let mut out = Vec::new();
    for (file, lines) in &commit.added {
        if !file.ends_with(".py") {
            continue;
        }
        for line in lines {
            let t = line.trim_start();
            let t = t.strip_prefix("async ").unwrap_or(t);
            if let Some(rest) = t.strip_prefix("def ")
                && rest.starts_with("test_")
                && let Some((name, _)) = rest.split_once('(')
            {
                out.push(AddedTest {
                    file: file.clone(),
                    name: name.trim().to_string(),
                });
            }
        }
    }
    out
}

/// What the reproduce commit looks like once accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedCommit {
    pub files: Vec<String>,
    pub tests: Vec<AddedTest>,
}

/// Structural red proof (SYS-2): exactly one commit, only under the test
/// paths, adding at least one test. `Err` is the text fed back as new input.
pub fn check_reproduce(policy: &Policy, commits: &[CommitInfo]) -> Result<RedCommit, String> {
    let red = check_test_commit(policy, commits)?;
    if red.tests.is_empty() {
        return Err("The reproduce commit adds no test (no new `def test_...`).".into());
    }
    Ok(red)
}

/// [`check_reproduce`] without the demand for a new test: the Test step of a story that changes
/// an existing test may add none.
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
    Ok(RedCommit {
        files: c.files.clone(),
        tests: added_tests(c),
    })
}

fn module_of(file: &str) -> String {
    file.trim_end_matches(".py").replace('/', ".")
}

/// JUnit name without the parametrization suffix.
fn base_name(name: &str) -> &str {
    name.split('[').next().unwrap_or(name)
}

fn matches(f: &FailedTest, t: &AddedTest) -> bool {
    let m = module_of(&t.file);
    base_name(&f.name) == t.name && (f.classname == m || f.classname.starts_with(&format!("{m}.")))
}

/// The red acceptance test an issue body's hidden marker names
/// (`<!-- b42:acceptance feature=<n> test=<path>::<name> -->`, written by
/// `b42_feature::accept::bug_marker`).
pub fn marked_test(body: &str) -> Option<String> {
    let (_, rest) = body.split_once("<!-- b42:acceptance feature=")?;
    let (_, rest) = rest.split_once(" test=")?;
    rest.split_once(" -->").map(|(test, _)| test.to_owned())
}

/// Did the test `id` (`<path>::<name>`, parametrization suffix included) run and pass? Absent
/// or skipped is no; so is one failed case among several of that name (in two classes).
pub fn passed(cases: &[TestCase], id: &str) -> bool {
    let Some((file, name)) = id.split_once("::") else {
        return false;
    };
    let m = module_of(file);
    let mut found = cases
        .iter()
        .filter(|c| {
            c.name == name && (c.classname == m || c.classname.starts_with(&format!("{m}.")))
        })
        .peekable();
    found.peek().is_some() && found.all(|c| c.outcome == TestOutcome::Passed)
}

/// Red proof on CI (SYS-3): CI failed, and every failing test is one the
/// commit added. `added` are stored ids (`file::name`). Returns the failing
/// test ids (`file::name`, parametrization suffix kept).
pub fn check_red_ci(failed: &[FailedTest], added: &[String]) -> Result<Vec<String>, String> {
    if failed.is_empty() {
        return Err(
            "CI failed on the reproduce commit but no test failed in the JUnit report.".into(),
        );
    }
    let added: Vec<AddedTest> = added
        .iter()
        .filter_map(|id| id.rsplit_once("::"))
        .map(|(file, name)| AddedTest {
            file: file.into(),
            name: name.into(),
        })
        .collect();
    let mut ids = Vec::new();
    let mut old = Vec::new();
    for f in failed {
        match added.iter().find(|t| matches(f, t)) {
            Some(t) => ids.push(format!("{}{}", t.id(), &f.name[base_name(&f.name).len()..])),
            None => old.push(format!("{}::{}", f.classname, f.name)),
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

/// [`check_red_ci`] for a bug marked with the red acceptance test `marked` (SYS-54): a test in
/// `base_red`, red before the reproduce commit, is tolerated unless it is in `known`. One test
/// the commit added (`added`) or `marked` must be red, so tests that were red already are no
/// proof. The ids returned include the tolerated ones: the fix has to turn those green too.
pub fn check_marked_red_ci(
    failed: &[FailedTest],
    known: &[String],
    added: &[String],
    marked: &str,
    base_red: &[FailedTest],
) -> Result<Vec<String>, String> {
    let named = |f: &FailedTest, ids: &[String]| check_red_ci(std::slice::from_ref(f), ids).is_ok();
    let (rest, tolerated): (Vec<FailedTest>, Vec<FailedTest>) =
        failed.iter().cloned().partition(|f| {
            named(f, known)
                || !base_red
                    .iter()
                    .any(|b| b.classname == f.classname && b.name == f.name)
        });
    let mut proof = added.to_vec();
    proof.push(marked.to_owned());
    if !failed.is_empty() && !failed.iter().any(|f| named(f, &proof)) {
        return Err(format!(
            "CI fails neither on a test the reproduce commit added nor on `{marked}`."
        ));
    }
    let mut ids = check_red_ci(&rest, known)?;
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
    if commits.is_empty() {
        return FixVerdict::Reject("The fix step produced no commit.".into());
    }
    let files: Vec<&String> = commits.iter().flat_map(|c| &c.files).collect();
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
        .filter(|f| repro_files.contains(f) || policy.is_test_path(f))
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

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
    fn sys2_added_tests_found_in_added_lines_only() {
        let c = commit(&[(
            "tests/test_a.py",
            &[
                "def test_one():",
                "    def test_nested_not():",
                "async def test_two(x):",
                "x = 1",
            ],
        )]);
        let names: Vec<_> = added_tests(&c).iter().map(AddedTest::id).collect();
        assert_eq!(
            names,
            [
                "tests/test_a.py::test_one",
                "tests/test_a.py::test_nested_not",
                "tests/test_a.py::test_two"
            ]
        );
    }

    #[test]
    fn sys3_failure_matches_by_name_without_params_and_by_module() {
        let added = vec!["tests/test_model.py::test_vat".to_string()];
        assert!(check_red_ci(&[ft("tests.test_model", "test_vat[0.19]")], &added).is_ok());
        assert!(check_red_ci(&[ft("tests.test_model.TestX", "test_vat")], &added).is_ok());
        assert!(check_red_ci(&[ft("tests.test_render", "test_vat")], &added).is_err());
        assert!(check_red_ci(&[ft("tests.test_model", "test_other")], &added).is_err());
        assert!(check_red_ci(&[], &added).is_err());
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
        let marked = "tests/acceptance/3/test_a.py::test_x";
        let added = vec!["tests/test_bug.py::test_new".to_string()];
        let (acc, new, old) = (
            ft("tests.acceptance.3.test_a", "test_x"),
            ft("tests.test_bug", "test_new"),
            ft("tests.test_story", "test_old"),
        );
        let base = [acc.clone(), old.clone()];
        let known = [added[0].clone(), marked.to_string()];
        let check = |failed: &[FailedTest], base: &[FailedTest]| {
            check_marked_red_ci(failed, &known, &added, marked, base)
        };
        assert_eq!(
            check(&[acc.clone(), old.clone()], &base).unwrap(),
            [marked, "tests.test_story::test_old"]
        );
        assert!(check(&[new.clone(), old.clone()], &base).is_ok());
        assert!(check(std::slice::from_ref(&old), &base).is_err());
        assert!(check(&[acc.clone(), old.clone()], &[]).is_err());
        assert!(check(&[acc, ft("tests.test_story", "test_other")], &base).is_err());
        assert!(check(&[], &base).is_err());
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
