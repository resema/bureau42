//! The plan pane's data (U9, G4 B6): the goals, each with its features as epics, each with its
//! slices from Cut as stories, and the pane's own state (selection, folds, a move, a new goal).
//!
//! The roadmap with time estimates is not here: UI design Q3 B puts it after G3.
//!
//! `ASSUMPTION`: a slice has no stored size (`slices.toml` and the `slices`
//! table have none), so a story shows how many paths it touches instead.
//!
//! Owner decision 2026-12-25 (G4 B6): features without a goal sit in a last group `no goal`, shown
//! only while it has a feature. `space` marks features; `n` makes a goal with the marked ones, in
//! one transaction.
//!
//! `ASSUMPTION` (G4 B6): a move only goes to a goal that exists, and the pane does not take a
//! feature out of its goal (the CLI has no such command either, `b42 goal` has `add` and `move`).

use crate::model::Key;
use crate::render::{BLUE, DIM, GREEN, RED, YELLOW};
use ratatui::style::Color;
use std::collections::{BTreeSet, HashSet};

/// Every goal, in number order, then the features without one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlanView {
    pub goals: Vec<GoalNode>,
}

impl PlanView {
    /// Every feature, goal by goal.
    pub fn epics(&self) -> impl Iterator<Item = &Epic> {
        self.goals.iter().flat_map(|g| g.epics.iter())
    }
}

/// A goal with its features. `id` is `None` for the group `no goal`.
#[derive(Debug, Clone, PartialEq)]
pub struct GoalNode {
    pub id: Option<i64>,
    pub name: String,
    pub demo: String,
    /// `open` or `closed`.
    pub state: String,
    pub epics: Vec<Epic>,
}

impl GoalNode {
    pub fn accepted(&self) -> usize {
        self.epics.iter().filter(|e| e.state == "accepted").count()
    }

    fn key(&self) -> String {
        match self.id {
            Some(id) => format!("goal {id}"),
            None => "no goal".to_owned(),
        }
    }
}

/// One feature.
#[derive(Debug, Clone, PartialEq)]
pub struct Epic {
    /// The feature's row id, what the move writes to.
    pub id: i64,
    pub reference: String,
    pub title: String,
    /// The feature's state as stored.
    pub state: String,
    pub stories: Vec<Story>,
}

/// One slice of the epic's plan.
#[derive(Debug, Clone, PartialEq)]
pub struct Story {
    pub id: String,
    pub title: String,
    /// The slices it comes after.
    pub after: Vec<String>,
    pub paths: usize,
    pub state: String,
}

impl Epic {
    /// The marker and colour of the epic's state.
    pub fn mark(&self) -> (&'static str, Color) {
        match self.state.as_str() {
            "accepted" => ("■", GREEN),
            "built" => ("■", BLUE),
            "planned" => ("■", GREEN),
            // The owner's touches: the intent (T1) and the slices (T2).
            "shaped" | "cut" => ("◆", YELLOW),
            "exception" => ("!", RED),
            "idea" => ("○", DIM),
            _ => ("●", BLUE),
        }
    }

    /// The state in words: `shaped` waits at T1, `cut` at T2.
    pub fn stage(&self) -> &str {
        match self.state.as_str() {
            "shaped" => "T1 · needs you",
            "cut" => "T2 · needs you",
            s => s,
        }
    }

    pub fn shipped(&self) -> usize {
        self.stories.iter().filter(|s| s.is_shipped()).count()
    }
}

impl Story {
    pub fn is_shipped(&self) -> bool {
        self.state == "shipped"
    }

    pub fn color(&self) -> Color {
        match self.state.as_str() {
            "shipped" => GREEN,
            "building" => YELLOW,
            "ready" => BLUE,
            _ => DIM,
        }
    }
}

/// A line of the pane that the selection can sit on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Goal(usize),
    Epic(usize, usize),
    Story(usize, usize, usize),
}

/// The writes of the pane. In the binary these are `b42_feature::goal`, the calls of `b42 goal`.
pub trait Writer {
    /// Put `feature` in `goal`: `add` when it has none, `move` when it has one.
    fn put_in_goal(&mut self, feature: i64, goal: i64, has_goal: bool) -> anyhow::Result<()>;
    /// Make a goal and put `features` in it, all or nothing; returns its number. Only the goal
    /// is made when `features` is empty.
    fn new_goal(&mut self, name: &str, demo: &str, features: &[i64]) -> anyhow::Result<i64>;
}

/// A feature grabbed with `m`, and the goal `j`/`k` have chosen for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Grab {
    pub feature: i64,
    pub reference: String,
    /// The goal it is in now (an index into `view.goals`), if any.
    pub from: Option<usize>,
    /// The chosen goal (an index into `view.goals`).
    pub target: usize,
}

/// The prompt of `n` on the last line.
#[derive(Debug, Clone, PartialEq)]
pub struct NewGoal {
    /// `Some` once the name is confirmed: the prompt now asks for the demo sentence.
    pub name: Option<String>,
    pub draft: String,
}

/// The pane: the data, the selection, and which goals and epics are folded.
#[derive(Default)]
pub struct PlanApp {
    pub view: PlanView,
    pub selected: usize,
    folded: HashSet<String>,
    pub message: Option<String>,
    pub grab: Option<Grab>,
    pub prompt: Option<NewGoal>,
    /// The features marked with `space` (ids), which `n` puts in the new goal.
    pub marked: BTreeSet<i64>,
    writer: Option<Box<dyn Writer>>,
}

impl PlanApp {
    pub fn new(view: PlanView) -> PlanApp {
        PlanApp {
            view,
            ..Default::default()
        }
    }

    /// A pane that writes through `writer`; without one a move or a new goal says it is read-only.
    pub fn with_writer(mut self, writer: Box<dyn Writer>) -> PlanApp {
        self.writer = Some(writer);
        self
    }

    pub fn is_folded(&self, key: &str) -> bool {
        self.folded.contains(key)
    }

    pub fn is_goal_folded(&self, goal: &GoalNode) -> bool {
        self.is_folded(&goal.key())
    }

    /// The lines on screen: each goal, its epics, their stories, unless folded.
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for (g, goal) in self.view.goals.iter().enumerate() {
            rows.push(Row::Goal(g));
            if self.is_goal_folded(goal) {
                continue;
            }
            for (i, e) in goal.epics.iter().enumerate() {
                rows.push(Row::Epic(g, i));
                if !self.is_folded(&e.reference) {
                    rows.extend((0..e.stories.len()).map(|j| Row::Story(g, i, j)));
                }
            }
        }
        rows
    }

    pub fn set_data(&mut self, view: PlanView) {
        self.view = view;
        self.message = None;
        // A mark of a feature that is gone ends.
        let ids: HashSet<i64> = self.view.epics().map(|e| e.id).collect();
        self.marked.retain(|id| ids.contains(id));
        // A grab follows its feature across a reload; if the feature or the goal is gone it ends.
        if let Some(grab) = self.grab.take() {
            let at =
                self.view.goals.iter().enumerate().find_map(|(g, goal)| {
                    goal.epics.iter().any(|e| e.id == grab.feature).then_some(g)
                });
            if let Some(from) = at {
                let from = self.view.goals[from].id.map(|_| from);
                let goals = self.goal_indices();
                let target = if goals.contains(&grab.target) {
                    grab.target
                } else {
                    goals.first().copied().unwrap_or(0)
                };
                if !goals.is_empty() {
                    self.grab = Some(Grab {
                        from,
                        target,
                        ..grab
                    });
                }
            }
        }
        self.clamp();
    }

    fn clamp(&mut self) {
        self.selected = self.selected.min(self.rows().len().saturating_sub(1));
    }

    /// The indices of the real goals (not the group `no goal`).
    fn goal_indices(&self) -> Vec<usize> {
        (0..self.view.goals.len())
            .filter(|&g| self.view.goals[g].id.is_some())
            .collect()
    }

    /// `true` while a text line takes every key.
    pub fn editing(&self) -> bool {
        self.prompt.is_some()
    }

    /// `true` to quit.
    pub fn key(&mut self, key: Key) -> bool {
        if self.prompt.is_some() {
            self.prompt_key(key);
            return false;
        }
        if self.grab.is_some() {
            self.grab_key(key);
            return false;
        }
        self.message = None;
        match key {
            Key::Quit | Key::Esc => return true,
            Key::Down => {
                self.selected += 1;
                self.clamp();
            }
            Key::Up => self.selected = self.selected.saturating_sub(1),
            Key::Enter => self.fold(),
            Key::Char(' ') => self.toggle_mark(),
            Key::Char('m') => self.grab_selected(),
            Key::Char('n') => {
                self.prompt = Some(NewGoal {
                    name: None,
                    draft: String::new(),
                })
            }
            _ => {}
        }
        false
    }

    /// `space`: mark or unmark the feature under the cursor. A goal or a slice row does nothing.
    fn toggle_mark(&mut self) {
        let Some(&Row::Epic(g, i)) = self.rows().get(self.selected) else {
            return;
        };
        let id = self.view.goals[g].epics[i].id;
        if !self.marked.remove(&id) {
            self.marked.insert(id);
        }
    }

    /// `m`: grab the feature under the cursor (or the feature the cursor is in).
    fn grab_selected(&mut self) {
        let Some(&row) = self.rows().get(self.selected) else {
            return;
        };
        let (Row::Epic(g, i) | Row::Story(g, i, _)) = row else {
            self.message = Some("m grabs a feature: put the cursor on one".into());
            return;
        };
        let goals = self.goal_indices();
        if goals.is_empty() {
            self.message = Some("no goal yet: n makes one".into());
            return;
        }
        let epic = &self.view.goals[g].epics[i];
        let from = self.view.goals[g].id.map(|_| g);
        // Start on the goal it is in; a feature without one starts on the first goal.
        let target = from.unwrap_or(goals[0]);
        self.grab = Some(Grab {
            feature: epic.id,
            reference: epic.reference.clone(),
            from,
            target,
        });
    }

    fn grab_key(&mut self, key: Key) {
        let goals = self.goal_indices();
        let Some(grab) = self.grab.as_mut() else {
            return;
        };
        let at = goals.iter().position(|&g| g == grab.target).unwrap_or(0);
        match key {
            Key::Esc => self.grab = None,
            Key::Down if !goals.is_empty() => grab.target = goals[(at + 1) % goals.len()],
            Key::Up if !goals.is_empty() => {
                grab.target = goals[(at + goals.len() - 1) % goals.len()]
            }
            Key::Enter => {
                let grab = grab.clone();
                self.drop_grab(grab);
            }
            _ => {}
        }
    }

    /// `enter` on a grab: one update of `goal_id`, or nothing when the goal is the one it is in.
    fn drop_grab(&mut self, grab: Grab) {
        let goal = &self.view.goals[grab.target];
        let Some(goal_id) = goal.id else {
            self.grab = None;
            return;
        };
        if grab.from == Some(grab.target) {
            self.message = Some(format!(
                "{} is already in goal {goal_id}: nothing written",
                grab.reference
            ));
            self.grab = None;
            return;
        }
        let name = goal.name.clone();
        let result = match self.writer.as_mut() {
            Some(w) => w.put_in_goal(grab.feature, goal_id, grab.from.is_some()),
            None => Err(anyhow::anyhow!("this pane is read-only (--demo)")),
        };
        self.message = Some(match result {
            Ok(()) => {
                // Show it at once; the 2 s reload makes it the stored state.
                self.apply_move(grab.feature, grab.target);
                format!("{} moved to goal {goal_id} {name}", grab.reference)
            }
            Err(e) => format!("not moved: {e:#}"),
        });
        self.grab = None;
    }

    /// Move the epic between groups in the view, keeping the selection on it.
    fn apply_move(&mut self, feature: i64, to: usize) {
        let mut taken = None;
        for goal in &mut self.view.goals {
            if let Some(p) = goal.epics.iter().position(|e| e.id == feature) {
                taken = Some(goal.epics.remove(p));
            }
        }
        if let Some(epic) = taken {
            self.view.goals[to].epics.push(epic);
            self.view.goals[to].epics.sort_by_key(|e| e.id);
        }
        // The group `no goal` is shown only while it has a feature.
        self.view
            .goals
            .retain(|g| g.id.is_some() || !g.epics.is_empty());
        self.selected = self
            .rows()
            .iter()
            .position(
                |r| matches!(*r, Row::Epic(g, i) if self.view.goals[g].epics[i].id == feature),
            )
            .unwrap_or(0);
    }

    fn prompt_key(&mut self, key: Key) {
        let Some(p) = self.prompt.as_mut() else {
            return;
        };
        match key {
            Key::Esc => self.prompt = None,
            Key::Backspace => {
                p.draft.pop();
            }
            Key::Char(c) => p.draft.push(c),
            Key::Enter => {
                let text = p.draft.trim().to_owned();
                if text.is_empty() {
                    return;
                }
                match p.name.take() {
                    None => {
                        p.name = Some(text);
                        p.draft.clear();
                    }
                    Some(name) => {
                        self.prompt = None;
                        self.create_goal(&name, &text);
                    }
                }
            }
            _ => {}
        }
    }

    fn create_goal(&mut self, name: &str, demo: &str) {
        let features: Vec<i64> = self.marked.iter().copied().collect();
        let result = match self.writer.as_mut() {
            Some(w) => w.new_goal(name, demo, &features),
            None => Err(anyhow::anyhow!("this pane is read-only (--demo)")),
        };
        self.message = Some(match result {
            Ok(id) => {
                // Show it before the reload: the marked features leave their groups for it.
                let mut epics = Vec::new();
                for goal in &mut self.view.goals {
                    let (moved, kept) = std::mem::take(&mut goal.epics)
                        .into_iter()
                        .partition(|e| self.marked.contains(&e.id));
                    goal.epics = kept;
                    epics.extend(moved);
                }
                epics.sort_by_key(|e| e.id);
                self.marked.clear();
                self.view
                    .goals
                    .retain(|g| g.id.is_some() || !g.epics.is_empty());
                let at = self
                    .view
                    .goals
                    .iter()
                    .take_while(|g| g.id.is_some())
                    .count();
                self.view.goals.insert(
                    at,
                    GoalNode {
                        id: Some(id),
                        name: name.to_owned(),
                        demo: demo.to_owned(),
                        state: "open".into(),
                        epics,
                    },
                );
                self.clamp();
                format!("goal {id} {name} made")
            }
            // Nothing was written and the marks stay, so the owner can fix it and try again.
            Err(e) => format!("no goal made, nothing written: {e:#}"),
        });
    }

    /// Fold or unfold the goal or epic the selection is on (or in).
    fn fold(&mut self) {
        let Some(&row) = self.rows().get(self.selected) else {
            return;
        };
        let (key, to) = match row {
            Row::Goal(g) => (self.view.goals[g].key(), Row::Goal(g)),
            Row::Epic(g, i) | Row::Story(g, i, _) => (
                self.view.goals[g].epics[i].reference.clone(),
                Row::Epic(g, i),
            ),
        };
        if !self.folded.remove(&key) {
            self.folded.insert(key);
        }
        // A row that was selected may be gone: the selection goes to its parent.
        self.selected = self.rows().iter().position(|x| *x == to).unwrap_or(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Records the writes; `fail` makes every write an error.
    #[derive(Default)]
    struct Log {
        puts: Vec<(i64, i64, bool)>,
        goals: Vec<(String, String, Vec<i64>)>,
        fail: bool,
        /// A feature that may not move: the whole call is refused.
        stuck: Option<i64>,
    }
    struct Fake(Rc<RefCell<Log>>);
    impl Writer for Fake {
        fn put_in_goal(&mut self, f: i64, g: i64, has: bool) -> anyhow::Result<()> {
            let mut l = self.0.borrow_mut();
            if l.fail {
                anyhow::bail!("refused");
            }
            l.puts.push((f, g, has));
            Ok(())
        }
        fn new_goal(&mut self, name: &str, demo: &str, fs: &[i64]) -> anyhow::Result<i64> {
            let mut l = self.0.borrow_mut();
            if l.fail {
                anyhow::bail!("a goal named {name:?} exists");
            }
            if let Some(f) = l.stuck.filter(|f| fs.contains(f)) {
                anyhow::bail!("feature {f} is dropped; it has no goal");
            }
            l.goals.push((name.into(), demo.into(), fs.to_vec()));
            Ok(9)
        }
    }

    fn app() -> (PlanApp, Rc<RefCell<Log>>) {
        let log = Rc::new(RefCell::new(Log::default()));
        (
            PlanApp::new(demo::plan()).with_writer(Box::new(Fake(log.clone()))),
            log,
        )
    }

    /// Put the selection on the epic with this reference.
    fn select(app: &mut PlanApp, reference: &str) {
        app.selected = app
            .rows()
            .iter()
            .position(|r| matches!(*r, Row::Epic(g, i) if app.view.goals[g].epics[i].reference == reference))
            .unwrap();
    }

    fn type_text(app: &mut PlanApp, s: &str) {
        for c in s.chars() {
            app.key(Key::Char(c));
        }
    }

    #[test]
    fn rows_list_each_goal_then_its_epics_then_their_stories() {
        let app = PlanApp::new(demo::plan());
        let rows = app.rows();
        assert_eq!(rows[0], Row::Goal(0));
        assert_eq!(rows[1], Row::Epic(0, 0));
        assert_eq!(rows[2], Row::Story(0, 0, 0));
        assert_eq!(rows[5], Row::Story(0, 0, 3));
        assert!(
            matches!(rows.last(), Some(Row::Epic(g, _)) if app.view.goals[*g].id.is_none()),
            "the group no goal is last"
        );
    }

    #[test]
    fn enter_folds_an_epic_or_a_goal_and_the_selection_goes_to_it() {
        let mut app = PlanApp::new(demo::plan());
        let all = app.rows().len();
        app.selected = 3;
        assert!(matches!(app.rows()[3], Row::Story(0, 0, 1)));
        app.key(Key::Enter);
        assert_eq!(app.rows().len(), all - 4, "demo#20 is folded");
        assert_eq!(app.rows()[app.selected], Row::Epic(0, 0));
        app.key(Key::Enter);
        assert_eq!(app.rows().len(), all, "and unfolded again");
        app.selected = 0;
        app.key(Key::Enter);
        assert_eq!(app.rows()[0], Row::Goal(0));
        assert!(app.rows().len() < all - 4, "the goal folds its epics");
    }

    #[test]
    fn selection_stays_inside_the_rows_and_new_data_keeps_the_folds() {
        let mut app = PlanApp::new(demo::plan());
        let all = app.rows().len();
        for _ in 0..40 {
            app.key(Key::Down);
        }
        assert_eq!(app.selected, all - 1);
        select(&mut app, "demo#20");
        app.key(Key::Enter);
        app.set_data(demo::plan());
        assert_eq!(
            app.rows().len(),
            all - 4,
            "demo#20 stays folded after a reload"
        );
        assert!(app.key(Key::Quit));
    }

    #[test]
    fn an_empty_plan_has_no_rows_and_keys_do_not_panic() {
        let mut app = PlanApp::new(PlanView::default());
        for k in [Key::Down, Key::Enter, Key::Char('m')] {
            app.key(k);
        }
        assert!(app.rows().is_empty());
        assert!(app.grab.is_none());
    }

    #[test]
    fn a_move_writes_the_feature_into_the_chosen_goal() {
        let (mut app, log) = app();
        select(&mut app, "demo#23");
        app.key(Key::Char('m'));
        let grab = app.grab.clone().unwrap();
        assert_eq!(grab.from, None, "demo#23 has no goal");
        assert_eq!(grab.target, 0, "it starts on the first goal");
        app.key(Key::Down);
        assert_eq!(app.grab.as_ref().unwrap().target, 1);
        app.key(Key::Enter);
        assert_eq!(log.borrow().puts, [(23, 2, false)], "add: it had no goal");
        assert!(app.grab.is_none());
        let g2 = app.view.goals.iter().find(|g| g.id == Some(2)).unwrap();
        assert!(g2.epics.iter().any(|e| e.id == 23), "shown at once");
        assert!(
            matches!(app.rows()[app.selected], Row::Epic(g, i) if app.view.goals[g].epics[i].id == 23)
        );
    }

    #[test]
    fn a_feature_that_has_a_goal_is_moved_not_added() {
        let (mut app, log) = app();
        select(&mut app, "demo#20");
        app.key(Key::Char('m'));
        app.key(Key::Down);
        app.key(Key::Enter);
        assert_eq!(log.borrow().puts, [(20, 2, true)]);
    }

    #[test]
    fn cancel_and_the_same_goal_write_nothing() {
        let (mut app, log) = app();
        select(&mut app, "demo#20");
        let before = app.view.clone();
        app.key(Key::Char('m'));
        app.key(Key::Down);
        app.key(Key::Esc);
        assert!(app.grab.is_none());
        app.key(Key::Char('m'));
        app.key(Key::Enter);
        assert!(app.message.as_deref().unwrap().contains("nothing written"));
        assert!(log.borrow().puts.is_empty());
        assert_eq!(app.view, before);
    }

    #[test]
    fn a_refused_write_leaves_the_view_alone_and_says_why() {
        let (mut app, log) = app();
        log.borrow_mut().fail = true;
        select(&mut app, "demo#23");
        let before = app.view.clone();
        app.key(Key::Char('m'));
        app.key(Key::Enter);
        assert!(
            app.message
                .as_deref()
                .unwrap()
                .starts_with("not moved: refused")
        );
        assert_eq!(app.view, before);
    }

    #[test]
    fn m_needs_a_feature_and_a_goal_and_a_pane_without_writer_is_read_only() {
        let (mut app, _) = app();
        app.selected = 0;
        app.key(Key::Char('m'));
        assert!(app.grab.is_none(), "the cursor is on a goal");
        let mut ro = PlanApp::new(demo::plan());
        select(&mut ro, "demo#23");
        ro.key(Key::Char('m'));
        ro.key(Key::Enter);
        assert!(ro.message.as_deref().unwrap().contains("read-only"));
        let mut none = PlanApp::new(PlanView {
            goals: vec![GoalNode {
                id: None,
                name: "no goal".into(),
                demo: String::new(),
                state: "open".into(),
                epics: demo::plan().goals.pop().unwrap().epics,
            }],
        });
        none.selected = 1;
        none.key(Key::Char('m'));
        assert!(none.grab.is_none());
        assert!(none.message.as_deref().unwrap().contains("n makes one"));
    }

    #[test]
    fn n_asks_name_then_demo_and_esc_makes_nothing() {
        let (mut app, log) = app();
        app.key(Key::Char('n'));
        assert!(app.editing());
        type_text(&mut app, "ship VAT");
        app.key(Key::Backspace);
        app.key(Key::Enter);
        assert_eq!(
            app.prompt.as_ref().unwrap().name.as_deref(),
            Some("ship VA")
        );
        type_text(&mut app, "invoices show VAT");
        app.key(Key::Enter);
        assert!(!app.editing());
        assert_eq!(
            log.borrow().goals,
            [("ship VA".to_owned(), "invoices show VAT".to_owned(), vec![])]
        );
        assert!(app.view.goals.iter().any(|g| g.id == Some(9)));
        app.key(Key::Char('n'));
        type_text(&mut app, "x");
        app.key(Key::Esc);
        assert!(!app.editing());
        assert_eq!(log.borrow().goals.len(), 1, "esc made nothing");
        app.key(Key::Char('n'));
        app.key(Key::Enter);
        assert!(app.editing(), "an empty line is not taken");
    }

    #[test]
    fn a_goal_that_was_refused_is_not_added_to_the_view() {
        let (mut app, log) = app();
        log.borrow_mut().fail = true;
        let before = app.view.clone();
        app.key(Key::Char('n'));
        type_text(&mut app, "a");
        app.key(Key::Enter);
        type_text(&mut app, "b");
        app.key(Key::Enter);
        assert!(app.message.as_deref().unwrap().starts_with("no goal made"));
        assert_eq!(app.view, before);
    }

    fn goal_of(app: &PlanApp, feature: i64) -> Option<i64> {
        app.view
            .goals
            .iter()
            .find(|g| g.epics.iter().any(|e| e.id == feature))
            .and_then(|g| g.id)
    }

    fn make_goal(app: &mut PlanApp) {
        app.key(Key::Char('n'));
        type_text(app, "ship it");
        app.key(Key::Enter);
        type_text(app, "it ships");
        app.key(Key::Enter);
    }

    #[test]
    fn space_marks_and_unmarks_a_feature_and_ignores_goal_and_slice_rows() {
        let (mut app, _) = app();
        app.selected = 0;
        app.key(Key::Char(' '));
        assert!(app.marked.is_empty(), "a goal row");
        app.selected = 2;
        assert!(matches!(app.rows()[2], Row::Story(..)));
        app.key(Key::Char(' '));
        assert!(app.marked.is_empty(), "a slice row");
        select(&mut app, "demo#20");
        app.key(Key::Char(' '));
        select(&mut app, "demo#23");
        app.key(Key::Char(' '));
        assert_eq!(app.marked.iter().copied().collect::<Vec<_>>(), [20, 23]);
        app.key(Key::Char(' '));
        assert_eq!(app.marked.iter().copied().collect::<Vec<_>>(), [20]);
        select(&mut app, "demo#20");
        let rows = app.rows().len();
        app.key(Key::Enter);
        assert!(app.rows().len() < rows, "enter still folds");
    }

    #[test]
    fn n_with_marked_features_makes_the_goal_with_them_and_clears_the_marks() {
        let (mut app, log) = app();
        select(&mut app, "demo#20");
        app.key(Key::Char(' '));
        select(&mut app, "demo#23");
        app.key(Key::Char(' '));
        make_goal(&mut app);
        assert_eq!(
            log.borrow().goals,
            [("ship it".to_owned(), "it ships".to_owned(), vec![20, 23])]
        );
        assert!(app.marked.is_empty());
        assert_eq!(goal_of(&app, 20), Some(9));
        assert_eq!(goal_of(&app, 23), Some(9));
    }

    #[test]
    fn n_with_nothing_marked_makes_an_empty_goal() {
        let (mut app, log) = app();
        make_goal(&mut app);
        assert_eq!(
            log.borrow().goals,
            [("ship it".to_owned(), "it ships".to_owned(), vec![])]
        );
        let g = app.view.goals.iter().find(|g| g.id == Some(9)).unwrap();
        assert!(g.epics.is_empty());
    }

    #[test]
    fn cancelling_the_prompt_writes_nothing_and_keeps_the_marks() {
        let (mut app, log) = app();
        select(&mut app, "demo#23");
        app.key(Key::Char(' '));
        let before = app.view.clone();
        app.key(Key::Char('n'));
        type_text(&mut app, "ship it");
        app.key(Key::Enter);
        app.key(Key::Esc);
        assert!(!app.editing());
        assert!(log.borrow().goals.is_empty());
        assert_eq!(app.marked.iter().copied().collect::<Vec<_>>(), [23]);
        assert_eq!(app.view, before);
    }

    #[test]
    fn one_feature_that_cannot_move_stops_everything_and_the_pane_says_why() {
        let (mut app, log) = app();
        log.borrow_mut().stuck = Some(23);
        select(&mut app, "demo#20");
        app.key(Key::Char(' '));
        select(&mut app, "demo#23");
        app.key(Key::Char(' '));
        let before = app.view.clone();
        make_goal(&mut app);
        let m = app.message.as_deref().unwrap();
        assert!(
            m.contains("nothing written") && m.contains("feature 23 is dropped"),
            "{m}"
        );
        assert!(log.borrow().goals.is_empty());
        assert_eq!(app.view, before, "no goal appears in the view");
        assert_eq!(app.marked.len(), 2, "the marks stay");
    }

    #[test]
    fn marks_of_features_that_vanish_on_refresh_are_dropped() {
        let (mut app, _) = app();
        select(&mut app, "demo#20");
        app.key(Key::Char(' '));
        select(&mut app, "demo#23");
        app.key(Key::Char(' '));
        let mut view = demo::plan();
        for g in &mut view.goals {
            g.epics.retain(|e| e.id != 23);
        }
        app.set_data(view);
        assert_eq!(app.marked.iter().copied().collect::<Vec<_>>(), [20]);
    }

    #[test]
    fn the_read_only_pane_keeps_the_marks_when_a_goal_is_refused() {
        let mut ro = PlanApp::new(demo::plan());
        select(&mut ro, "demo#23");
        ro.key(Key::Char(' '));
        make_goal(&mut ro);
        assert!(ro.message.as_deref().unwrap().contains("read-only"));
        assert_eq!(ro.marked.len(), 1);
    }
}
