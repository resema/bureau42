//! The story lane of G3 (G3.B2 and G3.B3): the Test and Build steps of one story, the red
//! and green proofs, the paths check, the story's pull request, its queueing and the Resolve step
//! (SYS-35, SYS-36, SYS-39, SYS-40; ADR-0012, ADR-0013, ADR-0014).
//!
//! It is the bug lane's loop (`b42_bug::lane`) for a row of `stories`, and it reuses the bug
//! lane's checks instead of writing them again: [`b42_bug::policy::check_test_commit`] and
//! [`check_red_ci`] are the red proof, [`check_fix`] is the green proof's file rule, the
//! bug lane's ports are the ports. What differs: the branch is `story/<n>/<id>`, every changed
//! file must lie inside the story's `paths` (SYS-39), a `never:` path is rerun once like any
//! other violation (design §2), and the green pull request goes into the bug lane's merge queue.
//!
//! One entry point, [`StoryLane::tick`]: B1's scheduler sets a story `ready` and ticks it until
//! it comes to rest. A tick does at most one unit of work and never blocks on CI: a wait is a
//! poll.
//!
//! The states the lane uses in `stories.state`:
//!
//! ```text
//! ready ──Test──► testing ──red CI ok──► building ──Build──► (green_sha set)
//!   ▲                                       ▲                     │ green CI ok, PR opened
//!   └── retry ── exception ── retry ────────┘                     ▼
//!                                                               green ──queue──► queued ──merged──► shipped
//! ```
//!
//! A Test run may also end `ready ──Test──► satisfied` (ASSUMPTION, owner's decision 24 Dec): the
//! behaviour is already on the default branch. The run makes no commit and writes
//! `.b42/test.json` (`{"verdict":"satisfied","tests":["path::name", ...]}`) and its handoff; the
//! lane accepts it only when every named test exists in the clone ([`check_satisfied`]).
//!
//! `green` is not in design §2's list: ASSUMPTION, it is where the pull request is open and CI is
//! green, before it is queued.
//!
//! `queued` (B3): the queue's own update of the branch with the default branch is this lane's
//! Rebase (owner's decision, 24 Dec: a mechanical merge needs no agent; G2's Rebase step is for
//! documents).
//! When the queue fails the entry (a conflict, or CI red after that merge) the Resolve step runs
//! once with the queue's text, and the pull request is queued again; the queue's checks are the
//! second look at the result. A second failure, or a failed Resolve, is an Inbox exception with
//! `retry` and `drop`. A merged entry makes the story `shipped`, with `shipped_at`, `merge_sha`
//! and `pr_number` for the scheduler's `built` check.
//!
//! Questions (SYS-141, SYS-142): the `QUESTION:` items of an accepted Test, Build or Resolve
//! handoff become Inbox items. While one is not settled, Test, Build, Resolve and queueing wait
//! ([`question::gate`]); CI waits and queue polls go on. Later runs get the answers in their pack.

use crate::names;
use crate::ports::{DesignHost, FeatureInbox, UndoHost, holds_retry_note, read_answer, sent_back};
use crate::shape::{DROP, Outcome, RETRY};
use crate::state::State;
use crate::store as feature_store;
use anyhow::{Context, Result};
use b42_auto::classify::Thing;
use b42_auto::undo::{self, Containers, MergedPull, Revert, Reverter, Work as UndoWork, carry};
use b42_bug::ci_outage;
use b42_bug::handoff::{self, Work};
use b42_bug::playbook;
use b42_bug::policy::is_marker;
use b42_bug::policy::{self, FixVerdict, Policy};
use b42_bug::ports::{
    CiStatus, CodeHost, CommitInfo, FailReason, FailedTest, Queue, QueueState, RepoRef, Report,
    Step, StepRequest, StepRunner, StepStatus, TestCase,
};
use b42_bug::prompts::tail;
use b42_bug::question;
use b42_bug::stubs;
use b42_bug::testid;
use globset::{Glob, GlobSet, GlobSetBuilder};
use sqlx::PgPool;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub const TEST: &str = include_str!("../../../playbooks/test.md");
pub const BUILD: &str = include_str!("../../../playbooks/build.md");
pub const RESOLVE: &str = include_str!("../../../playbooks/resolve.md");

/// The story states of this lane (see the module doc).
pub mod state {
    pub const WAITING: &str = "waiting";
    pub const READY: &str = "ready";
    pub const TESTING: &str = "testing";
    pub const BUILDING: &str = "building";
    /// ASSUMPTION: pull request open and CI green, waiting to be queued.
    pub const GREEN: &str = "green";
    pub const QUEUED: &str = "queued";
    pub const SHIPPED: &str = "shipped";
    /// ASSUMPTION (owner's decision, 24 Dec; no ID yet): terminal. The Test step found the
    /// story's behaviour already on the default branch, covered by existing tests; no branch,
    /// no pull request.
    pub const SATISFIED: &str = "satisfied";
    pub const EXCEPTION: &str = "exception";
    pub const DROPPED: &str = "dropped";
}

const MAX_LOG_LINES: usize = 200;

/// The branch of story `id` of feature issue `n` (SYS-36).
pub fn branch(n: i32, id: &str) -> String {
    format!("story/{n}/{id}")
}

/// Where a story's step writes its handoff (SYS-32). ASSUMPTION: the owner named the feature's
/// folder, `docs/features/<n>/handoffs/`; the file name `<story>-test.md` / `<story>-build.md`
/// keeps two stories of one feature apart in that folder.
pub fn handoff_path(n: i32, id: &str, step: Step) -> String {
    format!(
        "{}/{id}-{}.md",
        handoff::dir(Work::Feature, n),
        step.as_str()
    )
}

/// One row of `stories`, with what the lane keeps between ticks.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct StoryRow {
    pub feature_id: i64,
    pub story_id: String,
    /// Its number in the plan (ADR-0020); the loader sets it, else the position.
    pub n: i32,
    pub title: String,
    pub after: Vec<String>,
    pub paths: Vec<String>,
    pub spec: String,
    /// The existing tests the story plan says this story changes (`stories.toml`).
    pub changes_tests: Vec<String>,
    pub state: String,
    pub branch: Option<String>,
    pub pr_number: Option<i32>,
    pub red_sha: Option<String>,
    pub green_sha: Option<String>,
    pub red_ci_url: Option<String>,
    pub green_ci_url: Option<String>,
    pub inbox_item_id: Option<i64>,
    pub retries: i32,
    pub input: Option<String>,
    pub resume_state: Option<String>,
    pub test_files: Vec<String>,
    pub test_ids: Vec<String>,
    pub failing_tests: Vec<String>,
    pub detail: String,
    pub queue_entry_id: Option<i64>,
    pub resolves: i32,
    pub merge_sha: Option<String>,
}

const SELECT: &str = "select feature_id, story_id, coalesce(n, position + 1) as n, title, after, paths, spec, state, branch, \
    pr_number, red_sha, green_sha, red_ci_url, green_ci_url, inbox_item_id, retries, input, \
    resume_state, test_files, test_ids, failing_tests, detail, queue_entry_id, resolves, merge_sha, \
    changes_tests from stories";

pub async fn get(pool: &PgPool, feature_id: i64, story_id: &str) -> Result<Option<StoryRow>> {
    Ok(
        sqlx::query_as::<_, StoryRow>(&format!("{SELECT} where feature_id = $1 and story_id = $2"))
            .bind(feature_id)
            .bind(story_id)
            .fetch_optional(pool)
            .await?,
    )
}

/// The stories of a feature in plan order.
pub async fn list(pool: &PgPool, feature_id: i64) -> Result<Vec<StoryRow>> {
    Ok(
        sqlx::query_as::<_, StoryRow>(&format!("{SELECT} where feature_id = $1 order by position"))
            .bind(feature_id)
            .fetch_all(pool)
            .await?,
    )
}

async fn save<'e>(db: impl sqlx::PgExecutor<'e>, s: &StoryRow) -> Result<()> {
    sqlx::query(
        "update stories set state=$3, branch=$4, pr_number=$5, red_sha=$6, green_sha=$7, \
         red_ci_url=$8, green_ci_url=$9, inbox_item_id=$10, retries=$11, input=$12, \
         resume_state=$13, test_files=$14, test_ids=$15, failing_tests=$16, detail=$17, \
         queue_entry_id=$18, resolves=$19, merge_sha=$20, \
         shipped_at = case when $3 in ('shipped', 'satisfied') then coalesce(shipped_at, now()) else shipped_at end \
         where feature_id=$1 and story_id=$2",
    )
    .bind(s.feature_id)
    .bind(&s.story_id)
    .bind(&s.state)
    .bind(&s.branch)
    .bind(s.pr_number)
    .bind(&s.red_sha)
    .bind(&s.green_sha)
    .bind(&s.red_ci_url)
    .bind(&s.green_ci_url)
    .bind(s.inbox_item_id)
    .bind(s.retries)
    .bind(&s.input)
    .bind(&s.resume_state)
    .bind(&s.test_files)
    .bind(&s.test_ids)
    .bind(&s.failing_tests)
    .bind(&s.detail)
    .bind(s.queue_entry_id)
    .bind(s.resolves)
    .bind(&s.merge_sha)
    .execute(db)
    .await
    .context("cannot save story")?;
    Ok(())
}

/// SYS-9 on the handoff: keep the newest handoff of the story's branch for the board.
async fn set_handoff<'e>(
    db: impl sqlx::PgExecutor<'e>,
    s: &StoryRow,
    step: Step,
    text: &str,
) -> Result<()> {
    sqlx::query(
        "update stories set handoff = $3, handoff_step = $4 where feature_id = $1 and story_id = $2",
    )
    .bind(s.feature_id)
    .bind(&s.story_id)
    .bind(text)
    .bind(step.as_str())
    .execute(db)
    .await
    .context("cannot save the handoff")?;
    Ok(())
}

/// The story as the work that asks questions.
fn work(s: &StoryRow) -> question::Work {
    question::Work::Story {
        feature: s.feature_id,
        story: s.story_id.clone(),
    }
}

fn globset(patterns: &[String]) -> Result<GlobSet, String> {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        b.add(Glob::new(p).map_err(|e| format!("story path {p:?} is not a glob: {e}"))?);
    }
    b.build().map_err(|e| e.to_string())
}

/// SYS-39: every file the commits touch lies inside the story's `paths` and on no `never:`
/// path. `Err` is the reason fed back as new input. The handoff is not in `commits` (strip it
/// first).
pub fn check_story_paths(
    policy: &Policy,
    paths: &[String],
    commits: &[CommitInfo],
) -> Result<(), String> {
    let set = globset(paths)?;
    let mut files: Vec<&str> = commits
        .iter()
        .flat_map(|c| c.files.iter().map(String::as_str))
        .collect();
    files.sort_unstable();
    files.dedup();
    let never: Vec<&str> = files
        .iter()
        .copied()
        .filter(|f| policy.is_never_path(f))
        .collect();
    let outside: Vec<&str> = files
        .iter()
        .copied()
        .filter(|f| !set.is_match(f) && !never.contains(f))
        .collect();
    let mut reasons = Vec::new();
    if !never.is_empty() {
        reasons.push(format!(
            "The commit touches paths that are never to change: {}.",
            never.join(", ")
        ));
    }
    if !outside.is_empty() {
        reasons.push(format!(
            "The commit touches files outside the story's paths ({}): {}.",
            paths.join(", "),
            outside.join(", ")
        ));
    }
    if reasons.is_empty() {
        Ok(())
    } else {
        Err(reasons.join(" "))
    }
}

/// The bug lane's messages say "reproduce"; for a story it is the Test step.
fn as_test_step(m: String) -> String {
    m.replace("reproduce", "Test")
}

/// Where a Test run that finds the story already satisfied writes its verdict, relative to the
/// work directory (ASSUMPTION: the owner named a "small machine-readable verdict", not a path;
/// it mirrors Check's `.b42/check.json`).
pub const TEST_VERDICT_PATH: &str = ".b42/test.json";

#[derive(serde::Deserialize)]
struct TestVerdict {
    verdict: String,
    #[serde(default)]
    tests: Vec<String>,
}

/// The module of the name `id` of a test: `tests/test_x.py::Class::test_y[p]` has the file
/// `tests/test_x.py` and the name `test_y`.
fn split_test_id(id: &str) -> (&str, &str) {
    let (file, rest) = id.split_once("::").unwrap_or((id, ""));
    let name = rest.rsplit("::").next().unwrap_or("");
    (file.trim(), name.split('[').next().unwrap_or("").trim())
}

/// The file and function name of a test id, when both are there and the file stays inside the
/// repository.
pub(crate) fn named_test(id: &str) -> Option<(&str, &str)> {
    let (file, name) = split_test_id(id);
    let p = std::path::Path::new(file);
    let safe = !file.is_empty()
        && !p.is_absolute()
        && !p
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir));
    (safe && !name.is_empty()).then_some((file, name))
}

/// The files of the story's named tests.
fn named_files(changes_tests: &[String]) -> Vec<String> {
    let mut files: Vec<String> = changes_tests
        .iter()
        .filter_map(|id| named_test(id))
        .map(|(f, _)| f.to_owned())
        .collect();
    files.sort();
    files.dedup();
    files
}

/// What the Test commit must satisfy beyond the red proof (owner's decision, 25 Dec; no ID),
/// as far as its files show it. `on_main` holds the files of `removed` that are on the default
/// branch (see `CommitInfo::removed`).
///
/// In a test file that is on the default branch and holds no named test the commit may only add
/// lines (owner's decision, 25 Dec).
///
/// ASSUMPTION: the check is per file, not per function; a weakened unnamed test in a named test's
/// file that still passes is not seen, nor is one that only added lines weaken. ASSUMPTION: a
/// "test file" is told by its path ([`testid::may_hold_tests`]), so a `conftest.py` or a fixture
/// module is not held to this.
fn check_removed_lines(
    changes_tests: &[String],
    removed: &[&str],
    on_main: &HashSet<String>,
) -> Result<(), String> {
    let named_in = named_files(changes_tests);
    let unnamed: Vec<&str> = removed
        .iter()
        .copied()
        .filter(|f| !named_in.iter().any(|n| n == f))
        .filter(|f| on_main.contains(*f) && testid::may_hold_tests(f))
        .collect();
    if unnamed.is_empty() {
        return Ok(());
    }
    Err(format!(
        "The Test commit removes or changes lines in existing test files that hold no test \
         the story plan names: {}. In such a file only add lines; leave every line that is \
         there as it is.",
        unnamed.join(", ")
    ))
}

/// The story's named tests as `<path>::<name>`.
fn named_ids(changes_tests: &[String]) -> Vec<String> {
    changes_tests
        .iter()
        .filter_map(|id| named_test(id))
        .map(|(f, n)| format!("{f}::{n}"))
        .collect()
}

/// The red proof of the Test commit (SYS-35) over its report `head` and the report `base` of
/// the commit it is on: every new test and every named one fails, and no other. Returns the
/// ids that had to fail and the failing ids.
fn check_test_red(
    changes_tests: &[String],
    failed: &[FailedTest],
    head: &[TestCase],
    base: &[TestCase],
) -> Result<(Vec<String>, Vec<String>), String> {
    let named = named_ids(changes_tests);
    let mut ids = testid::added(head, base);
    ids.extend(named.iter().cloned());
    let mut seen = HashSet::new();
    ids.retain(|i| seen.insert(i.clone()));
    if ids.is_empty() {
        return Err(
            "The Test commit adds no test (its CI report has no test that the report of the \
             base commit lacks)."
                .into(),
        );
    }
    let failing = policy::check_red_ci(failed, &named, base)?;
    let gone: Vec<&str> = named
        .iter()
        .filter(|id| {
            !head
                .iter()
                .any(|c| testid::names(id, &c.classname, &c.name))
        })
        .map(String::as_str)
        .collect();
    if !gone.is_empty() {
        return Err(format!(
            "The Test commit deletes or renames tests the story plan names: {}. Change what they \
             assert, keep their file and name.",
            gone.join(", ")
        ));
    }
    // Every new and every named test must fail (owner's decision, 25 Dec).
    let passing = still_passing(&ids, &failing);
    if !passing.is_empty() {
        return Err(format!(
            "These tests must fail on the Test commit and do not: {}.",
            passing.join(", ")
        ));
    }
    Ok((ids, failing))
}

/// The ids of `expected` that none of the failing ids `failed` (with or without a
/// parametrization suffix) stands for.
fn still_passing<'a>(expected: &'a [String], failed: &[String]) -> Vec<&'a str> {
    expected
        .iter()
        .filter(|e| !failed.iter().any(|f| f.split('[').next() == Some(e)))
        .map(String::as_str)
        .collect()
}

pub(crate) fn has_word(text: &str, word: &str) -> bool {
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(word).any(|(i, _)| {
        !text[..i].chars().next_back().is_some_and(ident)
            && !text[i + word.len()..].chars().next().is_some_and(ident)
    })
}

/// Check the verdict a Test run left in `dir`: valid JSON with `"verdict": "satisfied"` and at
/// least one test, and every test exists in the clone (the file is there and the function name
/// is found in it). `Err` is the reason, fed back as new input. `Ok` has the test ids.
pub fn check_satisfied(dir: &std::path::Path, text: &str) -> Result<Vec<String>, String> {
    let t = text.trim();
    let t = t
        .strip_prefix("```json")
        .or_else(|| t.strip_prefix("```"))
        .and_then(|r| r.trim().strip_suffix("```"))
        .unwrap_or(t);
    let v: TestVerdict = serde_json::from_str(t.trim()).map_err(|e| {
        format!(
            "{TEST_VERDICT_PATH} is not a valid verdict ({e}). It needs \
             {{\"verdict\": \"satisfied\", \"tests\": [\"path/to/test_file.py::test_name\", ...]}}"
        )
    })?;
    if v.verdict != "satisfied" {
        return Err(format!(
            "{TEST_VERDICT_PATH} has the verdict {:?}; the only verdict is \"satisfied\". If the \
             behaviour is not on the default branch, write the failing tests and commit them.",
            v.verdict
        ));
    }
    if v.tests.is_empty() {
        return Err(format!(
            "{TEST_VERDICT_PATH} names no test. Name the existing tests that cover each \
             acceptance point."
        ));
    }
    let mut missing = vec![];
    for id in &v.tests {
        let found = named_test(id).is_some_and(|(file, name)| {
            b42_confined::read_to_string(dir, file).is_ok_and(|c| has_word(&c, name))
        });
        if !found {
            missing.push(id.as_str());
        }
    }
    if missing.is_empty() {
        Ok(v.tests)
    } else {
        Err(format!(
            "These tests named in {TEST_VERDICT_PATH} do not exist in the clone (the file is \
             missing or the function name is not in it): {}. Name only tests that exist on the \
             default branch, as `path/to/test_file.py::test_name`.",
            missing.join(", ")
        ))
    }
}

fn story_block(n: i32, s: &StoryRow) -> String {
    let after = if s.after.is_empty() {
        "none".to_owned()
    } else {
        s.after.join(", ")
    };
    let changes = if s.changes_tests.is_empty() {
        String::new()
    } else {
        format!(
            "\nExisting tests this story changes: {}",
            s.changes_tests.join(", ")
        )
    };
    format!(
        "Story {} of feature #{n}: {}\n\nAfter: {after}\nPaths: {}{changes}\n\nSpec:\n{}",
        s.story_id,
        s.title,
        s.paths.join(", "),
        s.spec.trim()
    )
}

/// The text a failed CI run feeds back: the log tail, else the test messages.
pub(crate) fn failure_text(failed: &[FailedTest], log: &str) -> String {
    if !log.trim().is_empty() {
        return tail(log);
    }
    failed
        .iter()
        .map(|f| format!("{}::{}: {}\n{}", f.classname, f.name, f.message, f.details))
        .collect::<Vec<_>>()
        .join("\n")
}

/// First words of the note on red tests that this story neither wrote nor may fix (SYS-35).
const OUTSIDE_NOTE: &str = "These tests were not written by this story and lie outside its paths;";

/// The test files that are the story's own: its Test commit's and those of its named tests.
fn own_test_files(s: &StoryRow) -> Vec<String> {
    let mut files = s.test_files.clone();
    files.extend(named_files(&s.changes_tests));
    files
}

/// SYS-35: failing tests in files that are neither this story's own Test commit (`test_files`)
/// nor inside its `paths`. Build may not change test files, so it cannot fix these: they most
/// likely pin behaviour the story is meant to change. `None` when there are none.
fn outside_tests_note(
    failed: &[FailedTest],
    test_files: &[String],
    paths: &[String],
) -> Option<String> {
    let set = globset(paths).ok()?;
    let lines: Vec<String> = failed
        .iter()
        .filter_map(|f| {
            // A nextest report names no file, so nothing can be said about its place.
            let file = testid::file_of(&f.classname, &f.name)?;
            let own =
                test_files.iter().any(|t| testid::holds(t, &f.classname)) || set.is_match(&file);
            (!own).then(|| format!("- {file}: {}", f.name))
        })
        .collect();
    if lines.is_empty() {
        return None;
    }
    Some(format!(
        "{OUTSIDE_NOTE} Build may not change tests (SYS-35). \
         They likely pin behaviour this story is meant to change. \
         Options: drop, or have the owner fix that test on the default branch / widen the plan.\n\
         Failing tests outside the story:\n{}",
        lines.join("\n")
    ))
}

/// The outside-tests note that `check_green` put at the head of the input, if any.
fn outside_note_in(input: Option<&str>) -> Option<&str> {
    let t = input?;
    t.starts_with(OUTSIDE_NOTE)
        .then(|| t.split("\n\n").next().unwrap_or(t))
}

/// The files of the Test commit that hold stubs: `test_files` keeps the whole commit.
fn stub_files(policy: &Policy, s: &StoryRow) -> Vec<String> {
    let mut files = s.test_files.clone();
    files.retain(|f| policy.stubs && !policy.is_test_path(f));
    files
}

/// The files of the Test commit that hold its tests.
fn proof_files(policy: &Policy, s: &StoryRow) -> Vec<String> {
    let mut files = s.test_files.clone();
    files.retain(|f| !policy.stubs || policy.is_test_path(f));
    files
}

/// Said when CI fails and no test did (SYS-68).
const NO_REPORT_HINT: &str = "A test that does not compile leaves no report. If a test needs \
    something that does not exist yet, add an empty stub for it (`todo!()`), so that the test \
    compiles and fails by name.";

/// Prompt and pack of the Test step (`playbooks/test.md`). `feature_md` is the feature's design
/// document (its acceptance demo), when the default branch has it.
pub fn test_prompt(
    n: i32,
    s: &StoryRow,
    policy: &Policy,
    feature_md: Option<&str>,
    input: Option<&str>,
    handoff: &str,
) -> (String, Vec<(String, String)>) {
    let block = story_block(n, s);
    let test_paths = policy.test_paths.join(", ");
    let story_paths = s.paths.join(", ");
    let n = n.to_string();
    let prev = input.map(tail);
    let mut vars = vec![
        ("story", block.as_str()),
        ("test", policy.test_command.as_str()),
        ("test_paths", test_paths.as_str()),
        ("story_paths", story_paths.as_str()),
        ("test_form", policy.test_id_form()),
        ("id", s.story_id.as_str()),
        ("n", n.as_str()),
        ("title", s.title.as_str()),
        ("handoff", handoff),
    ];
    let mut pack = vec![("00-story.md".to_string(), block.clone())];
    if let Some(t) = feature_md {
        pack.push(("10-feature.md".into(), t.to_owned()));
    }
    if let Some(t) = &prev {
        vars.push(("previous_attempt", t.as_str()));
        pack.push(("20-previous-attempt.txt".into(), t.clone()));
    }
    let mut p = playbook::render(
        playbook::section(TEST, "prompt").expect("test playbook"),
        &vars,
    )
    .expect("test playbook renders");
    if policy.stubs {
        p.push_str(
            &playbook::render(
                playbook::section(TEST, "stubs").expect("test playbook"),
                &vars,
            )
            .expect("test playbook renders"),
        );
    }
    if prev.is_some() {
        p.push_str(
            &playbook::render(
                playbook::section(TEST, "retry").expect("test playbook"),
                &vars,
            )
            .expect("test playbook renders"),
        );
    }
    (p, pack)
}

/// Prompt and pack of the Test run that makes approved test changes (bug #366).
fn test_change_prompt(
    n: i32,
    s: &StoryRow,
    policy: &Policy,
    change: &question::TestChange,
    handoff: &str,
) -> (String, Vec<(String, String)>) {
    let block = story_block(n, s);
    let out = tail(s.input.as_deref().unwrap_or(""));
    let n = n.to_string();
    let p = playbook::render(
        playbook::section(TEST, "test_change").expect("test playbook"),
        &[
            ("story", &block),
            ("test", &policy.test_command),
            ("changes", &change.questions.join("\n")),
            ("files", &change.files.join(", ")),
            ("output", &out),
            ("id", &s.story_id),
            ("n", &n),
            ("title", &s.title),
            ("handoff", handoff),
        ],
    )
    .expect("test playbook renders");
    let pack = vec![
        ("00-story.md".to_string(), block),
        ("20-previous-output.txt".to_string(), out),
    ];
    (p, pack)
}

/// Prompt and pack of the Build step (`playbooks/build.md`). `output` is the latest CI failure
/// or the reason the last attempt was rejected.
pub fn build_prompt(
    n: i32,
    s: &StoryRow,
    policy: &Policy,
    output: &str,
    handoff: &str,
) -> (String, Vec<(String, String)>) {
    let block = story_block(n, s);
    let ids = s.failing_tests.join("\n");
    let out = tail(output);
    let story_paths = s.paths.join(", ");
    let max = MAX_LOG_LINES.to_string();
    let n = n.to_string();
    let mut p = playbook::render(
        playbook::section(BUILD, "prompt").expect("build playbook"),
        &[
            ("story", &block),
            ("test", &policy.test_command),
            ("story_paths", &story_paths),
            ("failing_tests", &ids),
            ("max_lines", &max),
            ("ci_output", &out),
            ("id", &s.story_id),
            ("n", &n),
            ("title", &s.title),
            ("handoff", handoff),
        ],
    )
    .expect("build playbook renders");
    let stubbed = stub_files(policy, s);
    if !stubbed.is_empty() {
        p.push_str(
            &playbook::render(
                playbook::section(BUILD, "stubs").expect("build playbook"),
                &[("stubs", &stubbed.join(", "))],
            )
            .expect("build playbook renders"),
        );
    }
    let pack = vec![
        ("00-story.md".to_string(), block),
        ("failing-tests.txt".to_string(), ids),
        ("ci-output.txt".to_string(), out),
    ];
    (p, pack)
}

/// Prompt and pack of the Resolve step (`playbooks/resolve.md`, ADR-0014): this story's spec, the
/// specs of the stories already on the default branch, the queue's failure text and the files the
/// pull request changes. The two diffs the agent reads itself, in its clone. `failure` is the
/// queue's text, the reason the last result was rejected or the owner's note.
#[allow(clippy::too_many_arguments)]
pub fn resolve_prompt(
    n: i32,
    s: &StoryRow,
    shipped: &[StoryRow],
    pr_files: &[String],
    policy: &Policy,
    repo: &RepoRef,
    failure: &str,
    handoff: &str,
) -> (String, Vec<(String, String)>) {
    let block = story_block(n, s);
    let others = if shipped.is_empty() {
        "(none)".to_owned()
    } else {
        shipped
            .iter()
            .map(|o| story_block(n, o))
            .collect::<Vec<_>>()
            .join("\n\n---\n\n")
    };
    let listing = format!(
        "The pull request changes these files (against {}):\n\n{}\n",
        repo.default_branch,
        pr_files
            .iter()
            .map(|p| format!("- {p}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let out = tail(failure);
    let story_paths = s.paths.join(", ");
    let max = MAX_LOG_LINES.to_string();
    let n = n.to_string();
    let vars = [
        ("story", block.as_str()),
        ("other_stories", others.as_str()),
        ("test", policy.test_command.as_str()),
        ("story_paths", story_paths.as_str()),
        ("max_lines", max.as_str()),
        ("failure", out.as_str()),
        ("id", s.story_id.as_str()),
        ("n", n.as_str()),
        ("default_branch", repo.default_branch.as_str()),
        ("handoff", handoff),
    ];
    let mut p = playbook::render(
        playbook::section(RESOLVE, "prompt").expect("resolve playbook"),
        &vars,
    )
    .expect("resolve playbook renders");
    // Only a rerun (a rejected result or an owner's note) has the second section.
    if s.retries > 0 || holds_retry_note(failure) {
        p.push_str(
            &playbook::render(
                playbook::section(RESOLVE, "retry").expect("resolve playbook"),
                &vars,
            )
            .expect("resolve playbook renders"),
        );
    }
    let pack = vec![
        ("00-story.md".to_string(), block),
        ("10-shipped-stories.md".to_string(), others),
        ("20-failure.txt".to_string(), out),
        ("30-pr-files.md".to_string(), listing),
    ];
    (p, pack)
}

/// Check what Resolve committed (SYS-40): exactly one commit, a merge commit on top of `base_sha`
/// whose second parent is `merge_head` (the default branch's head the runner fetched); no
/// conflict marker; and, as `files` of a merge commit are against its second parent, every file
/// the pull request now changes lies inside the story's `paths` and on no `never:` path (SYS-39).
/// `Err` is the reason fed back as new input. The handoff is not in `commits` (strip it first).
pub fn check_resolve(
    policy: &Policy,
    paths: &[String],
    base_sha: &str,
    merge_head: Option<&str>,
    commits: &[CommitInfo],
) -> Result<(), String> {
    let Some(merge_head) = merge_head else {
        return Err("The runner did not make the default branch available.".into());
    };
    let [c] = commits else {
        return Err(match commits.len() {
            0 => "Resolve left no commit. Merge `origin/<default branch>` and commit the merge."
                .to_owned(),
            n => format!(
                "Resolve left {n} commits. Leave exactly one: the merge commit, with \
                 origin/<default branch> as its second parent, holding any fix."
            ),
        });
    };
    if c.parents.len() != 2 {
        return Err(format!(
            "The commit is not a merge commit (it has {} parent(s)). Use `git merge`, not a \
             rebase or a cherry-pick.",
            c.parents.len()
        ));
    }
    if c.parents[1] != merge_head {
        return Err(format!(
            "The second parent of the merge is {}, not the default branch's head {merge_head}. \
             Merge origin/<default branch> into the story branch, not the other way round.",
            c.parents[1]
        ));
    }
    if c.parents[0] != base_sha {
        return Err(format!(
            "The first parent of the merge is {}, not the story branch's head {base_sha}.",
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
            "Conflict markers (<<<<<<<, ======= or >>>>>>>) are left in: {}. Resolve them.",
            marked.join(", ")
        ));
    }
    check_story_paths(policy, paths, commits)
}

impl StoryLane {
    /// The lane with what it needs to carry out an undo (ADR-0034).
    pub fn with_undo(self, undo: Arc<dyn UndoHost>) -> StoryLane {
        StoryLane {
            undo: Some(undo),
            ..self
        }
    }
}

// An open undo of a story (ADR-0034).

/// `UndoHost` as the ports of `b42_auto::undo::carry`.
pub(crate) struct Carrier<'a> {
    pub(crate) host: &'a dyn UndoHost,
    pub(crate) repo: &'a RepoRef,
}

impl Reverter for Carrier<'_> {
    async fn revert(&self, decision: i64, merged: &[MergedPull]) -> Result<Revert> {
        self.host.revert(self.repo, decision, merged).await
    }
}

impl Containers for Carrier<'_> {
    async fn remove(&self, container: &str) -> Result<()> {
        self.host.remove_container(container).await
    }
}

/// The files of a re-apply that failed on a conflict, as the port words it; `None` for any
/// other failure.
fn conflicting_files(e: &anyhow::Error) -> Option<String> {
    e.chain().find_map(|c| {
        c.to_string()
            .strip_prefix("Conflict in: ")
            .map(str::to_owned)
    })
}

/// The record of an undone decision.
#[derive(sqlx::FromRow)]
pub(crate) struct Undone {
    pub(crate) number: i64,
    pub(crate) item_case: String,
    pub(crate) answer: String,
    /// The title and the body of the judged item.
    pub(crate) asked: String,
    /// The judged head. For a `retry` it is the head before the rerun, and null when none was
    /// recorded.
    pub(crate) head: Option<String>,
    /// The revert is published: something was merged.
    pub(crate) reverting: bool,
}

pub(crate) async fn undone(pool: &PgPool, decision: i64) -> Result<Undone> {
    Ok(sqlx::query_as(
        "select d.number, d.item_case, d.answer, d.asked, d.head, \
         u.revert_pr is not null as reverting \
         from auto_decisions d join auto_undos u on u.decision = d.number where d.number = $1",
    )
    .bind(decision)
    .fetch_one(pool)
    .await?)
}

/// Whether the queue has merged the revert of `decision`.
pub(crate) async fn revert_merged(pool: &PgPool, repo: i64, decision: i64) -> Result<bool> {
    let state: Option<String> = sqlx::query_scalar(
        "select state from queue_entries where repo_id = $1 and branch = $2 \
         order by id desc limit 1",
    )
    .bind(repo)
    .bind(format!("undo/{decision}"))
    .fetch_optional(pool)
    .await?;
    Ok(state.as_deref() == Some("merged"))
}

pub(crate) async fn entry_merged(pool: &PgPool, entry: Option<i64>) -> Result<bool> {
    Ok(sqlx::query_scalar(
        "select exists (select 1 from queue_entries where id = $1 and state = 'merged')",
    )
    .bind(entry)
    .fetch_one(pool)
    .await?)
}

/// The recorded item of a `retry`, taken apart to be asked again.
pub(crate) struct AskedRetry<'a> {
    pub(crate) title: &'a str,
    pub(crate) body: &'a str,
    /// The state whose work had stopped.
    pub(crate) resume: &'a str,
    /// From the error text to the options.
    pub(crate) text: &'a str,
}

pub(crate) fn asked_retry(asked: &str) -> Result<AskedRetry<'_>> {
    let (title, body) = asked
        .split_once("\n\n")
        .context("the record of the retry has no body")?;
    let resume = body
        .split_once("What was tried: the work of the `")
        .and_then(|(_, rest)| rest.split_once('`'))
        .context("the record of the retry names no state")?
        .0;
    let text = body
        .split_once("The error text:\n\n")
        .and_then(|(_, rest)| rest.split_once("\n\nWhat each option does:"))
        .map_or("", |(text, _)| text);
    Ok(AskedRetry {
        title,
        body,
        resume,
        text,
    })
}

/// The stories of the feature that have an open undo.
pub(crate) async fn undone_stories(pool: &PgPool, feature_id: i64) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "select s.story_id from stories s where s.feature_id = $1 and exists \
         (select 1 from auto_undos u join auto_decisions d on d.number = u.decision \
          where u.state in ('requested', 'reverting') \
          and d.thing = 'story ' || s.feature_id || '/' || s.story_id) \
         order by s.position",
    )
    .bind(feature_id)
    .fetch_all(pool)
    .await?)
}

/// The stories that come after one of `roots`, directly or through others.
pub(crate) async fn stories_after(
    pool: &PgPool,
    feature_id: i64,
    roots: &[String],
) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "with recursive d(story_id) as ( \
           select story_id from stories where feature_id = $1 and after && $2 \
           union \
           select s.story_id from stories s join d on d.story_id = any(s.after) \
           where s.feature_id = $1) \
         select story_id from d",
    )
    .bind(feature_id)
    .bind(roots)
    .fetch_all(pool)
    .await?)
}

/// Cancel the queue entries in flight of the named stories, and with `accept` that of the
/// feature's Accept step. Their rows forget the entry, so that none of them is taken for a
/// failed one. Returns the items the queue asked about them.
async fn cancel_entries(
    pool: &PgPool,
    feature_id: i64,
    stories: &[String],
    accept: bool,
    reason: &str,
) -> Result<Vec<i64>> {
    let cancelled: Vec<(i64, Option<i64>)> = sqlx::query_as(
        "update queue_entries set state = 'cancelled', detail = $4, updated_at = now() \
         where state in ('queued', 'updating', 'checking') and id in ( \
           select queue_entry_id from stories where feature_id = $1 and story_id = any($2) \
           union all select queue_entry_id from accepts where feature_id = $1 and $3) \
         returning id, ask_item_id",
    )
    .bind(feature_id)
    .bind(stories)
    .bind(accept)
    .bind(reason)
    .fetch_all(pool)
    .await?;
    let ids: Vec<i64> = cancelled.iter().map(|c| c.0).collect();
    for table in ["stories", "accepts"] {
        sqlx::query(&format!(
            "update {table} set queue_entry_id = null \
             where feature_id = $1 and queue_entry_id = any($2)"
        ))
        .bind(feature_id)
        .bind(&ids)
        .execute(pool)
        .await?;
    }
    Ok(cancelled.into_iter().filter_map(|c| c.1).collect())
}

/// The first letter in upper case.
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| {
        c.to_uppercase().chain(chars).collect::<String>()
    })
}

impl Undone {
    /// A `retry` or a `send back` takes back only what its rerun did; the approval of a
    /// protected path also takes back the shipped stories after it.
    fn own_only(&self) -> bool {
        self.item_case == RETRY || self.answer == "send back"
    }
}

impl StoryLane {
    /// A story after one with an open undo neither runs a step nor merges.
    async fn hold(&self, feature_id: i64, story_id: &str) -> Result<bool> {
        let roots = undone_stories(&self.pool, feature_id).await?;
        if roots.is_empty() {
            return Ok(false);
        }
        let after = stories_after(&self.pool, feature_id, &roots).await?;
        if !after.iter().any(|a| a == story_id) {
            return Ok(false);
        }
        let own = [story_id.to_owned()];
        let reason = "stopped: it comes after a story with an open undo";
        let items = cancel_entries(&self.pool, feature_id, &own, false, reason).await?;
        sqlx::query(
            "update inbox_items set options = array_append(options, 'cancelled'), \
             answer = 'cancelled', answered_at = now(), answered_by = 'bureau42', note = $2 \
             where answer is null and id = any($1)",
        )
        .bind(&items)
        .bind(reason)
        .execute(&self.pool)
        .await?;
        Ok(true)
    }

    /// One tick of the undo of `decision`: stop, revert what was merged, then go back to the
    /// state that asks. The undo is marked done last, so a failed step is tried again.
    async fn carry_undo(
        &self,
        feature: &feature_store::Feature,
        story_id: &str,
        repo: &RepoRef,
        decision: i64,
    ) -> Result<Outcome> {
        let Some(host) = self.undo.as_deref() else {
            return Ok(Outcome::Waiting);
        };
        let d = undone(&self.pool, decision).await?;
        let carrier = Carrier { host, repo };
        let mut work = UndoWork::default();
        let rewind = if d.reverting {
            revert_merged(&self.pool, repo.id, decision).await?
        } else {
            work = self.stop_for_undo(feature.id, story_id, &d).await?;
            work.merged.is_empty()
        };
        if rewind {
            let mut s = get(&self.pool, feature.id, story_id)
                .await?
                .with_context(|| format!("no story {story_id} in feature {}", feature.id))?;
            if s.state != state::DROPPED && feature.state()? != State::Dropped {
                self.rewind(&mut s, feature, repo, host, &d).await?;
            }
        }
        carry(&self.pool, repo.id, decision, &work, &carrier, &carrier).await?;
        Ok(if rewind {
            Outcome::Advanced
        } else {
            Outcome::Waiting
        })
    }

    /// Cancel what is queued of the story, of those after it and of Accept. Returns the items
    /// `carry` is to close and what is to be reverted, oldest first.
    async fn stop_for_undo(&self, feature_id: i64, story_id: &str, d: &Undone) -> Result<UndoWork> {
        let own = vec![story_id.to_owned()];
        let after = stories_after(&self.pool, feature_id, &own).await?;
        let all = [own.clone(), after].concat();
        let reason = format!("stopped by undo of decision {}", d.number);
        let mut items = cancel_entries(&self.pool, feature_id, &all, true, &reason).await?;
        // Read after the stop: none of them can be merged any more.
        let scope = if d.own_only() { &own } else { &all };
        let merged: Vec<(i32, String)> = sqlx::query_as(
            "select s.pr_number, coalesce(s.merge_sha, e.merged_sha) from stories s \
             left join queue_entries e on e.id = s.queue_entry_id and e.state = 'merged' \
             where s.feature_id = $1 and s.story_id = any($2) and s.pr_number is not null \
             and coalesce(s.merge_sha, e.merged_sha) is not null \
             order by coalesce(e.updated_at, s.shipped_at), s.position",
        )
        .bind(feature_id)
        .bind(scope)
        .fetch_all(&self.pool)
        .await?;
        // A revert resets the stories after this one and the Accept step: close their items too.
        let closing = if merged.is_empty() { &own } else { &all };
        let asked: Vec<i64> = sqlx::query_scalar(
            "select inbox_item_id from stories where feature_id = $1 and story_id = any($2) \
             and inbox_item_id is not null \
             union all select inbox_item_id from accepts \
             where feature_id = $1 and $3 and inbox_item_id is not null",
        )
        .bind(feature_id)
        .bind(closing)
        .bind(!merged.is_empty())
        .fetch_all(&self.pool)
        .await?;
        items.extend(asked);
        Ok(UndoWork {
            items,
            merged: merged
                .into_iter()
                .map(|(number, sha)| MergedPull { number, sha })
                .collect(),
            ..UndoWork::default()
        })
    }

    /// Put the branch back and go back to the state that asks.
    async fn rewind(
        &self,
        s: &mut StoryRow,
        f: &feature_store::Feature,
        repo: &RepoRef,
        host: &dyn UndoHost,
        d: &Undone,
    ) -> Result<()> {
        let n = f.issue_number;
        // A story that is rewound already has no merge left, so a second try opens no third
        // pull request.
        let merged = d.reverting
            && (s.merge_sha.is_some() || entry_merged(&self.pool, s.queue_entry_id).await?);
        if d.reverting {
            self.reset_after(s, repo, d).await?;
        }
        if merged {
            s.pr_number = None;
            s.merge_sha = None;
            sqlx::query(
                "update stories set shipped_at = null where feature_id = $1 and story_id = $2",
            )
            .bind(s.feature_id)
            .bind(&s.story_id)
            .execute(&self.pool)
            .await?;
        }
        s.queue_entry_id = None;
        s.retries = 0;
        s.resolves = 0;
        s.input = None;
        s.detail.clear();
        s.inbox_item_id = None;
        s.resume_state = None;

        // #461: a change that conflicts with the default branch is asked about, not tried again.
        if merged
            && matches!(d.item_case.as_str(), "protected-path" | RETRY)
            && let (Some(head), Some(br)) = (&d.head, s.branch.clone())
            && let Err(e) = host.reapply_branch(repo, &br, head).await
        {
            let Some(files) = conflicting_files(&e) else {
                return Err(e);
            };
            s.green_sha = None;
            s.green_ci_url = None;
            let text = format!(
                "The undo of decision {} reverted the story's change. The change of commit \
                 {head} on branch `{br}` does not apply again.\n\nConflicting files:\n{files}\n\n\
                 `{RETRY}` starts the story over and replaces the branch; `{DROP}` deletes it.",
                d.number
            );
            let title = "the change does not apply again after the undo";
            self.raise(s, n, state::READY, title, text).await?;
            save(&self.pool, s).await?;
            return self.reopen_feature(f, repo).await;
        }

        match d.item_case.as_str() {
            // The queue asks about the protected paths of the new entry.
            "protected-path" => {
                s.green_sha = d.head.clone();
                s.state = state::GREEN.into();
                match (&d.head, s.branch.clone()) {
                    (Some(_), Some(_)) if merged => {
                        self.open_pr(s, repo, n, &f.title).await?;
                    }
                    (Some(head), Some(br)) if !d.reverting => {
                        host.restore_branch(repo, &br, head).await?;
                    }
                    // Nothing to apply again: the story starts over.
                    _ if merged => s.state = state::READY.into(),
                    _ => {}
                }
            }
            RETRY => {
                let asked = asked_retry(&d.asked)?;
                let mut resume = asked.resume.to_owned();
                let mut note = format!("bureau42's decision {} was undone.", d.number);
                match (&d.head, s.branch.clone()) {
                    (Some(head), Some(_)) if merged => {
                        if resume == state::QUEUED {
                            s.green_sha = Some(head.clone());
                            self.open_pr(s, repo, n, &f.title).await?;
                        }
                    }
                    (Some(head), Some(br)) if !d.reverting => {
                        host.restore_branch(repo, &br, head).await?;
                    }
                    (None, _) if merged => {
                        resume = state::READY.into();
                        note.push_str(
                            " No head was recorded, so the branch was not rebuilt: `retry` starts \
                             the story over.",
                        );
                    }
                    (None, _) => {
                        note.push_str(" No head was recorded, so the branch stays as it is.");
                    }
                    _ => {}
                }
                if resume != state::QUEUED {
                    s.green_sha = None;
                    s.green_ci_url = None;
                }
                // The last paragraph is the warning about `drop`.
                s.detail = asked
                    .text
                    .rsplit_once("\n\n")
                    .map_or(asked.text, |(text, _)| text)
                    .to_owned();
                let what = asked.title.split_once(": ").map_or(asked.title, |t| t.1);
                let id = self
                    .ports
                    .inbox
                    .raise(
                        "exception",
                        &Self::subject(n, s),
                        &format!(
                            "{}: {}",
                            names::story(n, s.n, &s.story_id),
                            capitalized(what)
                        ),
                        &format!("{note}\n\n{}", asked.body),
                        &[RETRY, DROP],
                    )
                    .await?;
                s.inbox_item_id = Some(id);
                s.resume_state = Some(resume);
                s.state = state::EXCEPTION.into();
            }
            other => anyhow::bail!("the story lane cannot undo a `{other}` decision"),
        }
        save(&self.pool, s).await?;
        self.reopen_feature(f, repo).await
    }

    /// The revert took the story's change off the default branch: what was started on top of it
    /// waits again. For a `retry` and a `send back` a shipped story stays shipped.
    async fn reset_after(&self, s: &StoryRow, repo: &RepoRef, d: &Undone) -> Result<()> {
        let after =
            stories_after(&self.pool, s.feature_id, std::slice::from_ref(&s.story_id)).await?;
        const RESET: &str = "s.feature_id = $1 and s.story_id = any($2) \
             and s.state not in ('waiting', 'dropped') and not ($3 and \
             (s.state in ('shipped', 'satisfied') or exists (select 1 from queue_entries e \
              where e.id = s.queue_entry_id and e.state = 'merged')))";
        let open: Vec<i32> = sqlx::query_scalar(&format!(
            "select s.pr_number from stories s where {RESET} \
             and s.pr_number is not null and s.merge_sha is null"
        ))
        .bind(s.feature_id)
        .bind(&after)
        .bind(d.own_only())
        .fetch_all(&self.pool)
        .await?;
        for pr in open {
            let comment = format!("stopped by undo of decision {}", d.number);
            self.ports.host.close_pr(repo, pr, &comment).await?;
        }
        sqlx::query(&format!(
            "update stories s set state = 'waiting', branch = null, pr_number = null, \
             red_sha = null, green_sha = null, red_ci_url = null, green_ci_url = null, \
             inbox_item_id = null, retries = 0, input = null, resume_state = null, \
             test_files = '{{}}', test_ids = '{{}}', failing_tests = '{{}}', detail = '', \
             queue_entry_id = null, resolves = 0, merge_sha = null, shipped_at = null \
             where {RESET}"
        ))
        .bind(s.feature_id)
        .bind(&after)
        .bind(d.own_only())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// A `built` or `accepted` feature with a rewound story is `building` again; its Accept
    /// step runs anew once it is `built`. This is no move of [`crate::state::allowed`].
    async fn reopen_feature(&self, f: &feature_store::Feature, repo: &RepoRef) -> Result<()> {
        if !matches!(f.state()?, State::Built | State::Accepted) {
            return Ok(());
        }
        let open: Option<i32> = sqlx::query_scalar(
            "select pr_number from accepts where feature_id = $1 and merge_sha is null \
             and pr_number is not null",
        )
        .bind(f.id)
        .fetch_optional(&self.pool)
        .await?;
        if let Some(pr) = open {
            let comment = "A story of the feature was undone.";
            self.ports.host.close_pr(repo, pr, comment).await?;
        }
        sqlx::query("delete from accepts where feature_id = $1")
            .bind(f.id)
            .execute(&self.pool)
            .await?;
        sqlx::query("update features set state = $2, built_at = null where id = $1")
            .bind(f.id)
            .bind(State::Building.as_str())
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

/// B1's scheduler drives the lane through this: a thin adapter over [`StoryLane::tick`].
#[async_trait::async_trait]
impl crate::sched::StoryStepper for StoryLane {
    async fn tick(&self, feature_id: i64, story_id: &str) -> Result<Outcome> {
        StoryLane::tick(self, feature_id, story_id).await
    }

    async fn gate(&self, feature_id: i64, story_id: &str) -> Result<bool> {
        StoryLane::gate(self, feature_id, story_id).await
    }
}

/// The ports of the story lane: the bug lane's code host, runner and merge queue, and the
/// feature lane's Inbox.
#[derive(Clone)]
pub struct Ports {
    pub code: Arc<dyn CodeHost>,
    pub runner: Arc<dyn StepRunner>,
    pub queue: Arc<dyn Queue>,
    pub inbox: Arc<dyn FeatureInbox>,
    /// Closes the pull request and deletes the branch of a dropped story.
    pub host: Arc<dyn DesignHost>,
}

pub struct StoryLane {
    pool: PgPool,
    ports: Ports,
    /// Time source; tests replace it to drive the CI timeout.
    now: Arc<dyn Fn() -> Instant + Send + Sync>,
    /// When each (feature, story, commit) was first seen waiting for CI. Lost on a restart,
    /// which only restarts the wait.
    ci_waits: Mutex<HashMap<(i64, String, String), Instant>>,
    /// Without it an open undo only holds the story.
    undo: Option<Arc<dyn UndoHost>>,
}

impl StoryLane {
    pub fn new(pool: PgPool, ports: Ports) -> StoryLane {
        StoryLane {
            pool,
            ports,
            undo: None,
            now: Arc::new(Instant::now),
            ci_waits: Mutex::new(HashMap::new()),
        }
    }

    /// Replace the time source (tests).
    pub fn with_clock(mut self, now: Arc<dyn Fn() -> Instant + Send + Sync>) -> StoryLane {
        self.now = now;
        self
    }

    /// Do the next unit of work for story `story_id` of feature `feature_id`: the one call B1's
    /// scheduler makes. `Advanced`: tick again. `Waiting`: CI or the owner's answer is not in
    /// yet. `Stopped`: nothing more happens in this lane (`shipped`, `satisfied`, `dropped`).
    pub async fn tick(&self, feature_id: i64, story_id: &str) -> Result<Outcome> {
        b42_store::unsaved::until_saved(self.tick_marked(feature_id, story_id)).await
    }

    /// Write the answered handoffs of the story, then say whether a question still holds it
    /// (SYS-142). The scheduler asks before it gives a run a slot, and for a `satisfied` story,
    /// which no tick settles.
    pub async fn gate(&self, feature_id: i64, story_id: &str) -> Result<bool> {
        let s = get(&self.pool, feature_id, story_id)
            .await?
            .with_context(|| format!("no story {story_id} in feature {feature_id}"))?;
        let f = feature_store::get(&self.pool, feature_id)
            .await?
            .with_context(|| format!("no feature {feature_id}"))?;
        let repo = self.repo(f.repo_id).await?;
        self.gate_row(&s, &repo, f.issue_number, &f.title).await
    }

    async fn gate_row(
        &self,
        s: &StoryRow,
        repo: &RepoRef,
        n: i32,
        feature_title: &str,
    ) -> Result<bool> {
        let gate = question::gate(&self.pool, self.ports.code.as_ref(), repo, &work(s)).await?;
        if gate.wrote && s.pr_number.is_some() {
            let step = if s.resolves > 0 {
                Step::Resolve
            } else {
                Step::Build
            };
            self.rebuild_brief(s, repo, n, feature_title, step, None)
                .await;
        }
        Ok(gate.held)
    }

    /// Save the story, its handoff and the handoff's questions in one transaction, then show a
    /// toast for each question (SYS-141, SYS-11). `branch` is `None` when the handoff was never
    /// committed.
    async fn accept(
        &self,
        s: &StoryRow,
        step: Step,
        branch: Option<&str>,
        path: &str,
        handoff: &str,
    ) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        save(&mut *tx, s).await?;
        set_handoff(&mut *tx, s, step, handoff).await?;
        let items = question::record(&mut tx, &work(s), step, branch, path, handoff).await?;
        tx.commit().await?;
        for item in items {
            if let Err(e) = self.ports.inbox.toast(item).await {
                eprintln!("b42: toast of inbox item {item}: {e:#}");
            }
        }
        Ok(())
    }

    /// Add the owner's answers, the story's and the feature's, to a run's pack (SYS-143).
    async fn add_answers(&self, s: &StoryRow, pack: &mut Vec<(String, String)>) -> Result<()> {
        if let Some(a) = question::answers(&self.pool, &work(s)).await? {
            pack.push((
                "15-owner-answers.md".into(),
                format!("# Owner answers\n\n{a}\n"),
            ));
        }
        Ok(())
    }

    async fn tick_marked(&self, feature_id: i64, story_id: &str) -> Result<Outcome> {
        let mut s = get(&self.pool, feature_id, story_id)
            .await?
            .with_context(|| format!("no story {story_id} in feature {feature_id}"))?;
        let f = feature_store::get(&self.pool, feature_id)
            .await?
            .with_context(|| format!("no feature {feature_id}"))?;
        let repo = self.repo(f.repo_id).await?;
        let n = f.issue_number;
        // Before the state: an undo reaches a story in any state, and holds those after it.
        let thing = Thing::Story {
            feature: feature_id,
            story: story_id.to_owned(),
        };
        if let Some(decision) = undo::open(&self.pool, &thing).await? {
            return self.carry_undo(&f, story_id, &repo, decision).await;
        }
        if self.hold(feature_id, story_id).await? {
            return Ok(Outcome::Waiting);
        }
        // Gated: the states whose next unit is Test, Build, Resolve or queueing.
        let gated = match s.state.as_str() {
            state::READY | state::GREEN => true,
            state::BUILDING => s.green_sha.is_none(),
            state::QUEUED => s.queue_entry_id.is_none(),
            _ => false,
        };
        if gated && self.gate_row(&s, &repo, n, &f.title).await? {
            return Ok(Outcome::Waiting);
        }
        // Bug #366: an approved test change is made before Build runs again or the pull
        // request is queued.
        let change = match s.state.as_str() {
            state::BUILDING if s.green_sha.is_none() => {
                question::approved_test_change(&self.pool, &work(&s)).await?
            }
            state::GREEN => question::approved_test_change(&self.pool, &work(&s)).await?,
            _ => None,
        };
        if let Some(change) = change {
            let out = self
                .change_tests(&mut s, &repo, n, feature_id, change)
                .await?;
            save(&self.pool, &s).await?;
            return Ok(out);
        }
        let out = match s.state.as_str() {
            state::READY => self.test(&mut s, &repo, n, feature_id).await?,
            state::TESTING => self.check_red(&mut s, &repo, n).await?,
            state::BUILDING if s.green_sha.is_none() => {
                self.build(&mut s, &repo, n, feature_id).await?
            }
            state::BUILDING => self.check_green(&mut s, &repo, n, &f.title).await?,
            state::EXCEPTION => self.exception(&mut s, &repo, n).await?,
            state::GREEN => {
                s.resolves = 0;
                self.enqueue(&mut s, &repo).await?
            }
            state::QUEUED => self.queued(&mut s, &repo, n, feature_id, &f.title).await?,
            state::SHIPPED | state::SATISFIED | state::DROPPED => Outcome::Stopped,
            // The scheduler turns `waiting` into `ready` (B1).
            state::WAITING => Outcome::Waiting,
            other => anyhow::bail!("unknown story state {other:?}"),
        };
        save(&self.pool, &s).await?;
        Ok(out)
    }

    async fn repo(&self, id: i64) -> Result<RepoRef> {
        let (id, name, github, default_branch): (i64, String, String, String) =
            sqlx::query_as("select id, name, github, default_branch from repos where id = $1")
                .bind(id)
                .fetch_one(&self.pool)
                .await
                .context("unknown repo")?;
        Ok(RepoRef {
            id,
            name,
            github,
            default_branch,
        })
    }

    async fn policy(&self, repo: &RepoRef) -> Result<Policy> {
        let toml = self
            .ports
            .code
            .read_file(repo, &repo.default_branch, "bureau42.toml")
            .await?;
        Policy::from_toml(toml.as_deref())
    }

    fn subject(n: i32, s: &StoryRow) -> String {
        format!("feature #{n} story {}", s.story_id)
    }

    /// Stop the story and raise an Inbox exception. `resume` is where `retry` goes back to;
    /// `text` becomes that run's new input.
    async fn raise(
        &self,
        s: &mut StoryRow,
        n: i32,
        resume: &str,
        title: &str,
        text: String,
    ) -> Result<Outcome> {
        let rerun = if s.retries > 0 {
            " after one automatic rerun"
        } else {
            ""
        };
        let milestone: Option<i64> =
            sqlx::query_scalar("select milestone_id from features where id = $1")
                .bind(s.feature_id)
                .fetch_one(&self.pool)
                .await?;
        let warning =
            b42_store::dependants::drop_warning(&self.pool, s.feature_id, &s.story_id).await?;
        let body = format!(
            "{} \"{}\" stopped.\n\n\
             What happened: {title}.\n\n\
             What was tried: the work of the `{resume}` state ran{rerun}. The error text:\n\n{text}\n\n\
             {warning}\n\n\
             What each option does:\n\
             - {RETRY}: run the step again with the error text above (and your note) as new input\n\
             - {DROP}: leave the story stopped, nothing more runs; independent stories go on\n",
            names::path(milestone, n, s.n, &s.story_id),
            s.title
        );
        let id = self
            .ports
            .inbox
            .raise(
                "exception",
                &Self::subject(n, s),
                &format!("{}: {title}", names::story(n, s.n, &s.story_id)),
                &body,
                &[RETRY, DROP],
            )
            .await?;
        s.inbox_item_id = Some(id);
        s.resume_state = Some(resume.into());
        s.detail = text;
        s.state = state::EXCEPTION.into();
        Ok(Outcome::Advanced)
    }

    /// One automatic rerun with `text` as new input, then an exception (SYS-9, SYS-39).
    async fn retry_or_raise(
        &self,
        s: &mut StoryRow,
        n: i32,
        resume: &str,
        title: &str,
        text: String,
    ) -> Result<Outcome> {
        if s.retries < 1 {
            s.retries += 1;
            s.input = Some(text);
            s.state = resume.into();
            if resume == state::BUILDING {
                s.green_sha = None;
            }
            Ok(Outcome::Advanced)
        } else {
            self.raise(s, n, resume, title, text).await
        }
    }

    async fn step_failed(
        &self,
        s: &mut StoryRow,
        n: i32,
        resume: &str,
        step: Step,
        reason: FailReason,
        detail: String,
    ) -> Result<Outcome> {
        let name = step.as_str();
        let title = match reason {
            FailReason::Budget => format!("{name} step over budget"),
            FailReason::Timeout => format!("{name} step timed out"),
            FailReason::SameInput => format!("{name} step refused: same input"),
            FailReason::AgentError => format!("{name} step failed"),
        };
        match reason {
            FailReason::AgentError => self.retry_or_raise(s, n, resume, &title, detail).await,
            _ => self.raise(s, n, resume, &title, detail).await,
        }
    }

    /// Has the wait for CI on `sha` run past the policy's `ci_timeout`? The first look starts
    /// the clock.
    async fn ci_wait_expired(&self, s: &StoryRow, repo: &RepoRef, sha: &str) -> Result<bool> {
        let timeout = self.policy(repo).await?.ci_timeout;
        let now = (self.now)();
        let key = (s.feature_id, s.story_id.clone(), sha.to_owned());
        let first = {
            let mut waits = self.ci_waits.lock().unwrap();
            // An older commit of this story is no longer waited on.
            waits.retain(|(f, id, c), _| (*f, id) != (s.feature_id, &s.story_id) || c == sha);
            *waits.entry(key.clone()).or_insert(now)
        };
        if now.saturating_duration_since(first) < timeout {
            return Ok(false);
        }
        self.ci_waits.lock().unwrap().remove(&key);
        Ok(true)
    }

    async fn ci_pending(
        &self,
        s: &mut StoryRow,
        repo: &RepoRef,
        n: i32,
        sha: &str,
        resume: &str,
        what: &str,
    ) -> Result<Outcome> {
        if !self.ci_wait_expired(s, repo, sha).await? {
            return Ok(Outcome::Waiting);
        }
        let text = format!("timed out waiting for CI on the {what} commit {sha}");
        self.raise(s, n, resume, "CI did not finish", text).await
    }

    /// CI of `sha` did not start (#182): the step is not judged. Ask for CI again when due,
    /// tell the owner once, and wait; the CI timeout starts over when CI runs.
    async fn ci_not_started(
        &self,
        s: &StoryRow,
        repo: &RepoRef,
        sha: &str,
        url: &str,
        reason: &str,
    ) -> Result<Outcome> {
        self.ci_waits
            .lock()
            .unwrap()
            .remove(&(s.feature_id, s.story_id.clone(), sha.to_owned()));
        if ci_outage::waits(&self.pool, repo.id, sha).await?
            && let Err(e) = self.ports.code.restart_ci(repo, sha).await
        {
            eprintln!("b42: cannot run CI of {sha} again: {e:#}");
        }
        if ci_outage::claim_tell(&self.pool, repo.id).await? {
            let (subject, title, body) = ci_outage::item(&repo.github, reason, url);
            let raised = self
                .ports
                .inbox
                .raise("exception", &subject, &title, &body, ci_outage::OPTIONS)
                .await;
            if let Err(e) = raised {
                ci_outage::untell(&self.pool, repo.id).await?;
                return Err(e);
            }
        }
        Ok(Outcome::Waiting)
    }

    // ready: run Test, check the commit (SYS-35, SYS-39), push the branch.
    async fn test(
        &self,
        s: &mut StoryRow,
        repo: &RepoRef,
        n: i32,
        feature_id: i64,
    ) -> Result<Outcome> {
        let policy = self.policy(repo).await?;
        let hpath = handoff_path(n, &s.story_id, Step::Test);
        let feature_md = self
            .ports
            .code
            .read_file(
                repo,
                &repo.default_branch,
                &format!("docs/features/{n}/feature.md"),
            )
            .await?;
        let (prompt, mut pack) = test_prompt(
            n,
            s,
            &policy,
            feature_md.as_deref(),
            s.input.as_deref(),
            &hpath,
        );
        self.add_answers(s, &mut pack).await?;
        b42_store::unsaved::mark(&self.pool).await?;
        let res = self
            .ports
            .runner
            .run(&StepRequest {
                repo: repo.clone(),
                step: Step::Test,
                bug_id: feature_id,
                story_id: Some(s.story_id.clone()),
                prompt,
                context_pack: pack,
                base_branch: repo.default_branch.clone(),
                merge_branch: None,
                handoff: Some(hpath.clone()),
            })
            .await?;
        if let StepStatus::Failed { reason, detail } = res.status {
            return self
                .step_failed(s, n, state::READY, Step::Test, reason, detail)
                .await;
        }
        // No commit and a verdict file: the behaviour is already on the default branch.
        if res.commits.is_empty()
            && let Ok(text) = b42_confined::read_to_string(&res.repo_dir, TEST_VERDICT_PATH)
        {
            return self
                .satisfied(s, n, repo, &res.repo_dir, &hpath, &text)
                .await;
        }
        // The handoff is the step's own output (SYS-32), not part of the red commit.
        let commits = handoff::strip(&res.commits, &hpath);
        if let Err(m) = check_story_paths(&policy, &s.paths, &commits) {
            return self
                .retry_or_raise(s, n, state::READY, "story paths violated", m)
                .await;
        }
        let red = match policy::check_story_test_commit(&policy, &commits) {
            Ok(r) => r,
            Err(m) => {
                let mut m = as_test_step(m);
                if commits.is_empty() {
                    m.push_str(&format!(
                        " If the story's behaviour is already on the default branch, commit \
                         nothing and write {TEST_VERDICT_PATH} instead (see the prompt)."
                    ));
                }
                return self
                    .retry_or_raise(s, n, state::READY, "Test rejected", m)
                    .await;
            }
        };
        // Exactly one commit, so its removed lines are against the default branch.
        let removed: Vec<&str> = commits
            .iter()
            .flat_map(|c| c.removed.keys().map(String::as_str))
            .collect();
        let mut on_main = HashSet::new();
        for path in &removed {
            if self
                .ports
                .code
                .read_file(repo, &repo.default_branch, path)
                .await?
                .is_some()
            {
                on_main.insert((*path).to_owned());
            }
        }
        if let Err(m) = check_removed_lines(&s.changes_tests, &removed, &on_main) {
            return self
                .retry_or_raise(s, n, state::READY, "Test rejected", m)
                .await;
        }
        let brief = match handoff::read(&res.repo_dir, &res.commits, &hpath) {
            Ok(t) => t,
            Err(m) => {
                return self
                    .retry_or_raise(s, n, state::READY, "Test rejected", m)
                    .await;
            }
        };
        let unlisted: Vec<&str> = red
            .stubs
            .iter()
            .filter(|f| !brief.contains(f.as_str()))
            .map(String::as_str)
            .collect();
        if !unlisted.is_empty() {
            let m = format!(
                "The handoff does not list the stubs: name {} in `## State`.",
                unlisted.join(", ")
            );
            return self
                .retry_or_raise(s, n, state::READY, "Test rejected", m)
                .await;
        }
        let br = branch(n, &s.story_id);
        // The branch may hold an earlier Test attempt: replace it.
        let sha = self
            .ports
            .code
            .push_branch(repo, &res.repo_dir, &br, true)
            .await?;
        s.branch = Some(br);
        s.red_sha = Some(sha);
        s.test_files = [red.files, red.stubs].concat();
        // The new tests are known once CI reports them.
        s.test_ids = named_ids(&s.changes_tests);
        s.input = None;
        s.state = state::TESTING.into();
        self.accept(s, Step::Test, s.branch.as_deref(), &hpath, &brief)
            .await?;
        Ok(Outcome::Advanced)
    }

    /// The Test run made no commit and left a verdict: accept it when every named test exists,
    /// else reject it like any Test run (one rerun with the reason, then an exception).
    async fn satisfied(
        &self,
        s: &mut StoryRow,
        n: i32,
        repo: &RepoRef,
        dir: &std::path::Path,
        hpath: &str,
        verdict: &str,
    ) -> Result<Outcome> {
        let tests = match check_satisfied(dir, verdict) {
            Ok(t) => t,
            Err(m) => {
                let form = self.policy(repo).await?.test_id_form();
                let m = m.replace("path/to/test_file.py::test_name", form);
                return self
                    .retry_or_raise(s, n, state::READY, "Test rejected", m)
                    .await;
            }
        };
        let brief = match handoff::read(dir, &[], hpath) {
            Ok(t) => t,
            Err(m) => {
                return self
                    .retry_or_raise(s, n, state::READY, "Test rejected", m)
                    .await;
            }
        };
        s.detail = format!("already on main: covered by {}", tests.join(", "));
        s.input = None;
        s.retries = 0;
        s.state = state::SATISFIED.into();
        self.accept(s, Step::Test, None, hpath, &brief).await?;
        Ok(Outcome::Advanced)
    }

    /// Bug #366: Build may not change tests, so an approved test change is a Test run on the
    /// story branch, limited to the files the approved questions name (in the story's `paths`
    /// or not). It only adds to the branch; CI then judges it like a Build, and a red one gives
    /// Build its input.
    async fn change_tests(
        &self,
        s: &mut StoryRow,
        repo: &RepoRef,
        n: i32,
        feature_id: i64,
        change: question::TestChange,
    ) -> Result<Outcome> {
        let policy = self.policy(repo).await?;
        let br = s.branch.clone().context("test change without branch")?;
        let hpath = handoff_path(n, &s.story_id, Step::Test);
        let (prompt, mut pack) = test_change_prompt(n, s, &policy, &change, &hpath);
        self.add_answers(s, &mut pack).await?;
        b42_store::unsaved::mark(&self.pool).await?;
        let res = self
            .ports
            .runner
            .run(&StepRequest {
                repo: repo.clone(),
                step: Step::Test,
                bug_id: feature_id,
                story_id: Some(s.story_id.clone()),
                prompt,
                context_pack: pack,
                base_branch: br.clone(),
                merge_branch: None,
                handoff: Some(hpath.clone()),
            })
            .await?;
        if let StepStatus::Failed { reason, detail } = res.status {
            return self
                .step_failed(s, n, state::BUILDING, Step::Test, reason, detail)
                .await;
        }
        let commits = handoff::strip(&res.commits, &hpath);
        let checked =
            policy::check_test_change(&policy, &commits, &change.files).and_then(|files| {
                handoff::read(&res.repo_dir, &res.commits, &hpath).map(|brief| (files, brief))
            });
        let (files, brief) = match checked {
            Ok(c) => c,
            Err(m) => {
                return self
                    .retry_or_raise(s, n, state::BUILDING, "Test rejected", m)
                    .await;
            }
        };
        let sha = self
            .ports
            .code
            .push_branch(repo, &res.repo_dir, &br, false)
            .await?;
        // They are the story's tests now: Build may not change them.
        for f in files {
            if !s.test_files.contains(&f) {
                s.test_files.push(f);
            }
        }
        // Bug #393: sent back from Resolve, Build runs next; else CI judges this commit.
        s.green_sha = change.then_build.is_none().then_some(sha);
        s.green_ci_url = None;
        s.input = change.then_build;
        s.retries = 0;
        s.state = state::BUILDING.into();
        self.accept(s, Step::Test, Some(&br), &hpath, &brief)
            .await?;
        question::test_change_applied(&self.pool, &change.items).await?;
        Ok(Outcome::Advanced)
    }

    // testing: wait for CI on the Test commit (red proof, SYS-35).
    async fn check_red(&self, s: &mut StoryRow, repo: &RepoRef, n: i32) -> Result<Outcome> {
        let sha = s.red_sha.clone().context("testing without red_sha")?;
        let status = self.ports.code.ci_status(repo, &sha).await?;
        if matches!(status, CiStatus::Success { .. } | CiStatus::Failure { .. }) {
            ci_outage::ran(&self.pool, repo.id, &sha).await?;
        }
        match status {
            CiStatus::NotStarted { url, reason } => {
                self.ci_not_started(s, repo, &sha, &url, &reason).await
            }
            CiStatus::Pending => {
                self.ci_pending(s, repo, n, &sha, state::READY, "Test")
                    .await
            }
            CiStatus::Success { .. } => {
                let m = "CI is green on the Test commit: the new tests do not fail.".to_string();
                self.retry_or_raise(s, n, state::READY, "Test rejected", m)
                    .await
            }
            CiStatus::Failure { url, failed, log } => {
                let text = failure_text(&failed, &log);
                let rejected = |m: String| format!("{}\n\n{text}", as_test_step(m));
                if failed.is_empty() {
                    let mut m = policy::check_red_ci(&failed, &[], &[])
                        .err()
                        .unwrap_or_default();
                    if self.policy(repo).await?.stubs {
                        m = format!("{m} {NO_REPORT_HINT}");
                    }
                    return self
                        .retry_or_raise(s, n, state::READY, "Test rejected", rejected(m))
                        .await;
                }
                // What is new is what the report of the base commit does not have.
                let base_sha = self.ports.code.parent_sha(repo, &sha).await?;
                let base = match self.ports.code.test_report(repo, &base_sha).await? {
                    Report::Cases(c) => c,
                    Report::Pending => {
                        return self
                            .ci_pending(s, repo, n, &base_sha, state::READY, "base")
                            .await;
                    }
                    Report::NotStarted { url, reason } => {
                        return self.ci_not_started(s, repo, &base_sha, &url, &reason).await;
                    }
                    Report::Missing(why) => {
                        let m = format!(
                            "there is no test report of the base commit {base_sha}, so no test \
                             can be told to be new: {why}"
                        );
                        return self
                            .raise(s, n, state::READY, "no base test report", m)
                            .await;
                    }
                };
                ci_outage::ran(&self.pool, repo.id, &base_sha).await?;
                let head = match self.ports.code.test_report(repo, &sha).await? {
                    Report::Cases(c) => c,
                    Report::Pending => return Ok(Outcome::Waiting),
                    Report::NotStarted { url, reason } => {
                        return self.ci_not_started(s, repo, &sha, &url, &reason).await;
                    }
                    Report::Missing(why) => {
                        let m =
                            rejected(format!("there is no test report of the Test commit: {why}"));
                        return self
                            .retry_or_raise(s, n, state::READY, "Test rejected", m)
                            .await;
                    }
                };
                match check_test_red(&s.changes_tests, &failed, &head, &base) {
                    Err(m) => {
                        self.retry_or_raise(s, n, state::READY, "Test rejected", rejected(m))
                            .await
                    }
                    Ok((test_ids, failing)) => {
                        s.test_ids = test_ids;
                        s.red_ci_url = Some(url);
                        s.failing_tests = failing;
                        s.input = Some(text);
                        s.retries = 0;
                        s.green_sha = None;
                        s.state = state::BUILDING.into();
                        Ok(Outcome::Advanced)
                    }
                }
            }
        }
    }

    // building, no green_sha yet: run Build, check the files, push (SYS-35, SYS-39).
    async fn build(
        &self,
        s: &mut StoryRow,
        repo: &RepoRef,
        n: i32,
        feature_id: i64,
    ) -> Result<Outcome> {
        let policy = self.policy(repo).await?;
        let br = s.branch.clone().context("building without branch")?;
        let hpath = handoff_path(n, &s.story_id, Step::Build);
        let (prompt, mut pack) =
            build_prompt(n, s, &policy, s.input.as_deref().unwrap_or(""), &hpath);
        self.add_answers(s, &mut pack).await?;
        b42_store::unsaved::mark(&self.pool).await?;
        let res = self
            .ports
            .runner
            .run(&StepRequest {
                repo: repo.clone(),
                step: Step::Build,
                bug_id: feature_id,
                story_id: Some(s.story_id.clone()),
                prompt,
                context_pack: pack,
                base_branch: br.clone(),
                merge_branch: None,
                handoff: Some(hpath.clone()),
            })
            .await?;
        if let StepStatus::Failed { reason, detail } = res.status {
            return self
                .step_failed(s, n, state::BUILDING, Step::Build, reason, detail)
                .await;
        }
        let commits = handoff::strip(&res.commits, &hpath);
        if let Err(m) = check_story_paths(&policy, &s.paths, &commits) {
            return self
                .retry_or_raise(s, n, state::BUILDING, "story paths violated", m)
                .await;
        }
        // Green proof, file rules: no change to a test file (SYS-35). `never` is already
        // rejected above; a rerun is the same for both (design §2).
        match policy::check_fix(&policy, &commits, &proof_files(&policy, s)) {
            FixVerdict::Accept => {}
            FixVerdict::Reject(m) | FixVerdict::Never(m) => {
                let mut m = m.replace("The fix step", "The Build step");
                m = m.replace("The fix", "The Build step");
                // Red CI on tests that Build cannot touch: say why the rerun cannot help.
                if let Some(note) = outside_note_in(s.input.as_deref()) {
                    m = format!("{m}\n\n{note}");
                }
                return self
                    .retry_or_raise(s, n, state::BUILDING, "Build rejected", m)
                    .await;
            }
        }
        if policy.stubs {
            let left = self.stubs_left(repo, &policy, s, &br, &commits).await?;
            if !left.is_empty() {
                let m = format!(
                    "The Build step leaves a `todo!()` or `unimplemented!()` that the default \
                     branch does not have, in: {}. Replace every stub.",
                    left.join(", ")
                );
                return self
                    .retry_or_raise(s, n, state::BUILDING, "Build rejected", m)
                    .await;
            }
        }
        let brief = match handoff::read(&res.repo_dir, &res.commits, &hpath) {
            Ok(t) => t,
            Err(m) => {
                return self
                    .retry_or_raise(s, n, state::BUILDING, "Build rejected", m)
                    .await;
            }
        };
        let sha = self
            .ports
            .code
            .push_branch(repo, &res.repo_dir, &br, false)
            .await?;
        s.green_sha = Some(sha);
        s.input = None;
        self.accept(s, Step::Build, Some(&br), &hpath, &brief)
            .await?;
        Ok(Outcome::Advanced)
    }

    /// SYS-68: the files that would hold more stubs after `commits` than the default branch
    /// has in them. Counted over the story branch plus the commits' lines, so that nothing
    /// left uncommitted in the clone counts.
    async fn stubs_left(
        &self,
        repo: &RepoRef,
        policy: &Policy,
        s: &StoryRow,
        br: &str,
        commits: &[CommitInfo],
    ) -> Result<Vec<String>> {
        let mut files = stub_files(policy, s);
        files.extend(
            commits
                .iter()
                .flat_map(|c| c.files.clone())
                .filter(|f| f.ends_with(".rs") && !policy.is_test_path(f)),
        );
        files.sort();
        files.dedup();
        let mut left = Vec::new();
        for f in files {
            let code = &self.ports.code;
            let head = code.read_file(repo, br, &f).await?.unwrap_or_default();
            let main = code.read_file(repo, &repo.default_branch, &f).await?;
            let lines = |of: fn(&CommitInfo) -> &BTreeMap<String, Vec<String>>| -> usize {
                commits
                    .iter()
                    .filter_map(|c| of(c).get(&f))
                    .flatten()
                    .map(|l| stubs::count(l))
                    .sum()
            };
            let after = (stubs::count_text(&head) + lines(|c| &c.added))
                .saturating_sub(lines(|c| &c.removed));
            if after > stubs::count_text(&main.unwrap_or_default()) {
                left.push(f);
            }
        }
        Ok(left)
    }

    // building, green_sha set: wait for CI on the Build head (green proof), then open the PR.
    async fn check_green(
        &self,
        s: &mut StoryRow,
        repo: &RepoRef,
        n: i32,
        feature_title: &str,
    ) -> Result<Outcome> {
        let sha = s.green_sha.clone().context("no green_sha")?;
        let status = self.ports.code.ci_status(repo, &sha).await?;
        if matches!(status, CiStatus::Success { .. } | CiStatus::Failure { .. }) {
            ci_outage::ran(&self.pool, repo.id, &sha).await?;
        }
        match status {
            CiStatus::NotStarted { url, reason } => {
                self.ci_not_started(s, repo, &sha, &url, &reason).await
            }
            CiStatus::Pending => {
                self.ci_pending(s, repo, n, &sha, state::BUILDING, "Build")
                    .await
            }
            CiStatus::Success { url } => {
                s.green_ci_url = Some(url);
                self.open_pr(s, repo, n, feature_title).await?;
                // The next tick queues it (`enqueue`).
                s.state = state::GREEN.into();
                Ok(Outcome::Advanced)
            }
            CiStatus::Failure { failed, log, .. } => {
                let mut text = failure_text(&failed, &log);
                if let Some(note) = outside_tests_note(&failed, &own_test_files(s), &s.paths) {
                    text = format!("{note}\n\n{text}");
                }
                // A test change Build asked for explains the red: no rerun is used up, the
                // story waits for the answer (bug #366).
                if question::test_change_pending(&self.pool, &work(s)).await? {
                    s.input = Some(text);
                    s.retries = 0;
                    s.green_sha = None;
                    return Ok(Outcome::Advanced);
                }
                self.retry_or_raise(s, n, state::BUILDING, "CI is red after Build", text)
                    .await
            }
        }
    }

    /// SYS-32: the pull request description: the proofs, the run line, the commits and the handoffs
    /// of this story's steps (not the feature's earlier ones, which are already on the default
    /// branch). `step` is the step that just pushed; `resolved` the sha of a Resolve merge.
    async fn brief(
        &self,
        s: &StoryRow,
        repo: &RepoRef,
        n: i32,
        feature_title: &str,
        step: Step,
        resolved: Option<&str>,
    ) -> Result<String> {
        let br = s.branch.clone().context("pull request without branch")?;
        let mut top = format!(
            "Story `{}` of feature F{n} \"{feature_title}\": {}.\n\n\
             Red proof: {} (CI fails only on the {} tests: {}) {}\n\
             Green proof: {} (CI passes) {}\n",
            names::story(n, s.n, &s.story_id),
            s.title,
            s.red_sha.as_deref().unwrap_or("?"),
            if s.changes_tests.is_empty() {
                "added"
            } else {
                "added and changed"
            },
            s.test_ids.join(", "),
            s.red_ci_url.as_deref().unwrap_or(""),
            s.green_sha.as_deref().unwrap_or("?"),
            s.green_ci_url.as_deref().unwrap_or(""),
        );
        // A description rebuilt for an answer no longer has the merge's sha.
        if resolved.is_some() || s.resolves > 0 {
            let as_sha = resolved.map(|sha| format!(" as {sha}")).unwrap_or_default();
            top.push_str(&format!(
                "Resolve: the merge queue could not merge this pull request; merged the default \
                 branch in{as_sha}.\n"
            ));
        }
        let mut handoffs = Vec::new();
        for step in [Step::Test, Step::Build, Step::Resolve] {
            let p = handoff_path(n, &s.story_id, step);
            if let Some(t) = self.ports.code.read_file(repo, &br, &p).await? {
                handoffs.push((p, t));
            }
        }
        let run = handoff::last_run(&self.pool, Work::Feature, s.feature_id, step).await;
        let line = handoff::run_line(step, run);
        Ok(match self.ports.code.branch_commits(repo, &br).await {
            Ok(commits) => handoff::pr_body(&top, &line, &commits, &handoffs),
            Err(e) => {
                eprintln!("b42: brief of story {}: {e:#}", s.story_id);
                top
            }
        })
    }

    /// Rebuild the description of the open pull request (SYS-32); best effort, as for the other
    /// lanes.
    async fn rebuild_brief(
        &self,
        s: &StoryRow,
        repo: &RepoRef,
        n: i32,
        feature_title: &str,
        step: Step,
        resolved: Option<&str>,
    ) {
        let Some(pr) = s.pr_number else {
            return;
        };
        let edited = match self.brief(s, repo, n, feature_title, step, resolved).await {
            Ok(body) => self.ports.code.edit_pr_body(repo, pr, &body).await,
            Err(e) => Err(e),
        };
        if let Err(e) = edited {
            eprintln!("b42: brief of story {}: {e:#}", s.story_id);
        }
    }

    /// SYS-36: one pull request per story, from `story/<n>/<id>` into the default branch.
    async fn open_pr(
        &self,
        s: &mut StoryRow,
        repo: &RepoRef,
        n: i32,
        feature_title: &str,
    ) -> Result<()> {
        if s.pr_number.is_some() {
            return Ok(());
        }
        let br = s.branch.clone().context("green without branch")?;
        let body = self
            .brief(s, repo, n, feature_title, Step::Build, None)
            .await?;
        let pr = self
            .ports
            .code
            .open_pr(
                repo,
                &br,
                &format!("{}: {}", names::story(n, s.n, &s.story_id), s.title),
                &body,
            )
            .await?;
        // Persist at once: a crash after this must not open a second PR.
        s.pr_number = Some(pr);
        save(&self.pool, s).await?;
        Ok(())
    }

    // green: put the pull request into the merge queue (SYS-36). The queue's own update of the
    // branch with the default branch is this lane's Rebase (ADR-0014).
    async fn enqueue(&self, s: &mut StoryRow, repo: &RepoRef) -> Result<Outcome> {
        let pr = s.pr_number.context("green without a pull request")?;
        let br = s.branch.clone().context("green without branch")?;
        s.queue_entry_id = Some(self.ports.queue.enqueue(repo, pr, &br).await?);
        s.retries = 0;
        s.input = None;
        s.state = state::QUEUED.into();
        // Persist at once: a crash after this must not queue a second entry.
        save(&self.pool, s).await?;
        Ok(Outcome::Advanced)
    }

    // queued: wait for the queue; shipped when merged; Resolve once when it failed (SYS-40).
    async fn queued(
        &self,
        s: &mut StoryRow,
        repo: &RepoRef,
        n: i32,
        feature_id: i64,
        feature_title: &str,
    ) -> Result<Outcome> {
        let Some(id) = s.queue_entry_id else {
            // Bug #393: the owner's yes to a Resolve question sends the story back to Building,
            // where an approved test change runs first, then Build, both on the story branch.
            if let Some(back) = question::resolve_send_back(&self.pool, &work(s)).await? {
                s.green_sha = None;
                s.green_ci_url = None;
                s.input = Some(back.text);
                s.retries = 0;
                s.state = state::BUILDING.into();
                save(&self.pool, s).await?;
                question::test_change_applied(&self.pool, &back.items).await?;
                return Ok(Outcome::Advanced);
            }
            // No entry: Resolve has input to act on (the queue's failure, or the owner's retry),
            // else the pull request is queued again.
            return if s.input.is_some() {
                self.resolve(s, repo, n, feature_id, feature_title).await
            } else {
                self.enqueue(s, repo).await
            };
        };
        let e = self.ports.queue.entry(id).await?;
        match e.state {
            // SYS-62: the owner's note is Build's new input.
            QueueState::SentBack => {
                s.queue_entry_id = None;
                s.green_sha = None;
                s.green_ci_url = None;
                s.input = Some(sent_back(&e.detail));
                s.retries = 0;
                s.state = state::BUILDING.into();
                Ok(Outcome::Advanced)
            }
            QueueState::Dropped => {
                self.close_dropped(s, repo).await?;
                s.state = state::DROPPED.into();
                Ok(Outcome::Stopped)
            }
            QueueState::Queued | QueueState::Updating | QueueState::Checking => {
                Ok(Outcome::Waiting)
            }
            QueueState::Merged => {
                let pr = s.pr_number.context("queued without a pull request")?;
                let Some(sha) = self.ports.code.pr_merge_sha(repo, pr).await? else {
                    return Ok(Outcome::Waiting);
                };
                // `save` stamps `shipped_at`; the scheduler's `built` check reads it and
                // `pr_number` (SYS-41).
                // `queue_entry_id` stays: it links the story to its last queue entry (queue wait).
                s.merge_sha = Some(sha);
                s.state = state::SHIPPED.into();
                Ok(Outcome::Stopped)
            }
            QueueState::Failed | QueueState::Cancelled => {
                let text = format!("The merge queue ended {:?}: {}", e.state, e.detail);
                s.queue_entry_id = None;
                if s.resolves < 1 {
                    // A conflict, or CI red after the queue merged the default branch in:
                    // Resolve runs once, with the queue's text as its input.
                    s.input = Some(text);
                    s.retries = 0;
                    Ok(Outcome::Advanced)
                } else {
                    self.raise(
                        s,
                        n,
                        state::QUEUED,
                        "Merge queue failed after Resolve",
                        text,
                    )
                    .await
                }
            }
        }
    }

    // queued, no entry, with input: run Resolve, check the merge, push; the next tick queues the
    // pull request again, and the queue's CI is the result's second look (ADR-0014).
    async fn resolve(
        &self,
        s: &mut StoryRow,
        repo: &RepoRef,
        n: i32,
        feature_id: i64,
        feature_title: &str,
    ) -> Result<Outcome> {
        let policy = self.policy(repo).await?;
        let br = s.branch.clone().context("queued without branch")?;
        let pr = s.pr_number.context("queued without a pull request")?;
        let hpath = handoff_path(n, &s.story_id, Step::Resolve);
        let others: Vec<StoryRow> = list(&self.pool, feature_id)
            .await?
            .into_iter()
            .filter(|o| o.story_id != s.story_id && o.state == state::SHIPPED)
            .collect();
        let mut files = self.ports.code.pr_files(repo, pr).await?;
        files.sort();
        let (prompt, mut pack) = resolve_prompt(
            n,
            s,
            &others,
            &files,
            &policy,
            repo,
            s.input.as_deref().unwrap_or(""),
            &hpath,
        );
        self.add_answers(s, &mut pack).await?;
        b42_store::unsaved::mark(&self.pool).await?;
        let res = self
            .ports
            .runner
            .run(&StepRequest {
                repo: repo.clone(),
                step: Step::Resolve,
                bug_id: feature_id,
                story_id: Some(s.story_id.clone()),
                prompt,
                context_pack: pack,
                base_branch: br.clone(),
                merge_branch: Some(repo.default_branch.clone()),
                handoff: Some(hpath.clone()),
            })
            .await?;
        if let StepStatus::Failed { reason, detail } = res.status {
            return self
                .step_failed(s, n, state::QUEUED, Step::Resolve, reason, detail)
                .await;
        }
        // The merge commit's files are its diff against the default branch, so they hold the
        // whole story, its Test and Build handoffs too: strip every handoff of the story.
        let commits = [Step::Test, Step::Build]
            .into_iter()
            .fold(handoff::strip(&res.commits, &hpath), |c, step| {
                handoff::strip(&c, &handoff_path(n, &s.story_id, step))
            });
        // An approved test change may lie outside the story's paths (bug #366).
        let mut paths = s.paths.clone();
        paths.extend(s.test_files.iter().map(|f| globset::escape(f)));
        if let Err(m) = check_resolve(
            &policy,
            &paths,
            &res.base_sha,
            res.merge_head.as_deref(),
            &commits,
        ) {
            return self
                .retry_or_raise(s, n, state::QUEUED, "Resolve rejected", m)
                .await;
        }
        let brief = match handoff::read(&res.repo_dir, &res.commits, &hpath) {
            Ok(t) => t,
            Err(m) => {
                return self
                    .retry_or_raise(s, n, state::QUEUED, "Resolve rejected", m)
                    .await;
            }
        };
        // A merge on top of the branch: only add, never force.
        let sha = self
            .ports
            .code
            .push_branch(repo, &res.repo_dir, &br, false)
            .await?;
        s.resolves += 1;
        s.retries = 0;
        s.input = None;
        self.accept(s, Step::Resolve, Some(&br), &hpath, &brief)
            .await?;
        // SYS-32: the description gets the Resolve handoff.
        self.rebuild_brief(s, repo, n, feature_title, Step::Resolve, Some(&sha))
            .await;
        Ok(Outcome::Advanced)
    }

    /// A dropped story closes its pull request and deletes its branch, as `b42 demo reset` does.
    async fn close_dropped(&self, s: &StoryRow, repo: &RepoRef) -> Result<()> {
        if let Some(pr) = s.pr_number {
            self.ports
                .host
                .close_pr(repo, pr, "Dropped by the owner.")
                .await?;
        }
        if let Some(br) = &s.branch {
            self.ports.host.delete_branch(repo, br).await?;
        }
        Ok(())
    }

    // exception: wait for the owner's answer.
    async fn exception(&self, s: &mut StoryRow, repo: &RepoRef, n: i32) -> Result<Outcome> {
        let item = s.inbox_item_id.context("exception without inbox item")?;
        let Some(a) = read_answer(self.ports.inbox.as_ref(), &self.pool, item).await? else {
            return Ok(Outcome::Waiting);
        };
        match a.option.as_str() {
            RETRY => {
                let resume = s.resume_state.take().unwrap_or_else(|| state::READY.into());
                let detail = std::mem::take(&mut s.detail);
                s.input = Some(a.retry_input(detail));
                s.retries = 0;
                s.inbox_item_id = None;
                if resume == state::BUILDING {
                    s.green_sha = None;
                }
                if resume == state::QUEUED {
                    // A fresh round: Resolve runs once more with the text and note as input.
                    s.resolves = 0;
                    s.queue_entry_id = None;
                }
                s.state = resume;
                Ok(Outcome::Advanced)
            }
            DROP => {
                self.close_dropped(s, repo).await?;
                s.resume_state = None;
                s.inbox_item_id = None;
                s.state = state::DROPPED.into();
                Ok(Outcome::Stopped)
            }
            other => anyhow::bail!(
                "unknown answer {other:?} to the exception of story {} of feature #{n}",
                s.story_id
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use b42_bug::fakes::commit;

    fn policy() -> Policy {
        Policy::from_toml(Some("never = [\".github/**\"]")).unwrap()
    }

    fn paths() -> Vec<String> {
        vec!["src/export/**".into(), "tests/test_export.py".into()]
    }

    #[test]
    fn sys39_paths_inside_the_story_pass() {
        let c = commit(
            "m",
            &[
                ("src/export/csv.py", &["x"]),
                ("tests/test_export.py", &["x"]),
            ],
        );
        assert!(check_story_paths(&policy(), &paths(), &[c]).is_ok());
    }

    #[test]
    fn sys39_a_file_outside_or_on_a_never_path_is_named() {
        let c = commit(
            "m",
            &[
                ("src/other.py", &["x"]),
                (".github/workflows/ci.yml", &["x"]),
            ],
        );
        let e = check_story_paths(&policy(), &paths(), &[c]).unwrap_err();
        assert!(
            e.contains("never to change: .github/workflows/ci.yml"),
            "{e}"
        );
        assert!(
            e.contains("outside the story's paths") && e.contains("src/other.py"),
            "{e}"
        );
        assert!(
            !e.contains("outside the story's paths (src/export/**, tests/test_export.py): .github")
        );
    }

    #[test]
    fn sys32_the_story_handoff_names_the_story() {
        assert_eq!(
            handoff_path(3, "csv-writer", Step::Test),
            "docs/features/3/handoffs/csv-writer-test.md"
        );
        assert_eq!(branch(3, "csv-writer"), "story/3/csv-writer");
    }

    #[test]
    fn a_named_test_file_counts_as_the_stories_own_in_the_outside_note() {
        let failed = [b42_bug::fakes::failed_test(
            "tests.test_render",
            "test_empty",
        )];
        assert!(outside_tests_note(&failed, &[], &paths()).is_some());
        let named = named_files(&["tests/test_render.py::test_empty".to_string()]);
        assert!(outside_tests_note(&failed, &named, &paths()).is_none());
    }

    #[test]
    fn still_passing_ignores_the_parametrization_suffix() {
        let expected = ["a.py::test_x".to_string(), "a.py::test_y".to_string()];
        assert_eq!(
            still_passing(&expected, &["a.py::test_x[1]".to_string()]),
            ["a.py::test_y"]
        );
    }

    #[test]
    fn the_embedded_playbooks_render() {
        let s = StoryRow {
            feature_id: 1,
            story_id: "a".into(),
            n: 1,
            title: "A".into(),
            after: vec![],
            paths: paths(),
            spec: "Do a.".into(),
            changes_tests: vec![],
            state: "ready".into(),
            branch: None,
            pr_number: None,
            red_sha: None,
            green_sha: None,
            red_ci_url: None,
            green_ci_url: None,
            inbox_item_id: None,
            retries: 0,
            input: None,
            resume_state: None,
            test_files: vec![],
            test_ids: vec![],
            failing_tests: vec!["tests/test_export.py::test_a".into()],
            detail: String::new(),
            queue_entry_id: None,
            resolves: 0,
            merge_sha: None,
        };
        let (p, pack) = test_prompt(3, &s, &policy(), Some("# F"), Some("no"), "h.md");
        assert!(p.contains("`Test 3/a: A`") && p.contains("Your previous attempt was rejected"));
        assert_eq!(pack.len(), 3);
        let (p, _) = build_prompt(3, &s, &policy(), "out", "h.md");
        assert!(p.contains("`Build 3/a: A`") && p.contains("tests/test_export.py::test_a"));
        assert!(p.contains("Do not change, move, delete or add any test file"));
        assert!(!p.contains("stubs"), "{p}");

        // A Rust repository with stubs: its own test ids, and the two stub sections.
        let rust = Policy::from_toml(Some(
            "stubs = \"todo!()\"\nacceptance = \"crates/a/tests/f<n>.rs\"\n\
             tests = [\"crates/*/tests/**\"]",
        ))
        .unwrap();
        let (p, _) = test_prompt(3, &s, &rust, None, Some("no"), "h.md");
        assert!(
            p.contains("crates/<crate>/tests/<file>.rs::test_name"),
            "{p}"
        );
        assert!(
            !p.contains("test_file.py") && p.contains("Stubs: this repository"),
            "{p}"
        );
        assert!(
            p.ends_with("Your previous attempt was rejected:\nno\nTry again.\n"),
            "{p}"
        );
        let s = StoryRow {
            test_files: vec!["crates/a/tests/t.rs".into(), "crates/a/src/lib.rs".into()],
            ..s
        };
        let (p, _) = build_prompt(3, &s, &rust, "out", "h.md");
        assert!(
            p.contains("added empty stubs in: crates/a/src/lib.rs."),
            "{p}"
        );
    }
}
