//! The Check step (ADR-0011, SYS-31): a fresh session reviews the design pull request before
//! T1 and before T2, against the ADRs and arc42, the requirements, the code and the upcoming
//! work, and writes `.b42/check.json`. It makes no commit.
//!
//! The daemon, not the agent, decides what counts: a finding whose quoted text is not found
//! verbatim at its source is dropped (`verify`). Findings that remain go back to the step that
//! wrote the problem once (SYS-9); what is still open after that round goes into the T1 or T2
//! item. There is no feature state for this: the result is kept in `feature_checks`, keyed by
//! the pull request's head commit, so a tick that comes twice never runs Check twice for the
//! same head and round.
//!
//! A failed Check (budget, timeout, bad report, a commit) is rerun once, then the item is
//! raised anyway with "Not checked: <reason>" as its first line (ADR-0011, Decision 7).

use crate::shape::{FeatureLane, branch, feature_md};
use crate::state::State;
use crate::store::Feature;
use anyhow::{Context, Result};
use b42_bug::playbook;
use b42_bug::ports::{CommitInfo, FailReason, RepoRef, Step, StepRequest, StepStatus};
use b42_pack::{DEFAULT_LIMIT, Inputs, Layout, build_pack};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::collections::{BTreeMap, BTreeSet, HashSet};

pub const CHECK: &str = include_str!("../../../playbooks/check.md");

/// Where the agent writes its report, relative to the work directory.
pub const REPORT_PATH: &str = ".b42/check.json";

/// ASSUMPTION: at most this many files of the pull request's change go into the pack as a
/// diff; the rest is listed. The docs fix no number; a design pull request holds a handful.
const MAX_DIFF_FILES: usize = 40;

/// The step whose output a finding is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepName {
    Shape,
    Design,
    Cut,
}

/// The four kinds of finding (ADR-0011, Decision 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FindingKind {
    Adr,
    Requirement,
    Code,
    Upcoming,
}

/// Where a quoted file is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// The feature branch.
    Branch,
    /// The default branch.
    Main,
    /// The upcoming-work file.
    Upcoming,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quote {
    #[serde(rename = "ref")]
    pub source: Source,
    pub path: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub step: StepName,
    pub kind: FindingKind,
    pub claim: String,
    pub fix: String,
    pub quote: Quote,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Pass,
    Revise,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Report {
    pub verdict: Verdict,
    #[serde(default)]
    pub findings: Vec<Finding>,
}

/// Parse the text of `.b42/check.json`. `Err` is the reason, for the rerun's prompt and the
/// item's first line.
pub fn parse_report(text: &str) -> Result<Report, String> {
    let t = text.trim();
    // A report wrapped in a Markdown fence is still a report.
    let t = t
        .strip_prefix("```json")
        .or_else(|| t.strip_prefix("```"))
        .and_then(|r| r.trim().strip_suffix("```"))
        .unwrap_or(t);
    serde_json::from_str(t.trim()).map_err(|e| {
        format!(
            "{REPORT_PATH} is not a valid report ({e}). It needs {{\"verdict\": \"pass\"|\"revise\", \
             \"findings\": [{{\"step\", \"kind\", \"claim\", \"fix\", \"quote\": {{\"ref\", \"path\", \
             \"text\"}}}}]}}"
        )
    })
}

/// Check what a Check run left: no commit (it reads and reports), and a valid report. `file` is
/// the text of `.b42/check.json` as the work directory holds it, when it can be read.
pub fn check_run(commits: &[CommitInfo], file: Option<String>) -> Result<Report, String> {
    if !commits.is_empty() {
        return Err(format!(
            "The Check run made {} commit(s). Check reads and reports: change no file except \
             {REPORT_PATH} and make no commit.",
            commits.len()
        ));
    }
    let Some(text) = file else {
        return Err(format!("{REPORT_PATH} is missing or unreadable."));
    };
    parse_report(&text)
}

/// The key under which the text a quote is checked against is looked up.
pub type TextKey = (Source, String);

pub fn text_key(q: &Quote) -> TextKey {
    match q.source {
        // One upcoming-work file: its path in the quote is not used.
        Source::Upcoming => (Source::Upcoming, String::new()),
        s => (s, q.path.trim().to_owned()),
    }
}

/// The files `findings` quote, so the caller can read them.
pub fn quoted_files(findings: &[Finding]) -> BTreeSet<TextKey> {
    findings.iter().map(|f| text_key(&f.quote)).collect()
}

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

/// Whether the quote's text is found verbatim in `text` (line endings aside).
pub fn quote_found(q: &Quote, text: Option<&str>) -> bool {
    let want = lf(q.text.trim());
    !want.is_empty() && text.is_some_and(|t| lf(t).contains(&want))
}

/// The findings whose quote is found (`kept`) and the rest (`dropped`).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Verified {
    pub kept: Vec<Finding>,
    pub dropped: Vec<Finding>,
}

/// SYS-31: keep only findings whose quoted text is found verbatim at its source. `texts` holds
/// the text of every quoted file by `text_key`; a missing file is `None` or absent.
pub fn verify(findings: Vec<Finding>, texts: &BTreeMap<TextKey, Option<String>>) -> Verified {
    let mut v = Verified::default();
    for f in findings {
        let text = texts.get(&text_key(&f.quote)).and_then(|t| t.as_deref());
        if quote_found(&f.quote, text) {
            v.kept.push(f);
        } else {
            v.dropped.push(f);
        }
    }
    v
}

fn source_label(q: &Quote) -> String {
    match q.source {
        Source::Branch => format!("{} on the feature branch", q.path),
        Source::Main => format!("{} on the default branch", q.path),
        Source::Upcoming => "the upcoming work".into(),
    }
}

fn kind_label(k: FindingKind) -> &'static str {
    match k {
        FindingKind::Adr => "conflicts with an ADR or arc42",
        FindingKind::Requirement => "requirement duplicates or contradicts another",
        FindingKind::Code => "claim the code does not support",
        FindingKind::Upcoming => "overlaps upcoming work",
    }
}

fn step_label(s: StepName) -> &'static str {
    match s {
        StepName::Shape => "Shape",
        StepName::Design => "Design",
        StepName::Cut => "Cut",
    }
}

/// The findings as text that stands alone (SYS-30): the claim, the quoted text with where it is
/// from, the proposed fix. No link, no reference to another document.
pub fn render_findings(findings: &[Finding]) -> String {
    let mut out = String::new();
    for (i, f) in findings.iter().enumerate() {
        out.push_str(&format!(
            "{}. {}, in the output of {}: {}\n   Quoted from {}:\n",
            i + 1,
            kind_label(f.kind),
            step_label(f.step),
            f.claim.trim(),
            source_label(&f.quote)
        ));
        for l in lf(f.quote.text.trim()).lines() {
            out.push_str(&format!("   > {l}\n"));
        }
        out.push_str(&format!("   Proposed fix: {}\n\n", f.fix.trim()));
    }
    out.trim_end().to_owned() + "\n"
}

/// The new input of the step that reruns once with the findings (SYS-9).
pub fn findings_input(findings: &[Finding]) -> String {
    format!(
        "The Check step reviewed your result against the ADRs, the requirements, the code and the \
         upcoming work, and found these problems. Fix each one that is a real problem in your \
         output and say in your last message why you left any one as it is. Each finding quotes \
         its source.\n\n{}",
        render_findings(findings)
    )
}

/// What the T1 or T2 item says about the check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// Check did not produce a result, after one rerun.
    NotChecked(String),
    /// Check ran. `fixed` findings of the first round are gone after the revise round; `open`
    /// are the verified findings still there.
    Checked { fixed: usize, open: Vec<Finding> },
}

impl Note {
    pub fn open(&self) -> &[Finding] {
        match self {
            Note::NotChecked(_) => &[],
            Note::Checked { open, .. } => open,
        }
    }

    /// The first line of the item.
    pub fn first_line(&self) -> String {
        match self {
            Note::NotChecked(why) => format!("Not checked: {}", one_line(why)),
            Note::Checked { fixed, open } if open.is_empty() && *fixed == 0 => {
                "Checked: no findings".into()
            }
            Note::Checked { fixed, open } if open.is_empty() => {
                format!("Checked: {fixed} fixed in the revise round")
            }
            Note::Checked { fixed, open } if *fixed == 0 => {
                format!("Checked: {} still open, see below", open.len())
            }
            Note::Checked { fixed, open } => format!(
                "Checked: {fixed} fixed in the revise round, {} still open, see below",
                open.len()
            ),
        }
    }

    /// The findings section of the item; empty when none is open.
    pub fn section(&self) -> String {
        match self.open() {
            [] => String::new(),
            open => format!(
                "\nCheck found, not fixed:\n\n{}\n",
                render_findings(open).trim_end()
            ),
        }
    }
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The lines of `new` that `old` does not have, in order.
pub fn added_lines(old: &str, new: &str) -> String {
    let have: HashSet<&str> = old.lines().collect();
    new.lines()
        .filter(|l| !have.contains(l))
        .collect::<Vec<_>>()
        .join("\n")
}

/// One story of another feature, for the upcoming-work file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpStory {
    pub id: String,
    pub title: String,
    pub state: String,
    pub paths: Vec<String>,
}

/// One other feature that is not final, or planned with stories not done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpEntry {
    /// The feature's id: smaller is older.
    pub order: i64,
    pub number: i32,
    pub title: String,
    pub state: String,
    /// (kind, first, last) of the reserved ID blocks.
    pub blocks: Vec<(String, i32, i32)>,
    /// The files its pull request changes, when known.
    pub files: Vec<String>,
    pub stories: Vec<UpStory>,
}

fn render_entry(e: &UpEntry) -> String {
    let mut out = format!("## Feature #{}: {} ({})\n\n", e.number, e.title, e.state);
    if e.blocks.is_empty() {
        out.push_str("Reserved IDs: none yet\n");
    } else {
        let b: Vec<String> = e
            .blocks
            .iter()
            .map(|(k, a, z)| format!("{k}-{a} to {k}-{z}"))
            .collect();
        out.push_str(&format!("Reserved IDs: {}\n", b.join(", ")));
    }
    if e.files.is_empty() {
        out.push_str("Files its pull request changes: none known\n");
    } else {
        out.push_str("Files its pull request changes:\n");
        for f in &e.files {
            out.push_str(&format!("- {f}\n"));
        }
    }
    if !e.stories.is_empty() {
        out.push_str("Planned stories:\n");
        for s in &e.stories {
            out.push_str(&format!(
                "- {} \"{}\" ({}): {}\n",
                s.id,
                s.title,
                s.state,
                s.paths.join(", ")
            ));
        }
    }
    out
}

/// The upcoming-work file (ADR-0011, Decision 3), cut oldest feature first to fit `limit`
/// characters. Returns the text and the numbers of the features cut out; the text lists them.
pub fn render_upcoming(entries: &[UpEntry], limit: usize) -> (String, Vec<i32>) {
    let mut sorted: Vec<&UpEntry> = entries.iter().collect();
    sorted.sort_by_key(|e| e.order);
    let head = "# Upcoming work\n\nThe other features that are not final, and the stories still \
                to be built. Oldest feature first.\n\n";
    let build = |from: usize| {
        let mut s = String::from(head);
        if from > 0 {
            let cut: Vec<String> = sorted[..from]
                .iter()
                .map(|e| format!("#{}", e.number))
                .collect();
            s.push_str(&format!(
                "Cut for size, oldest first (not in this file): feature {}.\n\n",
                cut.join(", ")
            ));
        } else if sorted.is_empty() {
            s.push_str("No other feature is in flight.\n");
        }
        for e in &sorted[from..] {
            s.push_str(&render_entry(e));
            s.push('\n');
        }
        s
    };
    for from in 0..=sorted.len() {
        let text = build(from);
        if text.chars().count() <= limit || from == sorted.len() {
            let cut = sorted[..from].iter().map(|e| e.number).collect();
            let text = if text.chars().count() > limit {
                text.chars().take(limit).collect()
            } else {
                text
            };
            return (text, cut);
        }
    }
    unreachable!("the loop returns at from == len")
}

/// Which check: before T1 (Shape's draft) or before T2 (Design and Cut).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    T1,
    T2,
}

impl Stage {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Stage::T1 => "t1",
            Stage::T2 => "t2",
        }
    }
}

/// A row of `feature_checks`.
#[derive(Debug, Clone)]
pub struct Row {
    pub id: i64,
    pub head_sha: String,
    pub round: i32,
    pub verdict: String,
    pub findings: Vec<Finding>,
    pub open: Vec<Finding>,
    pub note: String,
}

type RawRow = (i64, String, i32, String, String, String, String);

fn row_of(r: RawRow) -> Result<Row> {
    Ok(Row {
        id: r.0,
        head_sha: r.1,
        round: r.2,
        verdict: r.3,
        findings: serde_json::from_str(&r.4).context("feature_checks.findings")?,
        open: serde_json::from_str(&r.5).context("feature_checks.open_findings")?,
        note: r.6,
    })
}

/// The checks of one feature and stage, oldest first.
pub async fn rows(pool: &PgPool, feature_id: i64, stage: &str) -> Result<Vec<Row>> {
    sqlx::query_as::<_, RawRow>(
        "select id, head_sha, round, verdict, findings::text, open_findings::text, note \
         from feature_checks where feature_id = $1 and stage = $2 order by id",
    )
    .bind(feature_id)
    .bind(stage)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(row_of)
    .collect()
}

/// Which round the next check at a new head is. A check of round 0 with open findings made the
/// feature rerun one step, so the check that follows is round 1; every other check starts a
/// round 0 (the first draft, or the draft after an owner's send-back). Only one revise round.
pub fn next_round(rows: &[Row]) -> i32 {
    match rows.last() {
        Some(r) if r.round == 0 && !r.open.is_empty() => 1,
        _ => 0,
    }
}

/// How many findings of the first round the revise round fixed, for the check `row`.
pub fn fixed_in_revise(rows: &[Row], row: &Row) -> usize {
    if row.round == 0 {
        return 0;
    }
    rows.iter()
        .rev()
        .find(|r| r.id < row.id)
        .map_or(0, |prev| prev.open.len().saturating_sub(row.open.len()))
}

/// The step the revise round reruns: the earliest step a finding names. T2 reruns Design or Cut:
/// a finding that names Shape is about text T1 already approved, so it reruns Design.
pub fn revise_step(stage_is_t2: bool, findings: &[Finding]) -> StepName {
    let earliest = findings
        .iter()
        .map(|f| f.step)
        .min()
        .unwrap_or(StepName::Shape);
    if stage_is_t2 && earliest == StepName::Shape {
        StepName::Design
    } else if stage_is_t2 {
        earliest
    } else {
        StepName::Shape
    }
}

fn prompt(
    f: &Feature,
    repo: &RepoRef,
    stage: Stage,
    issue_block: &str,
    reason: Option<&str>,
    previous: Option<&str>,
) -> String {
    let n = f.issue_number.to_string();
    let (stage_text, steps) = match stage {
        Stage::T1 => (
            "the intent that Shape drafted, before the owner reads it at T1",
            "`shape` (the intent and the requirements it adds)",
        ),
        Stage::T2 => (
            "the design and the story plan that Design and Cut added, before T2 is decided",
            "`design` (the arc42 sections and ADRs it adds) and `cut` (the story plan); \
             the intent was approved at T1, so give `shape` only for a problem you cannot \
             name to Design or Cut",
        ),
    };
    let vars = [
        ("issue", issue_block),
        ("n", n.as_str()),
        ("title", f.title.as_str()),
        ("default_branch", repo.default_branch.as_str()),
        ("stage", stage_text),
        ("steps", steps),
        ("reason", reason.unwrap_or("(none)")),
        (
            "previous_attempt",
            previous.unwrap_or("(none: the earlier attempt left no report)"),
        ),
    ];
    let mut p = playbook::render(
        playbook::section(CHECK, "prompt").expect("check playbook"),
        &vars,
    )
    .expect("check playbook renders");
    if reason.is_some() {
        p.push_str(
            &playbook::render(
                playbook::section(CHECK, "retry").expect("check playbook"),
                &vars,
            )
            .expect("check playbook renders"),
        );
    }
    p
}

/// What the gate decided.
pub(crate) enum Gate {
    /// Go on and raise T1 or decide T2, with this note.
    Done(Note),
    /// The feature went back to rerun a step with the findings; tick again.
    Revised,
}

impl FeatureLane {
    /// The upcoming work of `f`, from Postgres and the other pull requests' files.
    async fn upcoming_entries(&self, f: &Feature, repo: &RepoRef) -> Result<Vec<UpEntry>> {
        let others: Vec<(i64, i32, String, String, Option<i32>)> = sqlx::query_as(
            "select id, issue_number, title, state, pr_number from features \
             where repo_id = $1 and id <> $2 and state <> 'dropped' order by id",
        )
        .bind(f.repo_id)
        .bind(f.id)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::new();
        for (id, number, title, state, pr) in others {
            // ASSUMPTION: the docs name no story states (G3 decides them); a story that is
            // `done` or `merged` is built, any other is still to build.
            let stories: Vec<(String, String, String, Vec<String>)> = sqlx::query_as(
                "select story_id, title, state, paths from stories \
                 where feature_id = $1 and state not in ('done', 'merged') order by position",
            )
            .bind(id)
            .fetch_all(&self.pool)
            .await?;
            if state == "planned" && stories.is_empty() {
                continue;
            }
            let blocks: Vec<(String, i32, i32)> = sqlx::query_as(
                "select kind, first, first + count - 1 from feature_ids \
                 where feature_id = $1 order by kind",
            )
            .bind(id)
            .fetch_all(&self.pool)
            .await?;
            let files = match pr {
                Some(pr) if state != "planned" => self
                    .ports
                    .code
                    .pr_files(repo, pr)
                    .await
                    .unwrap_or_else(|e| {
                        eprintln!("b42: check: files of pull request {pr} not read: {e:#}");
                        Vec::new()
                    }),
                _ => Vec::new(),
            };
            out.push(UpEntry {
                order: id,
                number,
                title,
                state,
                blocks,
                files,
                stories: stories
                    .into_iter()
                    .map(|(id, title, state, paths)| UpStory {
                        id,
                        title,
                        state,
                        paths,
                    })
                    .collect(),
            });
        }
        Ok(out)
    }

    /// The context pack of a Check run and the upcoming-work text it holds. Priority: the issue,
    /// the changed files, the ADR index, the cited sections, the diff, the requirements files,
    /// and last the upcoming work, which is cut oldest feature first (ADR-0011).
    async fn check_pack(
        &self,
        f: &Feature,
        repo: &RepoRef,
        issue_block: &str,
    ) -> Result<(Vec<(String, String)>, String)> {
        let n = f.issue_number;
        let br = branch(n);
        let pr = f.pr_number.context("check without a pull request")?;
        let layout = Layout::default();
        let code = &self.ports.code;
        let main = repo.default_branch.as_str();
        let chars = |s: &str| s.chars().count();

        // ADRs of the default branch: the index, and the sections to cite.
        let adr_names: Vec<String> = code
            .list_dir(repo, main, &layout.adr_dir)
            .await?
            .into_iter()
            .filter(|a| a.ends_with(".md"))
            .collect();
        let mut docs = BTreeMap::new();
        let mut index = String::from("# ADRs of the default branch\n\nNumber, title, status.\n\n");
        for name in &adr_names {
            let path = format!("{}/{name}", layout.adr_dir);
            let Some(t) = code.read_file(repo, main, &path).await? else {
                continue;
            };
            let title = t
                .lines()
                .find_map(|l| l.strip_prefix("# "))
                .unwrap_or(name)
                .trim();
            let status = t
                .lines()
                .find_map(|l| l.trim().strip_prefix("- Status:"))
                .unwrap_or("unknown")
                .trim();
            index.push_str(&format!("- {title} ({status})\n"));
            docs.insert(path, t);
        }
        // The branch's own text: the requirement files and the ADRs it adds.
        let mut req_files = Vec::new();
        for (name, path) in [
            ("30-requirements-system.md", &layout.sys_file),
            ("31-requirements-stakeholder.md", &layout.str_file),
        ] {
            if let Some(t) = code.read_file(repo, &br, path).await? {
                docs.insert(path.clone(), t.clone());
                req_files.push((name.to_owned(), t));
            }
        }
        for name in code
            .list_dir(repo, &br, &layout.adr_dir)
            .await?
            .into_iter()
            .filter(|a| a.ends_with(".md") && !adr_names.contains(a))
        {
            let path = format!("{}/{name}", layout.adr_dir);
            if let Some(t) = code.read_file(repo, &br, &path).await? {
                docs.insert(path, t);
            }
        }

        let mut changed = code.pr_files(repo, pr).await?;
        changed.sort();
        let listing = format!(
            "The pull request #{pr} changes these files (against {main}):\n\n{}\n",
            changed
                .iter()
                .map(|p| format!("- {p}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
        let answers = self.answers_file(f).await?;
        let answered = answers.as_ref().map_or(0, |(_, t)| chars(t));
        let fixed = chars(&listing) + chars(&index) + answered;
        let intent = code.read_file(repo, &br, &feature_md(n)).await?;
        // Issue, intent and cited sections get at most half of what is left.
        let pack = build_pack(&Inputs {
            issue: issue_block,
            docs: &docs,
            layout,
            previous: intent.as_deref(),
            note: None,
            limit: DEFAULT_LIMIT.saturating_sub(fixed) / 2,
        });
        let mut files = pack.files();
        files.push(("05-pr-files.md".into(), listing));
        files.push(("06-adr-index.md".into(), index));
        files.extend(answers);
        let mut used = chars(&files.iter().map(|(_, t)| t.as_str()).collect::<String>());
        let mut left_out: Vec<String> = Vec::new();

        // What the pull request changes: the text of a new file, the added lines of a changed one.
        for path in changed.iter().take(MAX_DIFF_FILES) {
            let new = code.read_file(repo, &br, path).await.unwrap_or(None);
            let old = code.read_file(repo, main, path).await.unwrap_or(None);
            let text = match (old, new) {
                (_, None) => format!("{path}: deleted or not text.\n"),
                (None, Some(t)) => format!("{path}: new file.\n\n{t}"),
                (Some(o), Some(t)) => {
                    format!(
                        "{path}: changed; the lines it adds.\n\n{}\n",
                        added_lines(&o, &t)
                    )
                }
            };
            let name = format!("21-pr-{}", path.replace('/', "_"));
            if used + chars(&text) <= DEFAULT_LIMIT {
                used += chars(&text);
                files.push((name, text));
            } else {
                left_out.push(name);
            }
        }
        left_out.extend(
            changed
                .iter()
                .skip(MAX_DIFF_FILES)
                .map(|p| format!("21-pr-{}", p.replace('/', "_"))),
        );

        // The upcoming work is cut before the requirement files are: they are whole files of
        // what the feature must not contradict, the upcoming work a convenience for the clone.
        let entries = self.upcoming_entries(f, repo).await?;
        let reqs: usize = req_files.iter().map(|(_, t)| chars(t)).sum();
        let room = DEFAULT_LIMIT.saturating_sub(used);
        let reqs_fit = reqs <= room;
        let upcoming_room = if reqs_fit { room - reqs } else { room };
        if reqs_fit {
            files.extend(req_files);
        } else {
            left_out.extend(req_files.into_iter().map(|(name, _)| name));
        }
        let (upcoming, cut) = render_upcoming(&entries, upcoming_room);
        files.push(("40-upcoming-work.md".into(), upcoming.clone()));
        if !left_out.is_empty() {
            files.push((
                "90-left-out.md".into(),
                format!(
                    "Left out of /context for size (read them in the clone): {}\n",
                    left_out.join(", ")
                ),
            ));
        }
        files.sort_by(|a, b| a.0.cmp(&b.0));
        eprintln!(
            "b42: feature {} (#{n}) check: {} files, {} chars; left out: {}; upcoming cut: {:?}",
            f.id,
            files.len(),
            files.iter().map(|(_, t)| chars(t)).sum::<usize>(),
            if left_out.is_empty() {
                "nothing".to_owned()
            } else {
                left_out.join(", ")
            },
            cut
        );
        Ok((files, upcoming))
    }

    /// Run Check once for this head, rerun it once when it fails, and keep the result (or the
    /// reason it failed). Never an `Err` for a failed run: the owner is not blocked by the
    /// reviewer (ADR-0011, Decision 7).
    async fn run_check(
        &self,
        f: &Feature,
        repo: &RepoRef,
        stage: Stage,
        head: &str,
        round: i32,
    ) -> Result<()> {
        let n = f.issue_number;
        let issue_block = format!("Feature #{n}: {}\n\n{}", f.title, f.body.trim());
        let (pack, upcoming) = self.check_pack(f, repo, &issue_block).await?;
        let mut reason: Option<String> = None;
        let mut previous: Option<String> = None;
        let mut report: Option<Report> = None;
        for _ in 0..2 {
            b42_store::unsaved::mark(&self.pool).await?;
            let res = self
                .ports
                .runner
                .run(&StepRequest {
                    repo: repo.clone(),
                    step: Step::Check,
                    bug_id: f.id,
                    story_id: None,
                    prompt: prompt(
                        f,
                        repo,
                        stage,
                        &issue_block,
                        reason.as_deref(),
                        previous.as_deref(),
                    ),
                    context_pack: pack.clone(),
                    base_branch: branch(n),
                    // The default branch as `origin/<default>`, for the diff the playbook asks for.
                    merge_branch: Some(repo.default_branch.clone()),
                    // Check makes no commit (ADR-0011): it has no handoff file (SYS-32).
                    handoff: None,
                })
                .await;
            let res = match res {
                Ok(r) => r,
                // SYS-38: not a failed Check; the feature stays as it is for the next pass.
                Err(e) if e.downcast_ref::<b42_bug::ports::PlanWindowHeld>().is_some() => {
                    return Err(e);
                }
                Err(e) => {
                    reason = Some(format!("the Check run could not be run: {e:#}"));
                    continue;
                }
            };
            if let StepStatus::Failed {
                reason: why,
                detail,
            } = res.status
            {
                let title = match why {
                    FailReason::Budget => "the Check step was over budget",
                    FailReason::Timeout => "the Check step timed out",
                    FailReason::SameInput => "the Check step was refused: same input",
                    FailReason::AgentError => "the Check step failed",
                };
                reason = Some(format!("{title}: {detail}"));
                continue;
            }
            let file = b42_confined::read_to_string(&res.repo_dir, REPORT_PATH).ok();
            previous = file.clone();
            match check_run(&res.commits, file) {
                Ok(r) => {
                    report = Some(r);
                    break;
                }
                Err(m) => reason = Some(m),
            }
        }

        let (verdict, findings, open, note) = match report {
            None => (
                "failed",
                Vec::new(),
                Vec::new(),
                reason.unwrap_or_else(|| "the Check step left no report".into()),
            ),
            Some(r) => {
                let wanted = quoted_files(&r.findings);
                let mut texts: BTreeMap<TextKey, Option<String>> = BTreeMap::new();
                for key in wanted {
                    let text = match key.0 {
                        Source::Upcoming => Some(upcoming.clone()),
                        Source::Branch => {
                            self.ports.code.read_file(repo, &branch(n), &key.1).await?
                        }
                        Source::Main => {
                            self.ports
                                .code
                                .read_file(repo, &repo.default_branch, &key.1)
                                .await?
                        }
                    };
                    texts.insert(key, text);
                }
                let v = verify(r.findings, &texts);
                for d in &v.dropped {
                    eprintln!(
                        "b42: feature {} (#{n}) check: dropped a finding, its quote is not found in {}: {}",
                        f.id,
                        source_label(&d.quote),
                        one_line(&d.claim)
                    );
                }
                let open = if r.verdict == Verdict::Revise {
                    v.kept.clone()
                } else {
                    Vec::new()
                };
                let verdict = if r.verdict == Verdict::Revise {
                    "revise"
                } else {
                    "pass"
                };
                (verdict, v.kept, open, String::new())
            }
        };
        let run_id: Option<i64> = sqlx::query_scalar(
            "select max(id) from step_runs where feature_id = $1 and step = 'check'",
        )
        .bind(f.id)
        .fetch_one(&self.pool)
        .await?;
        // Persist at once; the key makes a second insert for the same head and round a no-op.
        sqlx::query(
            "insert into feature_checks \
             (feature_id, stage, head_sha, round, verdict, findings, open_findings, note, run_id) \
             values ($1, $2, $3, $4, $5, $6::jsonb, $7::jsonb, $8, $9) \
             on conflict (feature_id, stage, head_sha, round) do nothing",
        )
        .bind(f.id)
        .bind(stage.as_str())
        .bind(head)
        .bind(round)
        .bind(verdict)
        .bind(serde_json::to_string(&findings)?)
        .bind(serde_json::to_string(&open)?)
        .bind(note)
        .bind(run_id)
        .execute(&self.pool)
        .await
        .context("cannot save the check")?;
        Ok(())
    }

    /// SYS-31: before T1 is raised or T2 is decided, make sure the pull request's head has been
    /// checked, and what follows from it. A check that finds verified findings in round 0 sends
    /// the feature back once to the step they name; in round 1 the open findings go to the item.
    pub(crate) async fn gate(&self, f: &mut Feature, repo: &RepoRef, stage: Stage) -> Result<Gate> {
        let pr = f.pr_number.context("check without a pull request")?;
        let head = self.ports.code.pr_head_sha(repo, pr).await?;
        let mut all = rows(&self.pool, f.id, stage.as_str()).await?;
        if !all.iter().any(|r| r.head_sha == head) {
            let round = next_round(&all);
            self.run_check(f, repo, stage, &head, round).await?;
            all = rows(&self.pool, f.id, stage.as_str()).await?;
        }
        let row = all
            .iter()
            .filter(|r| r.head_sha == head)
            .max_by_key(|r| r.round)
            .cloned()
            .context("the check was not saved")?;
        if row.verdict == "failed" {
            return Ok(Gate::Done(Note::NotChecked(row.note)));
        }
        if row.open.is_empty() || row.round > 0 {
            let fixed = fixed_in_revise(&all, &row);
            return Ok(Gate::Done(Note::Checked {
                fixed,
                open: row.open,
            }));
        }
        // Round 0 with verified findings: one revise round, at the earliest step they name.
        let step = revise_step(stage == Stage::T2, &row.open);
        f.input = Some(findings_input(&row.open));
        f.retries = 0;
        f.transition(match step {
            StepName::Shape => State::Idea,
            StepName::Design => State::IntentOk,
            StepName::Cut => State::Designed,
        })?;
        Ok(Gate::Revised)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use b42_bug::fakes::commit;

    fn finding(step: StepName, claim: &str, source: Source, path: &str, text: &str) -> Finding {
        Finding {
            step,
            kind: FindingKind::Adr,
            claim: claim.into(),
            fix: "Change it.".into(),
            quote: Quote {
                source,
                path: path.into(),
                text: text.into(),
            },
        }
    }

    const REPORT: &str = r#"{"verdict":"revise","findings":[{"step":"design","kind":"adr",
        "claim":"c","fix":"f","quote":{"ref":"main","path":"docs/a.md","text":"t"}}]}"#;

    #[test]
    fn sys31_a_report_in_the_pinned_shape_is_parsed() {
        let r = parse_report(REPORT).unwrap();
        assert_eq!(r.verdict, Verdict::Revise);
        assert_eq!(r.findings.len(), 1);
        assert_eq!(r.findings[0].step, StepName::Design);
        assert_eq!(r.findings[0].quote.source, Source::Main);
        let pass = parse_report(r#"{"verdict":"pass"}"#).unwrap();
        assert_eq!((pass.verdict, pass.findings.len()), (Verdict::Pass, 0));
        // A fenced report is still one.
        assert!(parse_report(&format!("```json\n{REPORT}\n```")).is_ok());
    }

    #[test]
    fn sys31_a_report_with_an_unknown_kind_or_ref_or_no_json_is_rejected() {
        assert!(parse_report("not json").is_err());
        assert!(parse_report(&REPORT.replace("\"adr\"", "\"style\"")).is_err());
        assert!(parse_report(&REPORT.replace("\"main\"", "\"elsewhere\"")).is_err());
        assert!(parse_report(&REPORT.replace("\"design\"", "\"fix\"")).is_err());
        assert!(parse_report(r#"{"findings":[]}"#).is_err());
    }

    #[test]
    fn sys31_a_check_run_with_a_commit_or_without_a_report_is_rejected() {
        let ok = check_run(&[], Some(REPORT.into()));
        assert!(ok.is_ok());
        let c = vec![commit("Check", &[(".b42/check.json", &["{}"])])];
        let e = check_run(&c, Some(REPORT.into())).unwrap_err();
        assert!(e.contains("made 1 commit"), "{e}");
        let e = check_run(&[], None).unwrap_err();
        assert!(e.contains("missing"), "{e}");
    }

    fn texts(items: &[(Source, &str, &str)]) -> BTreeMap<TextKey, Option<String>> {
        items
            .iter()
            .map(|(s, p, t)| {
                let key = text_key(&Quote {
                    source: *s,
                    path: (*p).into(),
                    text: String::new(),
                });
                (key, Some((*t).to_owned()))
            })
            .collect()
    }

    #[test]
    fn sys31_a_finding_is_kept_only_when_its_quote_is_found_verbatim() {
        let t = texts(&[
            (
                Source::Main,
                "docs/a.md",
                "# A\n\nThe daemon never merges.\nOther line.\n",
            ),
            (Source::Branch, "docs/b.md", "Line one\r\nLine two\r\n"),
            (Source::Upcoming, "", "## Feature #4: x\nFiles: src/a.rs\n"),
        ]);
        let found = finding(
            StepName::Shape,
            "a",
            Source::Main,
            "docs/a.md",
            "The daemon never merges.",
        );
        let multi = finding(
            StepName::Shape,
            "b",
            Source::Branch,
            "docs/b.md",
            "Line one\nLine two",
        );
        let upcoming = finding(
            StepName::Cut,
            "c",
            Source::Upcoming,
            "ignored.md",
            "Files: src/a.rs",
        );
        let reworded = finding(
            StepName::Shape,
            "d",
            Source::Main,
            "docs/a.md",
            "The daemon never merges anything.",
        );
        let wrong_ref = finding(
            StepName::Shape,
            "e",
            Source::Branch,
            "docs/a.md",
            "The daemon never merges.",
        );
        let no_file = finding(StepName::Shape, "f", Source::Main, "docs/zzz.md", "x");
        let empty = finding(StepName::Shape, "g", Source::Main, "docs/a.md", "  ");
        let v = verify(
            vec![
                found.clone(),
                multi.clone(),
                upcoming.clone(),
                reworded,
                wrong_ref,
                no_file,
                empty,
            ],
            &t,
        );
        assert_eq!(v.kept, vec![found, multi, upcoming]);
        assert_eq!(v.dropped.len(), 4);
    }

    #[test]
    fn sys30_findings_render_as_self_contained_text_with_quote_and_fix() {
        let f = finding(
            StepName::Design,
            "Contradicts the merge rule.",
            Source::Main,
            "docs/arc42/09-decisions/ADR-0003-x.md",
            "Nothing merges alone.\nNot even on green.",
        );
        let text = render_findings(&[f]);
        assert!(text.contains("1. conflicts with an ADR or arc42, in the output of Design: Contradicts the merge rule."));
        assert!(
            text.contains(
                "Quoted from docs/arc42/09-decisions/ADR-0003-x.md on the default branch:"
            )
        );
        assert!(text.contains("   > Nothing merges alone.\n   > Not even on green."));
        assert!(text.contains("Proposed fix: Change it."));
        assert!(!text.contains("http"));
    }

    #[test]
    fn sys31_the_first_line_says_what_the_check_did() {
        let open = vec![finding(StepName::Shape, "c", Source::Main, "p", "t")];
        assert_eq!(
            Note::Checked {
                fixed: 0,
                open: vec![]
            }
            .first_line(),
            "Checked: no findings"
        );
        assert_eq!(
            Note::Checked {
                fixed: 2,
                open: vec![]
            }
            .first_line(),
            "Checked: 2 fixed in the revise round"
        );
        assert!(
            Note::Checked {
                fixed: 1,
                open: open.clone()
            }
            .first_line()
            .contains("1 fixed in the revise round, 1 still open")
        );
        assert_eq!(
            Note::NotChecked("over\nbudget".into()).first_line(),
            "Not checked: over budget"
        );
        assert!(
            Note::Checked { fixed: 0, open }
                .section()
                .starts_with("\nCheck found, not fixed:")
        );
        assert_eq!(Note::NotChecked("x".into()).section(), "");
    }

    fn entry(order: i64, number: i32, files: usize) -> UpEntry {
        UpEntry {
            order,
            number,
            title: format!("Feature {number}"),
            state: "shaped".into(),
            blocks: vec![("SYS".into(), 40, 49)],
            files: (0..files).map(|i| format!("src/file{i}.rs")).collect(),
            stories: vec![UpStory {
                id: "s1".into(),
                title: "First".into(),
                state: "waiting".into(),
                paths: vec!["src/x/**".into()],
            }],
        }
    }

    #[test]
    fn sys31_the_upcoming_work_lists_features_ids_files_and_stories() {
        let (text, cut) = render_upcoming(&[entry(2, 5, 2)], 10_000);
        assert!(cut.is_empty());
        assert!(text.contains("## Feature #5: Feature 5 (shaped)"));
        assert!(text.contains("Reserved IDs: SYS-40 to SYS-49"));
        assert!(text.contains("- src/file1.rs"));
        assert!(text.contains("- s1 \"First\" (waiting): src/x/**"));
        assert!(
            render_upcoming(&[], 1000)
                .0
                .contains("No other feature is in flight")
        );
    }

    #[test]
    fn sys25_the_upcoming_work_is_cut_oldest_feature_first_and_lists_the_cut() {
        let es = [entry(3, 30, 20), entry(1, 10, 20), entry(2, 20, 20)];
        let full = render_upcoming(&es, usize::MAX).0;
        let one = render_entry(&es[0]).chars().count();
        // Room for the head, the cut line and two entries, not three.
        let (text, cut) = render_upcoming(&es, full.chars().count() - one + 100);
        assert_eq!(cut, vec![10]);
        assert!(text.contains("Cut for size, oldest first (not in this file): feature #10."));
        assert!(!text.contains("## Feature #10"));
        assert!(text.contains("## Feature #20") && text.contains("## Feature #30"));
        assert!(text.chars().count() <= full.chars().count() - one + 100);
        // Nothing fits: every feature is listed as cut, the text stays within the limit.
        let (text, cut) = render_upcoming(&es, 200);
        assert_eq!(cut, vec![10, 20, 30]);
        assert!(text.chars().count() <= 200);
    }

    #[test]
    fn sys31_added_lines_are_the_lines_the_old_text_lacks() {
        assert_eq!(added_lines("a\nb\n", "a\nx\nb\ny\n"), "x\ny");
        assert_eq!(added_lines("", "a\nb"), "a\nb");
    }

    fn row(id: i64, round: i32, open: usize) -> Row {
        Row {
            id,
            head_sha: format!("h{id}"),
            round,
            verdict: "revise".into(),
            findings: vec![],
            open: (0..open)
                .map(|_| finding(StepName::Shape, "c", Source::Main, "p", "t"))
                .collect(),
            note: String::new(),
        }
    }

    #[test]
    fn sys31_only_one_revise_round_follows_a_round_zero_with_findings() {
        assert_eq!(next_round(&[]), 0);
        assert_eq!(next_round(&[row(1, 0, 2)]), 1);
        // No open finding, a failed check or a round 1 starts the next draft at round 0.
        assert_eq!(next_round(&[row(1, 0, 0)]), 0);
        assert_eq!(next_round(&[row(1, 0, 2), row(2, 1, 1)]), 0);
        assert_eq!(
            fixed_in_revise(&[row(1, 0, 3), row(2, 1, 1)], &row(2, 1, 1)),
            2
        );
        assert_eq!(fixed_in_revise(&[row(1, 0, 3)], &row(1, 0, 3)), 0);
    }

    #[test]
    fn sys31_the_revise_round_reruns_the_earliest_step_a_finding_names() {
        let f = |s| finding(s, "c", Source::Main, "p", "t");
        assert_eq!(revise_step(false, &[f(StepName::Cut)]), StepName::Shape);
        assert_eq!(
            revise_step(true, &[f(StepName::Cut), f(StepName::Design)]),
            StepName::Design
        );
        assert_eq!(revise_step(true, &[f(StepName::Cut)]), StepName::Cut);
        assert_eq!(revise_step(true, &[f(StepName::Shape)]), StepName::Design);
    }

    #[test]
    fn sys31_the_check_playbook_renders_with_no_placeholder_left() {
        for s in ["prompt", "retry"] {
            let out = playbook::render(
                playbook::section(CHECK, s).unwrap(),
                &[
                    ("issue", "Feature #1: t"),
                    ("n", "1"),
                    ("title", "t"),
                    ("default_branch", "main"),
                    ("stage", "the intent"),
                    ("steps", "`shape`"),
                    ("reason", "bad json"),
                    ("previous_attempt", "old"),
                ],
            )
            .unwrap();
            assert!(!out.contains("{n}") && !out.contains("{stage}"), "{out}");
        }
        // The shape the playbook pins is the shape the parser reads.
        let p = playbook::section(CHECK, "prompt").unwrap();
        assert!(p.contains("\"verdict\"") && p.contains("\"ref\"") && p.contains(REPORT_PATH));
        // A story spec that pins interim behaviour is an `upcoming` finding on `cut`.
        assert!(
            p.contains("pinning behaviour a later story of the same plan changes"),
            "{p}"
        );
    }
}
