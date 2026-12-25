//! The PRs pane's data (SYS-33): every open pull request bureau42 made, one row each, with the
//! step it is at, what it waits for, its CI state, and the newest handoff of its branch as
//! the brief. Everything comes from Postgres, never from GitHub live; [`build`] is pure.
//!
//! ## What a row says
//!
//! | Column | Source |
//! | --- | --- |
//! | number, reference | `features.pr_number` or `bugs.pr_number`, `<repo>#<issue>` |
//! | step | a running step of the item, else the steps panel's step (`crate::steps`) |
//! | waits for | see [`Wait`] |
//! | CI | see [`Ci`] |
//! | brief | `features.handoff` / `bugs.handoff`, the newest handoff (SYS-32) |
//!
//! ASSUMPTION: the database holds no CI result of a feature's design pull request. The merge
//! queue's entry is the only CI signal kept for it: `checking` shows as pending, `failed` as
//! red, `merged` as green; before it is queued the CI column is empty.

use crate::model::Key;
use crate::steps::{bug_step, feature_step};
use b42_bug::store::State as BugState;
use b42_feature::state::State as FeatureState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrKind {
    Feature,
    Bug,
}

/// What the pull request waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    /// An agent step of it is running.
    Step,
    /// CI on its head commit.
    Ci,
    /// The merge queue (its checks, its turn, the merge).
    Queue,
    /// The owner, at T1 or T2.
    Owner(&'static str),
    /// It stopped and an Inbox exception holds it.
    Exception,
    /// Nothing runs yet; the next tick starts the next step.
    Next,
}

impl Wait {
    /// The words for a wide pane.
    pub fn label(self) -> String {
        match self {
            Wait::Step => "a step running".into(),
            Wait::Ci => "CI running".into(),
            Wait::Queue => "queue".into(),
            Wait::Owner(t) => format!("you · {t}"),
            Wait::Exception => "you · exception".into(),
            Wait::Next => "next step".into(),
        }
    }

    /// Where the pull request is in the pipeline, for the order of the list: what waits for you
    /// first.
    pub fn rank(self) -> u8 {
        match self {
            Wait::Owner(_) | Wait::Exception => 0,
            Wait::Step => 1,
            Wait::Ci => 2,
            Wait::Next => 3,
            Wait::Queue => 4,
        }
    }

    /// The short form for a narrow pane.
    pub fn short(self) -> &'static str {
        match self {
            Wait::Step => "run",
            Wait::Ci => "CI",
            Wait::Queue => "queue",
            Wait::Owner(_) => "you",
            Wait::Exception => "exc",
            Wait::Next => "next",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ci {
    /// No CI result is kept for it (yet).
    None,
    Pending,
    Green,
    Red,
}

impl Ci {
    pub fn label(self) -> &'static str {
        match self {
            Ci::None => "–",
            Ci::Pending => "pending",
            Ci::Green => "green",
            Ci::Red => "red",
        }
    }
}

/// A feature or a bug with an open pull request, as the database holds it.
#[derive(Debug, Clone)]
pub struct PrInput {
    pub kind: PrKind,
    pub number: i32,
    pub reference: String,
    pub state: String,
    pub resume_state: Option<String>,
    /// The step of a `running` step run of the item, if any.
    pub running_step: Option<String>,
    /// The newest merge queue entry of the pull request: its state.
    pub queue_state: Option<String>,
    /// A bug: CI was green on its fix (`green_ci_url` is set).
    pub green: bool,
    pub handoff: String,
    pub handoff_step: Option<String>,
    pub title: String,
    /// Seconds since the item last changed (`updated_at`).
    pub age_secs: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PrRow {
    pub number: i32,
    pub kind: PrKind,
    pub reference: String,
    /// The title of the feature or bug.
    pub title: String,
    pub step: String,
    pub wait: Wait,
    pub ci: Ci,
    pub handoff: String,
    /// The step that wrote `handoff`.
    pub handoff_step: Option<String>,
    /// Seconds since the item last changed.
    pub age_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PrsView {
    pub rows: Vec<PrRow>,
}

fn ci_of(i: &PrInput, wait: Wait) -> Ci {
    match i.queue_state.as_deref() {
        Some("checking") | Some("updating") => return Ci::Pending,
        Some("failed") => return Ci::Red,
        Some("merged") => return Ci::Green,
        _ => {}
    }
    match (i.kind, i.state.as_str()) {
        (PrKind::Bug, "green") | (PrKind::Bug, "queued") if i.green => Ci::Green,
        // The fix is pushed and no step runs: CI decides (the steps panel's `CI`).
        (PrKind::Bug, "fixing") | (PrKind::Bug, "reproducing") if wait == Wait::Ci => Ci::Pending,
        _ => Ci::None,
    }
}

fn wait_of(i: &PrInput, feature: Option<FeatureState>, bug: Option<BugState>) -> Wait {
    if i.running_step.is_some() {
        return Wait::Step;
    }
    match (feature, bug) {
        (Some(FeatureState::Exception), _) | (_, Some(BugState::Exception)) => Wait::Exception,
        (Some(FeatureState::Shaped), _) => Wait::Owner("T1"),
        (Some(FeatureState::Cut), _) => Wait::Owner("T2"),
        (Some(FeatureState::CutOk), _) | (_, Some(BugState::Green | BugState::Queued)) => {
            Wait::Queue
        }
        (_, Some(BugState::Fixing | BugState::Reproducing)) => Wait::Ci,
        _ => Wait::Next,
    }
}

/// The rows, in pull request order. A row with an unknown state is skipped.
pub fn build(inputs: &[PrInput]) -> PrsView {
    let mut rows = Vec::new();
    for i in inputs {
        let (feature, bug) = match i.kind {
            PrKind::Feature => (FeatureState::parse(&i.state).ok(), None),
            PrKind::Bug => (None, BugState::parse(&i.state).ok()),
        };
        let step = match (i.kind, feature, bug) {
            (PrKind::Feature, Some(s), _) => {
                let resume = i
                    .resume_state
                    .as_deref()
                    .and_then(|r| FeatureState::parse(r).ok());
                feature_step(s, resume, false).map(str::to_owned)
            }
            (PrKind::Bug, _, Some(s)) => {
                let resume = i
                    .resume_state
                    .as_deref()
                    .and_then(|r| BugState::parse(r).ok());
                Some(bug_step(s, resume, false).to_owned())
            }
            _ => None,
        };
        let Some(step) = step else { continue };
        let wait = wait_of(i, feature, bug);
        rows.push(PrRow {
            number: i.number,
            kind: i.kind,
            reference: i.reference.clone(),
            title: i.title.clone(),
            age_secs: i.age_secs,
            // A running step is where the pull request is now.
            step: i.running_step.clone().unwrap_or(step),
            wait,
            ci: ci_of(i, wait),
            handoff: i.handoff.clone(),
            handoff_step: i.handoff_step.clone(),
        });
    }
    // The ones that wait for you first, then in the order of the pipeline, then by number.
    rows.sort_by_key(|r| (r.wait.rank(), r.number));
    PrsView { rows }
}

/// The pane: the data, the selected row, the scroll of the brief.
#[derive(Debug, Clone, Default)]
pub struct PrsApp {
    pub view: PrsView,
    pub selected: usize,
    pub scroll: usize,
    pub message: Option<String>,
}

/// Lines a page key scrolls the brief.
const PAGE: usize = 5;

impl PrsApp {
    pub fn new(view: PrsView) -> PrsApp {
        PrsApp {
            view,
            ..Default::default()
        }
    }

    pub fn current(&self) -> Option<&PrRow> {
        self.view.rows.get(self.selected)
    }

    pub fn set_data(&mut self, view: PrsView) {
        // Keep the selection on the same pull request when the list changes.
        let number = self.current().map(|r| r.number);
        self.view = view;
        self.message = None;
        if let Some(at) = number.and_then(|n| self.view.rows.iter().position(|r| r.number == n)) {
            self.selected = at;
        }
        self.selected = self.selected.min(self.view.rows.len().saturating_sub(1));
    }

    /// `true` to quit.
    pub fn key(&mut self, key: Key) -> bool {
        match key {
            Key::Quit | Key::Esc => return true,
            Key::Down => {
                self.selected = (self.selected + 1).min(self.view.rows.len().saturating_sub(1));
                self.scroll = 0;
            }
            Key::Up => {
                self.selected = self.selected.saturating_sub(1);
                self.scroll = 0;
            }
            Key::PageDown => self.scroll += PAGE,
            Key::PageUp => self.scroll = self.scroll.saturating_sub(PAGE),
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    fn input(kind: PrKind, number: i32, state: &str) -> PrInput {
        PrInput {
            kind,
            number,
            reference: format!("demo#{number}"),
            state: state.into(),
            resume_state: None,
            running_step: None,
            queue_state: None,
            green: false,
            handoff: String::new(),
            handoff_step: None,
            title: format!("title {number}"),
            age_secs: 60,
        }
    }

    fn row(i: PrInput) -> PrRow {
        build(&[i]).rows.remove(0)
    }

    #[test]
    fn sys33_a_running_step_is_the_step_and_what_the_pr_waits_for() {
        let mut i = input(PrKind::Feature, 5, "intent-ok");
        i.running_step = Some("design".into());
        let r = row(i);
        assert_eq!((r.step.as_str(), r.wait), ("design", Wait::Step));
    }

    #[test]
    fn sys33_t1_and_t2_wait_for_the_owner_and_an_exception_for_its_item() {
        assert_eq!(
            row(input(PrKind::Feature, 5, "shaped")).wait,
            Wait::Owner("T1")
        );
        assert_eq!(
            row(input(PrKind::Feature, 5, "cut")).wait,
            Wait::Owner("T2")
        );
        let mut i = input(PrKind::Feature, 5, "exception");
        i.resume_state = Some("designed".into());
        let r = row(i);
        assert_eq!((r.step.as_str(), r.wait), ("cut", Wait::Exception));
        let mut b = input(PrKind::Bug, 6, "exception");
        b.resume_state = Some("red".into());
        assert_eq!(row(b).wait, Wait::Exception);
    }

    #[test]
    fn sys33_the_queue_and_ci_are_what_a_green_or_pushed_fix_waits_for() {
        let mut b = input(PrKind::Bug, 6, "fixing");
        let r = row(b.clone());
        assert_eq!(
            (r.step.as_str(), r.wait, r.ci),
            ("CI", Wait::Ci, Ci::Pending)
        );
        b.state = "queued".into();
        b.green = true;
        let r = row(b.clone());
        assert_eq!(
            (r.step.as_str(), r.wait, r.ci),
            ("queue", Wait::Queue, Ci::Green)
        );
        // The merge queue's own checks and failures are the CI signal of a queued pull request.
        b.queue_state = Some("checking".into());
        assert_eq!(row(b.clone()).ci, Ci::Pending);
        b.queue_state = Some("failed".into());
        assert_eq!(row(b).ci, Ci::Red);
        let mut f = input(PrKind::Feature, 7, "cut-ok");
        assert_eq!(
            (row(f.clone()).wait, row(f.clone()).ci),
            (Wait::Queue, Ci::None)
        );
        f.queue_state = Some("checking".into());
        assert_eq!(row(f).ci, Ci::Pending);
    }

    #[test]
    fn sys33_between_steps_it_waits_for_the_next_one_and_rows_come_in_pr_order() {
        let v = build(&[
            input(PrKind::Feature, 9, "designed"),
            input(PrKind::Bug, 3, "green"),
            input(PrKind::Bug, 4, "bogus"),
        ]);
        assert_eq!(v.rows.len(), 2, "an unknown state is skipped");
        // The pipeline order: what waits for the next step before what waits for the queue.
        assert_eq!(
            (v.rows[0].step.as_str(), v.rows[0].wait),
            ("cut", Wait::Next)
        );
        assert_eq!(v.rows[1].number, 3);
    }

    #[test]
    fn sys33_keys_move_the_selection_scroll_the_brief_and_quit() {
        let mut app = PrsApp::new(demo::prs());
        assert_eq!(app.selected, 0);
        app.key(Key::PageDown);
        assert_eq!(app.scroll, PAGE);
        app.key(Key::Down);
        assert_eq!(
            (app.selected, app.scroll),
            (1, 0),
            "a new row resets the scroll"
        );
        for _ in 0..20 {
            app.key(Key::Down);
        }
        assert_eq!(app.selected, app.view.rows.len() - 1);
        app.key(Key::PageUp);
        assert_eq!(app.scroll, 0);
        assert!(app.key(Key::Quit) && app.key(Key::Esc));
    }

    #[test]
    fn j_k_pick_and_shift_j_k_scroll_the_brief() {
        // The terminal maps j/k to Down/Up and J/K to PageDown/PageUp.
        let mut app = PrsApp::new(demo::prs());
        app.key(Key::PageDown);
        app.key(Key::PageDown);
        assert_eq!((app.selected, app.scroll), (0, 2 * PAGE));
        app.key(Key::PageUp);
        assert_eq!((app.selected, app.scroll), (0, PAGE));
        app.key(Key::Down);
        assert_eq!((app.selected, app.scroll), (1, 0));
    }

    #[test]
    fn sys33_a_reload_keeps_the_selection_on_the_same_pull_request() {
        let mut app = PrsApp::new(demo::prs());
        app.key(Key::Down);
        let n = app.current().unwrap().number;
        let mut v = demo::prs();
        v.rows.remove(0);
        app.set_data(v);
        assert_eq!(app.current().unwrap().number, n);
        app.set_data(PrsView::default());
        assert!(app.current().is_none());
        app.key(Key::Down);
    }
}
