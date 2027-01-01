//! The Shape step of a feature and the T1 intent (SYS-17 to SYS-20, SYS-25,
//! SYS-26). A tick does at most one unit of work for one feature, writes the
//! result to `features`, and never blocks on an external wait: the owner's
//! answer is a poll.
//!
//! It follows the bug lane (`b42_bug::Lane`): the same runner, code host and
//! forge ports, the same one-rerun-then-exception rule, the same "a retry
//! needs new input" (SYS-9).

use crate::check::{Gate, Stage};
use crate::ids::{self, Block};
use crate::ports::{DesignHost, FeatureInbox, read_answer};
use crate::state::State;
use crate::store::{self, Feature};
use anyhow::{Context, Result, bail};
use b42_bug::handoff::{self, Work};
use b42_bug::playbook;
use b42_bug::ports::{
    CodeHost, CommitInfo, FailReason, IssueForge, Queue, RepoRef, Step, StepRequest, StepRunner,
    StepStatus,
};
use b42_pack::{DEFAULT_LIMIT, Id, Inputs, Kind, Layout, build_pack};
use sqlx::PgPool;
use std::collections::BTreeMap;
use std::sync::Arc;

pub const SHAPE: &str = include_str!("../../../playbooks/shape.md");

pub const APPROVE: &str = "approve";
pub const SEND_BACK: &str = "send back";
pub const DROP: &str = "drop";
pub const RETRY: &str = "retry";

/// The ports of the feature lane.
#[derive(Clone)]
pub struct Ports {
    pub forge: Arc<dyn IssueForge>,
    pub code: Arc<dyn CodeHost>,
    pub runner: Arc<dyn StepRunner>,
    pub inbox: Arc<dyn FeatureInbox>,
    pub host: Arc<dyn DesignHost>,
    /// The merge queue the design pull request goes into (SYS-24).
    pub queue: Arc<dyn Queue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The owner has not answered yet.
    Waiting,
    /// The feature moved or did work; tick again.
    Advanced,
    /// Nothing more happens: `planned` and `dropped`.
    Stopped,
}

pub struct FeatureLane {
    pub(crate) pool: PgPool,
    pub(crate) ports: Ports,
}

impl Ports {
    /// The part of these ports the story lane uses (B2): code host, runner and Inbox.
    pub fn story_ports(&self) -> crate::story::Ports {
        crate::story::Ports {
            code: self.code.clone(),
            runner: self.runner.clone(),
            queue: self.queue.clone(),
            host: self.host.clone(),
            inbox: self.inbox.clone(),
        }
    }
}

impl FeatureLane {
    /// The lane with what it needs to carry out an undo (ADR-0034).
    pub fn with_undo(self, undo: Arc<dyn crate::ports::UndoHost>) -> FeatureLane {
        todo!()
    }
}

impl FeatureLane {
    pub fn ports(&self) -> &Ports {
        &self.ports
    }
}

pub(crate) fn branch(issue: i32) -> String {
    format!("feature/{issue}")
}

pub(crate) fn feature_md(issue: i32) -> String {
    format!("docs/features/{issue}/feature.md")
}

/// SYS-17: the paths Shape may touch.
pub(crate) fn allowed_path(issue: i32, path: &str) -> bool {
    if path.split('/').any(|p| p == "..") {
        return false;
    }
    path.starts_with(&format!("docs/features/{issue}/"))
        || path == "docs/requirements/stakeholder.md"
        || path == "docs/requirements/system.md"
}

/// Does the line open a scenario step `word` (Given, When, Then)? Bullets,
/// numbers and bold marks in front are skipped.
fn starts_step(line: &str, word: &str) -> bool {
    let t = line
        .trim_start_matches(|c: char| c.is_whitespace() || "-*>_#".contains(c))
        .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ')')
        .trim_start_matches(|c: char| c.is_whitespace() || "*_".contains(c));
    let Some(head) = t.get(..word.len()) else {
        return false;
    };
    head.eq_ignore_ascii_case(word)
        && !t[word.len()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric())
}

/// SYS-18: the `## Acceptance demo` section of `text` has a Given, a When and
/// a Then.
pub fn check_demo(text: &str) -> Result<(), String> {
    let mut in_demo = false;
    let mut found = false;
    let (mut given, mut when, mut then) = (false, false, false);
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("## ") || t == "##" {
            in_demo = t[2..].trim().eq_ignore_ascii_case("acceptance demo");
            found |= in_demo;
            continue;
        }
        if in_demo {
            given |= starts_step(t, "given");
            when |= starts_step(t, "when");
            then |= starts_step(t, "then");
        }
    }
    if !found {
        return Err("feature.md has no `## Acceptance demo` section.".into());
    }
    let missing: Vec<&str> = [("Given", given), ("When", when), ("Then", then)]
        .into_iter()
        .filter(|(_, ok)| !ok)
        .map(|(w, _)| w)
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "The Acceptance demo has no scenario in Given/When/Then form: missing {}. \
             Write at least one scenario with a Given, a When and a Then line.",
            missing.join(", ")
        ))
    }
}

/// SYS-57: feature.md has a `Serves: StR-1, StR-2` line, and each StR it names is a heading of
/// `stakeholder`, the branch's stakeholder.md (new or reused).
pub fn check_serves(text: &str, stakeholder: &str) -> Result<(), String> {
    const FORM: &str = "one line `Serves: StR-1, StR-2` naming the stakeholder requirements \
                        the feature serves, new or reused";
    let mut lines = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix("Serves:"));
    let (Some(list), None) = (lines.next(), lines.next()) else {
        return Err(format!("feature.md needs exactly {FORM}."));
    };
    let ids: Option<Vec<u32>> = list
        .split(',')
        .map(|t| {
            Id::parse(t.trim())
                .filter(|id| id.kind == Kind::Str)
                .map(|id| id.n)
        })
        .collect();
    let Some(ids) = ids else {
        return Err(format!(
            "The line `Serves:{list}` of feature.md is not well formed: it needs {FORM}."
        ));
    };
    let have = ids::headings(stakeholder, Kind::Str);
    let missing: Vec<String> = ids
        .iter()
        .filter(|n| !have.contains(n))
        .map(|n| format!("StR-{n}"))
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "The `Serves:` line of feature.md names {}, which docs/requirements/stakeholder.md \
             does not have.",
            missing.join(", ")
        ))
    }
}

/// Check what Shape committed (SYS-17, SYS-18, SYS-57). `file` is the text of
/// feature.md as the clone holds it, when it can be read; else the lines the
/// commits added stand in. `stakeholder` is the branch's stakeholder.md.
/// `str_block` and `sys_block` are the feature's reserved StR and SYS ranges:
/// no heading may lie outside them.
pub fn check_shape(
    issue: i32,
    commits: &[CommitInfo],
    file: Option<String>,
    stakeholder: &str,
    str_block: Block,
    sys_block: Block,
) -> Result<(), String> {
    if commits.is_empty() {
        return Err("Shape left no commit.".into());
    }
    let outside: Vec<&str> = commits
        .iter()
        .flat_map(|c| c.files.iter())
        .map(String::as_str)
        .filter(|f| !allowed_path(issue, f))
        .collect();
    if !outside.is_empty() {
        return Err(format!(
            "The commit touches files Shape may not touch: {}. Only docs/features/{issue}/, \
             docs/requirements/stakeholder.md and docs/requirements/system.md are allowed.",
            outside.join(", ")
        ));
    }
    ids::check_ranges(commits, str_block, sys_block)?;
    let path = feature_md(issue);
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
    check_demo(&text)?;
    check_serves(&text, stakeholder)
}

/// What the Shape step wrote, for the T1 item: the whole feature.md and the StR and SYS
/// entries of the feature's blocks. The files are read from the clone; where they cannot
/// be read, the lines the commits added stand in.
fn intent_text(
    dir: &std::path::Path,
    commits: &[CommitInfo],
    issue: i32,
    file: Option<String>,
    (str_block, sys_block): (Block, Block),
) -> String {
    let added = |path: &str| {
        commits
            .iter()
            .filter_map(|c| c.added.get(path))
            .flatten()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    };
    let layout = Layout::default();
    let doc = file.unwrap_or_else(|| added(&feature_md(issue)));
    let mut out = format!("The intent the Shape step wrote:\n\n{}\n", doc.trim());
    for (title, path, kind, block) in [
        (
            "New stakeholder requirements",
            &layout.str_file,
            Kind::Str,
            str_block,
        ),
        (
            "New system requirements",
            &layout.sys_file,
            Kind::Sys,
            sys_block,
        ),
    ] {
        let text = b42_confined::read_to_string(dir, path).unwrap_or_else(|_| added(path));
        let sections = ids::sections_in(&text, kind, block);
        if !sections.is_empty() {
            out.push_str(&format!("\n{title}:\n\n{}\n", sections.join("\n\n")));
        }
    }
    out
}

/// Prompt of the Shape step: the `prompt` section, plus `retry` on a rerun.
fn prompt(
    f: &Feature,
    issue_block: &str,
    previous: Option<&str>,
    (str_block, sys_block): (Block, Block),
    handoff: &str,
) -> String {
    let n = f.issue_number.to_string();
    let rerun = previous.is_some() || f.input.is_some();
    let (str_from, str_to) = (str_block.first.to_string(), str_block.last().to_string());
    let (sys_from, sys_to) = (sys_block.first.to_string(), sys_block.last().to_string());
    let vars = [
        ("str_from", str_from.as_str()),
        ("str_to", str_to.as_str()),
        ("sys_from", sys_from.as_str()),
        ("sys_to", sys_to.as_str()),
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
        playbook::section(SHAPE, "prompt").expect("shape playbook"),
        &vars,
    )
    .expect("shape playbook renders");
    if rerun {
        p.push_str(
            &playbook::render(
                playbook::section(SHAPE, "retry").expect("shape playbook"),
                &vars,
            )
            .expect("shape playbook renders"),
        );
    }
    p
}

impl FeatureLane {
    pub fn new(pool: PgPool, ports: Ports) -> FeatureLane {
        FeatureLane { pool, ports }
    }

    pub(crate) async fn repo(&self, id: i64) -> Result<RepoRef> {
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

    /// Do the next unit of work for one feature.
    pub async fn tick(&self, feature_id: i64) -> Result<Outcome> {
        b42_store::unsaved::until_saved(self.tick_marked(feature_id)).await
    }

    async fn tick_marked(&self, feature_id: i64) -> Result<Outcome> {
        let mut f = store::get(&self.pool, feature_id)
            .await?
            .with_context(|| format!("no feature {feature_id}"))?;
        let repo = self.repo(f.repo_id).await?;
        let out = match f.state()? {
            State::Idea => self.shape(&mut f, &repo).await?,
            State::Shaped => self.intent(&mut f, &repo).await?,
            State::IntentOk => self.design(&mut f, &repo).await?,
            State::Designed => self.cut(&mut f, &repo).await?,
            State::Cut => self.t2(&mut f, &repo).await?,
            State::CutOk => self.merge_plan(&mut f, &repo).await?,
            State::Exception => self.exception(&mut f, &repo).await?,
            // `planned` on belongs to the scheduler, which runs at the same time: write nothing,
            // or this copy could undo its change. `dropped` is final.
            _ => return Ok(Outcome::Stopped),
        };
        store::save(&self.pool, &f).await?;
        Ok(out)
    }

    pub(crate) fn subject(f: &Feature) -> String {
        format!("feature #{}", f.issue_number)
    }

    /// Stop the feature and raise an Inbox exception. `retry` goes back to
    /// `idea` with `text` as the next run's new input.
    pub(crate) async fn raise(
        &self,
        f: &mut Feature,
        step: &str,
        title: &str,
        text: String,
    ) -> Result<Outcome> {
        let n = f.issue_number;
        let rerun = if f.retries > 0 {
            " after one automatic rerun"
        } else {
            ""
        };
        let body = format!(
            "Feature F{n} \"{}\" stopped.\n\n\
             What happened: {title}.\n\n\
             What was tried: {step} ran{rerun}. The error text:\n\n{text}\n\n\
             What each option does:\n\
             - {RETRY}: run {step} again with the error text above (and your note) as new input\n\
             - {DROP}: the feature is dropped\n",
            f.title
        );
        let id = self
            .ports
            .inbox
            .raise(
                "exception",
                &Self::subject(f),
                &format!("F{n}: {title}"),
                &body,
                &[RETRY, DROP],
            )
            .await?;
        f.inbox_item_id = Some(id);
        f.detail = text;
        f.transition(State::Exception)?;
        Ok(Outcome::Advanced)
    }

    /// One automatic rerun with `text` as new input, then an exception
    /// (SYS-9, SYS-18).
    pub(crate) async fn retry_or_raise(
        &self,
        f: &mut Feature,
        step: &str,
        title: &str,
        text: String,
    ) -> Result<Outcome> {
        if f.retries < 1 {
            f.retries += 1;
            // Keep the owner's note of a send-back: the rerun still needs it.
            let rejected = format!("Your previous attempt was rejected:\n{text}");
            f.input = Some(match f.input.take() {
                Some(prior) => format!("{prior}\n\n{rejected}"),
                None => rejected,
            });
            Ok(Outcome::Advanced)
        } else {
            self.raise(f, step, title, text).await
        }
    }

    // idea: run Shape, check the commit, push, open the design pull request.
    async fn shape(&self, f: &mut Feature, repo: &RepoRef) -> Result<Outcome> {
        let n = f.issue_number;
        let br = branch(n);
        if self.held(f, repo).await? {
            return Ok(Outcome::Waiting);
        }
        // The StR and SYS numbers of this feature, reserved once.
        let blocks = self.shape_blocks(f, repo).await?;
        // A pull request means the branch exists: a send-back or an exception
        // retry. Shape builds on it and adds a commit.
        let on_branch = f.pr_number.is_some();
        let base = if on_branch {
            br.clone()
        } else {
            repo.default_branch.clone()
        };

        let layout = Layout::default();
        let mut docs = BTreeMap::new();
        for path in [&layout.sys_file, &layout.str_file] {
            if let Some(t) = self.ports.code.read_file(repo, &base, path).await? {
                docs.insert(path.clone(), t);
            }
        }
        let previous = if on_branch {
            self.ports.code.read_file(repo, &br, &feature_md(n)).await?
        } else {
            None
        };
        let issue_block = format!("Feature #{n}: {}\n\n{}", f.title, f.body.trim());
        let layout_str = layout.str_file.clone();
        let pack = build_pack(&Inputs {
            issue: &issue_block,
            docs: &docs,
            layout,
            previous: previous.as_deref(),
            note: f.input.as_deref(),
            limit: DEFAULT_LIMIT,
        });
        eprintln!("b42: feature {} (#{n}) shape: {}", f.id, pack.listing());
        let hpath = handoff::path(Work::Feature, n, Step::Shape).expect("shape has a handoff");

        b42_store::unsaved::mark(&self.pool).await?;
        let res = self
            .ports
            .runner
            .run(&StepRequest {
                repo: repo.clone(),
                step: Step::Shape,
                bug_id: f.id,
                story_id: None,
                prompt: prompt(f, &issue_block, previous.as_deref(), blocks, &hpath),
                context_pack: pack.files(),
                base_branch: base,
                merge_branch: None,
                handoff: Some(hpath.clone()),
            })
            .await?;
        if let StepStatus::Failed { reason, detail } = res.status {
            let title = match reason {
                FailReason::Budget => "Shape step over budget",
                FailReason::Timeout => "Shape step timed out",
                FailReason::SameInput => "Shape step refused: same input",
                FailReason::AgentError => "Shape step failed",
            };
            return match reason {
                FailReason::AgentError => self.retry_or_raise(f, "Shape", title, detail).await,
                _ => self.raise(f, "Shape", title, detail).await,
            };
        }
        let file = b42_confined::read_to_string(&res.repo_dir, feature_md(n)).ok();
        // The handoff is the step's own output (SYS-32), not part of what Shape may touch.
        let commits = handoff::strip(&res.commits, &hpath);
        let intent = intent_text(&res.repo_dir, &commits, n, file.clone(), blocks);
        // The branch's stakeholder.md as the clone holds it; else what was there before and
        // what the commits added.
        let stakeholder =
            b42_confined::read_to_string(&res.repo_dir, &layout_str).unwrap_or_else(|_| {
                let mut text = docs.get(&layout_str).cloned().unwrap_or_default();
                for line in commits
                    .iter()
                    .filter_map(|c| c.added.get(&layout_str))
                    .flatten()
                {
                    text.push('\n');
                    text.push_str(line);
                }
                text
            });
        if let Err(m) = check_shape(n, &commits, file, &stakeholder, blocks.0, blocks.1) {
            return self.retry_or_raise(f, "Shape", "Shape rejected", m).await;
        }
        let brief = match handoff::read(&res.repo_dir, &res.commits, &hpath) {
            Ok(t) => t,
            Err(m) => return self.retry_or_raise(f, "Shape", "Shape rejected", m).await,
        };
        // Shape asks nothing (ADR-0005): its handoff is kept and never searched.
        self.keep_handoff(&self.pool, f, Step::Shape, &brief)
            .await?;
        // The branch may hold an earlier first attempt: replace it. With a
        // pull request it holds the owner's reviewed draft: only add.
        self.ports
            .code
            .push_branch(repo, &res.repo_dir, &br, !on_branch)
            .await?;
        if !on_branch {
            // SYS-32: the brief under the top section; without it the top section alone.
            let body = match self.brief_body(f, repo, &br, Step::Shape).await {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("b42: brief of feature {n}: {e:#}");
                    crate::brief::top(n)
                }
            };
            let pr = self
                .ports
                .code
                .open_pr(repo, &br, &format!("Design #{n}: {}", f.title), &body)
                .await?;
            // Persist at once: a crash after this must not open a second PR.
            f.pr_number = Some(pr);
            store::save(&self.pool, f).await?;
            self.ports
                .forge
                .comment(repo, n, &format!("Design proposed in #{pr}."))
                .await?;
        } else {
            // A send-back or an exception retry: the pull request exists, rebuild its brief.
            self.refresh_brief(f, repo, &br, Step::Shape).await;
        }
        // #260: intake may have taken over an edit of the issue while this ran. The draft is
        // of the old text then: stay `idea`, and the next tick shapes the new one.
        let now = store::get(&self.pool, f.id)
            .await?
            .context("feature is gone")?;
        if (&now.title, &now.body) != (&f.title, &f.body) {
            f.input =
                Some("The issue was edited while Shape ran. Follow the issue text above.".into());
            f.retries = 0;
            return Ok(Outcome::Advanced);
        }
        f.input = None;
        f.retries = 0;
        // What T1 shows the owner; `detail` is free while the feature is shaped.
        f.detail = intent;
        f.transition(State::Shaped)?;
        Ok(Outcome::Advanced)
    }

    /// The intent text kept by the Shape run; read again from the branch when the
    /// feature carries none.
    async fn intent_for(&self, f: &mut Feature, repo: &RepoRef) -> Result<String> {
        if !f.detail.trim().is_empty() {
            return Ok(format!("{}\n", f.detail));
        }
        let text = self
            .ports
            .code
            .read_file(repo, &branch(f.issue_number), &feature_md(f.issue_number))
            .await?
            .unwrap_or_default();
        Ok(format!(
            "The intent the Shape step wrote:\n\n{}\n",
            text.trim()
        ))
    }

    // shaped: raise T1 once, then wait for the answer (SYS-19, SYS-20).
    async fn intent(&self, f: &mut Feature, repo: &RepoRef) -> Result<Outcome> {
        let n = f.issue_number;
        f.pr_number.context("shaped without a pull request")?;
        let Some(item) = f.inbox_item_id else {
            // Before Check and before T1.
            if self.held(f, repo).await? {
                return Ok(Outcome::Waiting);
            }
            // SYS-31: the proposal is checked before the owner reads it. A revise round sends
            // the feature back to Shape once; a failed check does not stop the item.
            let note = match self.gate(f, repo, Stage::T1).await? {
                Gate::Done(note) => note,
                Gate::Revised => return Ok(Outcome::Advanced),
            };
            let intent = self.intent_for(f, repo).await?;
            let body = format!(
                "{}\n\nFeature F{n} \"{}\" is shaped. {}{}\n\
                 What each answer does:\n\
                 - {APPROVE}: Design runs next\n\
                 - {SEND_BACK}: Shape runs again with your note\n\
                 - {DROP}: the feature is dropped\n",
                note.first_line(),
                f.title,
                intent,
                note.section(),
            );
            let id = self
                .ports
                .inbox
                .raise(
                    "intent",
                    &Self::subject(f),
                    &format!("Intent of F{n}: {}", f.title),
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
                // ASSUMPTION: a note on `approve` goes to Design as the
                // T1 note (SYS-25); the docs do not say what an approve note is for.
                f.input = a.note().map(|n| a.passed_on(n));
                f.retries = 0;
                f.inbox_item_id = None;
                f.transition(State::IntentOk)?;
                Ok(Outcome::Advanced)
            }
            SEND_BACK => {
                let note = a.note().context("`send back` answered without a note")?;
                // The note is the next run's new input (SYS-9, SYS-20).
                f.input = Some(a.passed_on(note));
                f.retries = 0;
                f.inbox_item_id = None;
                f.transition(State::Idea)?;
                Ok(Outcome::Advanced)
            }
            DROP => self.drop_feature(f, repo).await,
            other => bail!("unknown answer {other:?} to the intent of feature {}", f.id),
        }
    }

    /// SYS-20: close the pull request and the issue, then `dropped`. The
    /// state changes last, so a failed close is tried again.
    pub(crate) async fn drop_feature(&self, f: &mut Feature, repo: &RepoRef) -> Result<Outcome> {
        let n = f.issue_number;
        if let Some(pr) = f.pr_number {
            self.ports
                .host
                .close_pr(repo, pr, "Dropped by the owner.")
                .await?;
        }
        self.ports
            .forge
            .close(repo, n, "Dropped by the owner.")
            .await?;
        f.inbox_item_id = None;
        f.transition(State::Dropped)?;
        Ok(Outcome::Stopped)
    }

    // exception: wait for the owner's answer.
    async fn exception(&self, f: &mut Feature, repo: &RepoRef) -> Result<Outcome> {
        let item = f.inbox_item_id.context("exception without inbox item")?;
        let Some(a) = read_answer(self.ports.inbox.as_ref(), &self.pool, item).await? else {
            return Ok(Outcome::Waiting);
        };
        match a.option.as_str() {
            RETRY => {
                let resume = f
                    .resume_state
                    .as_deref()
                    .map(State::parse)
                    .transpose()?
                    .unwrap_or(State::Idea);
                let detail = std::mem::take(&mut f.detail);
                f.input = Some(a.retry_input(detail));
                f.queue_entry_id = None;
                // A retried feature may be rebased again on its next conflict.
                f.rebased = false;
                f.retries = 0;
                f.inbox_item_id = None;
                f.transition(resume)?;
                Ok(Outcome::Advanced)
            }
            DROP => self.drop_feature(f, repo).await,
            other => bail!(
                "unknown answer {other:?} to the exception of feature {}",
                f.id
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str =
        "# F\n\n## Acceptance demo\n\n- Given a list\n- When I export\n- Then I get a CSV\n";

    #[test]
    fn sys18_a_demo_with_given_when_then_passes() {
        assert!(check_demo(GOOD).is_ok());
        assert!(check_demo("## Acceptance demo\n**Given** x\n**When** y\n1. Then z\n").is_ok());
    }

    #[test]
    fn sys18_a_demo_without_a_scenario_or_section_is_rejected() {
        assert!(check_demo("# F\n\n## Acceptance demo\n\nIt works.\n").is_err());
        assert!(check_demo("# F\n\n## Assumptions\n- Given a list\n- When x\n- Then y\n").is_err());
        let e = check_demo("## Acceptance demo\nGiven a\nWhen b\n").unwrap_err();
        assert!(e.contains("missing Then"), "{e}");
        // `Whenever` is not `When`.
        assert!(check_demo("## Acceptance demo\nGiven a\nWhenever b\nThen c\n").is_err());
    }

    #[test]
    fn sys18_steps_outside_the_demo_section_do_not_count() {
        let t = "Given a\nWhen b\nThen c\n## Acceptance demo\nnothing\n";
        assert!(check_demo(t).is_err());
    }

    #[test]
    fn sys57_the_serves_line_is_present_well_formed_and_names_existing_entries() {
        let str_doc = "### StR-1 A\n### StR-4 B\n";
        assert_eq!(check_serves("# F\nServes: StR-1, StR-4\n", str_doc), Ok(()));
        for (text, want) in [
            ("# F\n", "needs exactly"),
            ("Serves: StR-1\nServes: StR-4\n", "needs exactly"),
            ("Serves:\n", "not well formed"),
            ("Serves: StR-1 and StR-4\n", "not well formed"),
            ("Serves: SYS-1\n", "not well formed"),
            ("Serves: StR-1, StR-2\n", "names StR-2"),
        ] {
            let e = check_serves(text, str_doc).unwrap_err();
            assert!(e.contains(want), "{text}: {e}");
        }
    }

    #[test]
    fn sys17_the_shape_playbook_renders_with_no_placeholder_left() {
        for s in ["prompt", "retry"] {
            let out = playbook::render(
                playbook::section(SHAPE, s).unwrap(),
                &[
                    ("str_from", "1"),
                    ("str_to", "10"),
                    ("sys_from", "6"),
                    ("sys_to", "15"),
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
