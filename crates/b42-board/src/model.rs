//! The data of the bureau42 panel and the pure functions that turn it into
//! rows. No database types: [`crate::db`] or [`crate::demo`] fills it.

use crate::auto::{AutoMode, List, SharedAutoWriter};
use crate::cost::AgentLimit;
use crate::link::{Link, Shared};
use crate::render::clip;
use b42_auto::review::Decision;
use b42_store::pause::Pause;
use b42_store::usage::PlanWindow;
use std::cell::RefCell;
use std::rc::Rc;

/// One screen's worth of data.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoardView {
    pub needs_you: Vec<NeedsYou>,
    pub running: Vec<Running>,
    pub shipped_today: Vec<Shipped>,
    /// Total cost of today's shipped items, in pu.
    pub shipped_cost_pu: f64,
    pub daemon: DaemonStatus,
    /// The line that names the chosen bug and what it waits for (F188);
    /// `None` without a choice.
    pub first: Option<String>,
    /// The open pause (SYS-175); `None` when bureau42 is not paused.
    pub paused: Option<PauseLine>,
    /// Claude's plan window and agent limits (#190); `None` in the `--demo` data, and nothing
    /// of them is drawn then.
    pub limits: Option<Limits>,
    /// What the banner says of auto mode (F179); `None` when it says nothing.
    pub auto: Option<AutoMode>,
    /// The critical decisions neither kept nor undone, oldest first.
    pub critical: Vec<Decision>,
}

/// Since when and why bureau42 is paused, as both panes show it (SYS-175).
#[derive(Debug, Clone, PartialEq)]
pub struct PauseLine {
    /// `YYYY-MM-DD HH:MM`.
    pub since: String,
    /// The note, or `no note`.
    pub reason: String,
}

impl From<Pause> for PauseLine {
    fn from(p: Pause) -> PauseLine {
        PauseLine {
            reason: p.reason().to_owned(),
            since: p.since,
        }
    }
}

impl PauseLine {
    /// One line of at most `width` columns. A pane too narrow to show some of the reason
    /// after the full words drops `since` and the year.
    pub fn fit(&self, width: usize) -> String {
        /// The fewest columns of the reason worth keeping the full words for.
        const MIN_REASON: usize = 8;
        let PauseLine { since, reason } = self;
        let full = format!("bureau42 is paused since {since}: {reason}");
        let length = full.chars().count();
        if length <= width || length - reason.chars().count() + MIN_REASON <= width {
            return clip(&full, width);
        }
        let day = since.get(5..).unwrap_or(since);
        clip(&format!("bureau42 is paused {day}: {reason}"), width)
    }
}

/// What can make new runs wait, from the same source as the cost pane.
#[derive(Debug, Clone, PartialEq)]
pub struct Limits {
    pub window: PlanWindow,
    pub agents: Vec<AgentLimit>,
}

/// An open Inbox item.
#[derive(Debug, Clone, PartialEq)]
pub struct NeedsYou {
    /// The inbox item id (`b42 inbox answer <id> ...`).
    pub id: i64,
    /// What it is about, e.g. `demo F21`.
    pub reference: String,
    /// The Inbox kind: `intent`, `cut`, `question`, `exception`.
    pub kind: String,
    pub title: String,
    pub options: Vec<String>,
    pub age_secs: u64,
    /// Shown under the title instead of the age (a decision: `2 of 3 open`).
    pub detail: Option<String>,
}

/// A step run that works, or a wait on something outside (CI, the queue).
#[derive(Debug, Clone, PartialEq)]
pub struct Running {
    pub reference: String,
    /// The step (`shape`, `fix`) or what is awaited (`waiting for CI`).
    pub step: String,
    /// `Some` for a step run, `None` for a wait.
    pub run_id: Option<i64>,
    /// Seconds since the run started, or since the wait began.
    pub elapsed_secs: u64,
    pub cost_pu: Option<f64>,
    /// Free text, e.g. `on 5b6f9a5`.
    pub note: String,
    /// The owner typed into this run's session (U8, SYS-9).
    pub typed_into: bool,
    /// The run waits for the owner: an open `permission` inbox item (ADR-0010).
    pub blocked: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shipped {
    pub reference: String,
    pub title: String,
    /// Minutes from start to merge.
    pub minutes: f64,
    pub pr: u64,
    pub commit: String,
    /// The owner typed into one of the bug's or story's runs (U8, SYS-9).
    pub typed_into: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct DaemonStatus {
    pub alive: bool,
    /// The text after the dot, e.g. `last pass ok 18:29:40`.
    pub detail: String,
}

/// The three views of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    Needs,
    Running,
    Shipped,
}

impl View {
    pub const ALL: [View; 3] = [View::Needs, View::Running, View::Shipped];

    pub fn next(self) -> View {
        match self {
            View::Needs => View::Running,
            View::Running => View::Shipped,
            View::Shipped => View::Needs,
        }
    }

    /// `1`, `2`, `3`.
    pub fn from_digit(c: char) -> Option<View> {
        match c {
            '1' => Some(View::Needs),
            '2' => Some(View::Running),
            '3' => Some(View::Shipped),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            View::Needs => "needs you",
            View::Running => "running",
            View::Shipped => "shipped",
        }
    }
}

/// The colour role of a row; the renderer maps it to a colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// T1, T2 (the owner's touches).
    Touch,
    /// An exception.
    Alert,
    /// A question.
    Info,
    /// A design decision.
    Decision,
    Done,
    Dim,
    Plain,
}

/// One entry of a view, ready to draw on two lines.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub icon: char,
    pub tone: Tone,
    pub reference: String,
    pub title: String,
    /// Shown in the row's tone before `sub` (the Inbox kind).
    pub kind: Option<String>,
    /// What the owner is asked, dim under the title of a needs-you row (`approve the intent?`);
    /// it replaces `kind` on the second line.
    pub ask: Option<String>,
    pub sub: String,
    /// The inbox item of a needs-you row.
    pub inbox_id: Option<i64>,
}

/// Marks a run you typed into (it counts as having new input, SYS-9).
pub const TYPED_MARK: &str = " ✎";

/// Marks a run that waits for the owner's answer to a permission prompt (ADR-0010).
pub const BLOCKED_MARK: &str = " ⏸ asks you";

/// `4m`, `2h`, `3d`; `now` under a minute.
pub fn age(secs: u64) -> String {
    match secs {
        0..=59 => "now".into(),
        60..=3599 => format!("{}m", secs / 60),
        3600..=86399 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86400),
    }
}

/// `1:35`.
pub fn mmss(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// `3 min`, `3.5 min`.
pub fn minutes(m: f64) -> String {
    if m.fract() == 0.0 {
        format!("{m:.0} min")
    } else {
        format!("{m:.1} min")
    }
}

/// The Inbox kind as the owner knows it: intent is T1, cut is T2.
pub fn kind_label(kind: &str) -> String {
    match kind {
        "intent" => "T1 intent".into(),
        "cut" => "T2 cut".into(),
        "decision" => "design decision".into(),
        other => other.into(),
    }
}

/// What a needs-you item asks of the owner, in the words of the board: the approval an intent
/// or cut waits for, the choice of an exception, the kind of anything else.
fn ask(n: &NeedsYou) -> String {
    if n.options.iter().any(|o| o == "approve") {
        return format!("approve the {}?", n.kind);
    }
    match n.kind.as_str() {
        "exception" => n.options.join(" or "),
        other => kind_label(other),
    }
}

fn kind_tone(kind: &str) -> Tone {
    match kind {
        "intent" | "cut" | "deploy" => Tone::Touch,
        "exception" => Tone::Alert,
        "decision" => Tone::Decision,
        _ => Tone::Info,
    }
}

impl BoardView {
    pub fn count(&self, view: View) -> usize {
        match view {
            View::Needs => self.needs_you.len(),
            View::Running => self.running.len(),
            View::Shipped => self.shipped_today.len(),
        }
    }

    /// The heading above a view's rows.
    pub fn title(&self, view: View) -> String {
        match view {
            View::Needs => format!("needs you · {}", self.needs_you.len()),
            View::Running => format!("running · {}", self.running.len()),
            View::Shipped => format!(
                "shipped today · {} · {:.2} pu",
                self.shipped_today.len(),
                self.shipped_cost_pu
            ),
        }
    }

    /// What an empty view says.
    pub fn empty_text(view: View) -> &'static str {
        match view {
            View::Needs => "nothing needs you",
            View::Running => "nothing runs",
            View::Shipped => "nothing shipped yet today",
        }
    }

    pub fn rows(&self, view: View) -> Vec<Row> {
        match view {
            View::Needs => self
                .needs_you
                .iter()
                .map(|n| Row {
                    icon: '◆',
                    tone: kind_tone(&n.kind),
                    reference: n.reference.clone(),
                    title: n.title.clone(),
                    kind: Some(kind_label(&n.kind)),
                    ask: Some(ask(n)),
                    sub: n.detail.clone().unwrap_or_else(|| age(n.age_secs)),
                    inbox_id: Some(n.id),
                })
                .collect(),
            View::Running => self
                .running
                .iter()
                .map(|r| {
                    let (icon, title, sub) = match r.run_id {
                        Some(id) => {
                            let mut sub = mmss(r.elapsed_secs);
                            if let Some(c) = r.cost_pu {
                                sub.push_str(&format!(" · {c:.2} pu"));
                            }
                            if !r.note.is_empty() {
                                sub = format!("{} · {sub}", r.note);
                            }
                            let mut mark = String::new();
                            if r.typed_into {
                                mark.push_str(TYPED_MARK);
                            }
                            if r.blocked {
                                mark.push_str(BLOCKED_MARK);
                            }
                            let icon = if r.blocked { '⏸' } else { '●' };
                            (icon, format!("{} · run {id}{mark}", r.step), sub)
                        }
                        None => {
                            let mut sub = r.note.clone();
                            if !sub.is_empty() {
                                sub.push_str(" · ");
                            }
                            sub.push_str(&age(r.elapsed_secs));
                            ('○', r.step.clone(), sub)
                        }
                    };
                    Row {
                        icon,
                        tone: if r.run_id.is_some() {
                            Tone::Touch
                        } else {
                            Tone::Dim
                        },
                        reference: r.reference.clone(),
                        title,
                        kind: None,
                        ask: None,
                        sub,
                        inbox_id: None,
                    }
                })
                .collect(),
            View::Shipped => self
                .shipped_today
                .iter()
                .map(|s| Row {
                    icon: '✓',
                    tone: Tone::Done,
                    reference: s.reference.clone(),
                    title: s.title.clone(),
                    kind: None,
                    ask: None,
                    sub: format!(
                        "{} · PR #{} · {}{}",
                        minutes(s.minutes),
                        s.pr,
                        s.commit,
                        if s.typed_into { TYPED_MARK } else { "" }
                    ),
                    inbox_id: None,
                })
                .collect(),
        }
    }

    /// The command that answers the needs-you item at `index`: what the panel
    /// names when it cannot hand the item to the inbox pane.
    pub fn answer_command(&self, index: usize) -> Option<String> {
        let n = self.needs_you.get(index)?;
        Some(format!("b42 inbox answer {} {}", n.id, n.options.join("|")))
    }
}

/// The panel's interactive state: which view, which row, a transient note.
#[derive(Debug, Clone, Default)]
pub struct App {
    pub data: BoardView,
    pub view: View,
    pub selected: usize,
    /// Shown in the footer instead of the key hint, until the next key.
    pub message: Option<String>,
    /// The inbox item selected in "needs you"; the selection follows it.
    picked: Option<i64>,
    /// The selection shared with the inbox pane; `None` when the panel works
    /// alone.
    shared: Option<Shared>,
    /// What `p` writes through; `None` stores nothing.
    writer: Option<SharedWriter>,
    /// The open prompt line of `p`.
    pub(crate) prompt: Option<Prompt>,
    /// A write of `p` or of auto mode went through: reload at the next [`App::sync`].
    pub(crate) wrote: bool,
    /// What the auto mode keys write through; `None` stores nothing.
    pub(crate) auto_writer: Option<SharedAutoWriter>,
    /// The critical list, while it is shown.
    pub(crate) list: Option<List>,
}

/// The prompt line that `p` opens.
#[derive(Debug, Clone, PartialEq)]
pub enum Prompt {
    /// The note typed for a pause.
    Pause(String),
    /// The confirmation to resume.
    Resume,
    /// The time typed to switch auto mode on for.
    Auto(String),
}

#[derive(Clone)]
struct SharedWriter(Rc<RefCell<Box<dyn Writer>>>);

impl std::fmt::Debug for SharedWriter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Writer")
    }
}

impl App {
    pub fn new(data: BoardView) -> App {
        let picked = data.needs_you.first().map(|n| n.id);
        App {
            data,
            picked,
            ..App::default()
        }
    }

    /// Share the selection with the inbox pane.
    pub fn with_link(mut self, link: Rc<RefCell<dyn Link>>) -> App {
        let mut shared = Shared::new(link);
        shared.pull();
        self.shared = Some(shared);
        if !self.follow() {
            self.publish();
        }
        self
    }

    /// New data from a refresh; the selection stays on its item, else inside
    /// the list.
    pub fn set_data(&mut self, data: BoardView) {
        // A good refresh ends a failed one; other messages wait for a key.
        self.message
            .take_if(|m| m.starts_with(crate::tui::REFRESH_FAILED));
        self.data = data;
        if let Some(s) = self.shared.as_mut() {
            s.pull();
        }
        self.place();
        self.clamp();
        self.place_list();
    }

    /// Take the inbox pane's pick; `true` to reload the data now.
    pub fn sync(&mut self) -> bool {
        let wrote = std::mem::take(&mut self.wrote);
        let news = self.shared.as_mut().is_some_and(Shared::pull);
        // A pick this list lacks may be newer than the list: reload once.
        let unknown = !self.follow() && news;
        wrote || unknown
    }

    /// The open prompt line of `p`.
    pub fn prompt(&self) -> Option<&Prompt> {
        self.prompt.as_ref()
    }

    /// A key while the prompt line is open: `enter` does it, `esc` drops it.
    fn prompt_key(&mut self, key: Key) {
        match (key, &mut self.prompt) {
            (Key::Char(c), Some(Prompt::Pause(note) | Prompt::Auto(note))) => note.push(c),
            (Key::Backspace, Some(Prompt::Pause(note) | Prompt::Auto(note))) => {
                note.pop();
            }
            (Key::Enter, _) => self.write(),
            (Key::Esc, _) => self.prompt = None,
            _ => {}
        }
    }

    /// Close the prompt line and do what it asked.
    fn write(&mut self) {
        let prompt = self.prompt.take();
        if let Some(Prompt::Auto(typed)) = &prompt {
            self.switch_on(typed);
            return;
        }
        let (Some(prompt), Some(writer)) = (prompt, &self.writer) else {
            return;
        };
        let mut writer = writer.0.borrow_mut();
        let (what, done) = match prompt {
            Prompt::Pause(note) => {
                let note = Some(note.trim()).filter(|n| !n.is_empty());
                ("pause", writer.pause(note))
            }
            Prompt::Resume => ("resume", writer.resume()),
            Prompt::Auto(_) => return,
        };
        match done {
            Ok(()) => self.wrote = true,
            Err(e) => self.message = Some(format!("{what} failed: {e:#}")),
        }
    }

    fn index_of(&self, id: Option<i64>) -> Option<usize> {
        self.data.needs_you.iter().position(|n| Some(n.id) == id)
    }

    fn follow(&mut self) -> bool {
        let want = self.shared.as_ref().and_then(|s| s.want);
        let Some(index) = self.index_of(want).filter(|_| self.view == View::Needs) else {
            return false;
        };
        self.selected = index;
        self.picked = want;
        if let Some(s) = self.shared.as_mut() {
            s.want = None;
        }
        true
    }

    /// Put the "needs you" selection where it belongs after the list changed.
    fn place(&mut self) {
        if self.view != View::Needs || self.follow() {
            return;
        }
        if let Some(index) = self.index_of(self.picked) {
            self.selected = index;
        } else {
            self.clamp();
            let before = self.picked;
            self.picked = self.data.needs_you.get(self.selected).map(|n| n.id);
            if self.picked != before {
                self.publish();
            }
        }
    }

    fn publish(&mut self) {
        if let (Some(s), Some(id)) = (self.shared.as_mut(), self.picked) {
            s.publish(id);
        }
    }

    /// The selection moved in the list.
    fn moved(&mut self) {
        if self.view == View::Needs {
            self.picked = self.data.needs_you.get(self.selected).map(|n| n.id);
            self.publish();
        }
    }

    fn clamp(&mut self) {
        let n = self.data.count(self.view);
        self.selected = self.selected.min(n.saturating_sub(1));
    }

    fn switch(&mut self, view: View) {
        if view != self.view {
            self.view = view;
            self.selected = 0;
            // Alone, a view starts at its top; coupled, "needs you" starts on
            // the item the inbox pane shows.
            if view == View::Needs {
                if self.shared.is_none() {
                    self.picked = self.data.needs_you.first().map(|n| n.id);
                }
                self.place();
            }
        }
    }

    /// Handle one key. Returns `true` when the panel should quit.
    pub fn key(&mut self, key: Key) -> bool {
        self.message = None;
        if self.prompt.is_some() {
            self.prompt_key(key);
            return false;
        }
        if self.list.is_some() {
            return self.list_key(key);
        }
        match key {
            Key::Quit => return true,
            Key::Tab => self.switch(self.view.next()),
            Key::Digit(c) => {
                if let Some(v) = View::from_digit(c) {
                    self.switch(v);
                }
            }
            Key::Down => {
                self.selected =
                    (self.selected + 1).min(self.data.count(self.view).saturating_sub(1));
                self.moved();
            }
            Key::Up => {
                self.selected = self.selected.saturating_sub(1);
                self.moved();
            }
            Key::Esc => return true,
            Key::Char('p') => {
                self.prompt = Some(match self.data.paused {
                    Some(_) => Prompt::Resume,
                    None => Prompt::Pause(String::new()),
                });
            }
            Key::Char('a') => self.auto_key(),
            Key::Char(_) | Key::Backspace | Key::PageUp | Key::PageDown => {}
            Key::Enter => {
                if self.view == View::Needs
                    && let Some(cmd) = self.data.answer_command(self.selected)
                {
                    self.moved();
                    if !self.shared.as_ref().is_some_and(Shared::enter) {
                        self.message = Some(format!("answer: {cmd}"));
                    }
                }
            }
        }
        self.clamp();
        false
    }
}

/// What `p` on the board writes through: the same pause and resume as the commands. An error is
/// shown on the board.
pub trait Writer {
    /// Pause, with the typed note.
    fn pause(&mut self, note: Option<&str>) -> anyhow::Result<()>;
    /// Resume.
    fn resume(&mut self) -> anyhow::Result<()>;
}

impl App {
    /// A panel whose `p` writes through `writer`; without one nothing is stored.
    pub fn with_writer(mut self, writer: Box<dyn Writer>) -> App {
        self.writer = Some(SharedWriter(Rc::new(RefCell::new(writer))));
        self
    }
}

/// The keys the panel knows, independent of the terminal library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Quit,
    Tab,
    Digit(char),
    Up,
    Down,
    Enter,
    /// Esc: quits a pane, cancels a note being edited.
    Esc,
    /// A letter key, for the inbox pane's answers and its note line.
    Char(char),
    Backspace,
    /// Scroll the inbox detail or the PR brief: `K`/`J`, also PgUp/PgDn.
    PageUp,
    PageDown,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    #[test]
    fn age_and_duration_formats() {
        assert_eq!(age(5), "now");
        assert_eq!(age(240), "4m");
        assert_eq!(age(7200), "2h");
        assert_eq!(age(3 * 86400), "3d");
        assert_eq!(mmss(95), "1:35");
        assert_eq!(minutes(3.0), "3 min");
        assert_eq!(minutes(3.5), "3.5 min");
    }

    #[test]
    fn needs_rows_carry_kind_tone_and_age() {
        let rows = demo::board().rows(View::Needs);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].reference, "demo F21");
        assert_eq!(rows[0].kind.as_deref(), Some("T1 intent"));
        assert_eq!(rows[0].tone, Tone::Touch);
        assert_eq!(rows[0].sub, "4m");
        assert_eq!(rows[1].tone, Tone::Alert);
        assert_eq!(rows[1].inbox_id, Some(16));
        // U10: a decision shows `k of m open` where the others show the age.
        assert_eq!(rows[2].kind.as_deref(), Some("design decision"));
        assert_eq!(rows[2].sub, "1 of 3 open");
        assert_eq!(rows[0].ask.as_deref(), Some("approve the intent?"));
        assert_eq!(rows[1].ask.as_deref(), Some("retry or drop"));
        assert_eq!(rows[2].ask.as_deref(), Some("design decision"));
        assert_eq!(rows[2].reference, "PR #29");
        assert_eq!(kind_label("cut"), "T2 cut");
        assert_eq!(kind_tone("cut"), Tone::Touch);
        assert_eq!(kind_tone("question"), Tone::Info);
    }

    #[test]
    fn running_rows_tell_runs_from_waits() {
        let rows = demo::board().rows(View::Running);
        assert_eq!(rows.len(), 4);
        assert_eq!(
            (rows[0].icon, rows[0].title.as_str()),
            ('●', "shape · run 35")
        );
        assert_eq!(rows[0].sub, "VAT inside gross · 1:35 · 0.05 pu");
        assert_eq!(
            (rows[2].icon, rows[2].title.as_str()),
            ('○', "waiting for CI")
        );
        assert_eq!(rows[2].sub, "on 5b6f9a5 · 3m");
    }

    #[test]
    fn shipped_title_has_count_and_cost() {
        let b = demo::board();
        assert_eq!(b.title(View::Shipped), "shipped today · 3 · 0.22 pu");
        assert_eq!(b.title(View::Needs), "needs you · 3");
        assert_eq!(b.rows(View::Shipped)[0].sub, "3.5 min · PR #11 · 5dc864b");
    }

    #[test]
    fn enter_names_the_answer_command_of_the_selected_item() {
        let mut app = App::new(demo::board());
        app.key(Key::Down);
        app.key(Key::Enter);
        assert_eq!(
            app.message.as_deref(),
            Some("answer: b42 inbox answer 16 retry|drop")
        );
        app.key(Key::Up);
        assert!(app.message.is_none());
    }

    #[test]
    fn tab_and_digits_switch_views_and_reset_the_selection() {
        let mut app = App::new(demo::board());
        app.key(Key::Down);
        app.key(Key::Tab);
        assert_eq!((app.view, app.selected), (View::Running, 0));
        app.key(Key::Digit('3'));
        assert_eq!(app.view, View::Shipped);
        app.key(Key::Tab);
        assert_eq!(app.view, View::Needs);
        app.key(Key::Digit('x'));
        assert_eq!(app.view, View::Needs);
        // Enter outside needs-you does nothing.
        app.key(Key::Digit('2'));
        app.key(Key::Enter);
        assert!(app.message.is_none());
    }

    #[test]
    fn selection_stays_inside_a_shrinking_list() {
        let mut app = App::new(demo::board());
        app.key(Key::Down);
        app.set_data(BoardView::default());
        assert_eq!(app.selected, 0);
        app.key(Key::Down);
        assert_eq!(app.selected, 0);
    }
}
