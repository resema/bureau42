//! The plan pane's data (U9, G4 B6): the milestones, each with its features, each with its
//! stories from Cut, and the pane's own state (selection, folds, a move, a new milestone).
//!
//! The roadmap with time estimates is not here: UI design Q3 B puts it after G3.
//!
//! `ASSUMPTION`: a story has no stored size (`stories.toml` and the `stories`
//! table have none), so a story shows how many paths it touches instead.
//!
//! Owner decision 2026-12-25 (G4 B6): features without a milestone sit in a last group `no
//! milestone`, shown only while it has a feature. `space` marks features; `n` makes a milestone
//! with the marked ones, in one transaction.
//!
//! `ASSUMPTION` (G4 B6): a move only goes to a milestone that exists, and the pane does not take a
//! feature out of its milestone (the CLI has no such command either, `b42 milestone` has `add` and
//! `move`).

use crate::model::Key;
use crate::render::{BLUE, DIM, GREEN, RED, YELLOW};
use ratatui::style::Color;
use std::collections::{BTreeSet, HashSet};

/// Every milestone, in number order, then the features without one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlanView {
    pub milestones: Vec<MilestoneNode>,
}

impl PlanView {
    /// Every feature, milestone by milestone.
    pub fn features(&self) -> impl Iterator<Item = &Feature> {
        self.milestones.iter().flat_map(|g| g.features.iter())
    }
}

/// A milestone with its features. `id` is `None` for the group `no milestone`.
#[derive(Debug, Clone, PartialEq)]
pub struct MilestoneNode {
    pub id: Option<i64>,
    pub name: String,
    pub demo: String,
    /// `open` or `closed`.
    pub state: String,
    pub features: Vec<Feature>,
}

impl MilestoneNode {
    pub fn accepted(&self) -> usize {
        self.features
            .iter()
            .filter(|e| e.state == "accepted")
            .count()
    }

    fn key(&self) -> String {
        match self.id {
            Some(id) => format!("milestone {id}"),
            None => "no milestone".to_owned(),
        }
    }
}

/// One feature.
#[derive(Debug, Clone, PartialEq)]
pub struct Feature {
    /// The feature's row id, what the move writes to.
    pub id: i64,
    /// The GitHub issue number: `F54`.
    pub issue: i32,
    pub reference: String,
    pub title: String,
    /// The feature's state as stored.
    pub state: String,
    pub stories: Vec<Story>,
}

/// One story of the feature's plan.
#[derive(Debug, Clone, PartialEq)]
pub struct Story {
    pub id: String,
    /// Its number in the plan (ADR-0020): `F54.2`.
    pub n: i32,
    pub title: String,
    /// The stories it comes after.
    pub after: Vec<String>,
    pub paths: usize,
    pub state: String,
}

impl Feature {
    /// The marker and colour of the feature's state.
    pub fn mark(&self) -> (&'static str, Color) {
        match self.state.as_str() {
            "accepted" => ("■", GREEN),
            "built" => ("■", BLUE),
            "planned" => ("■", GREEN),
            // The owner's touches: the intent (T1) and the stories (T2).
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
    Milestone(usize),
    Feature(usize, usize),
    Story(usize, usize, usize),
}

/// The writes of the pane. In the binary these are `b42_feature::milestone`, the calls of `b42
/// milestone`.
pub trait Writer {
    /// Put `feature` in `milestone`: `add` when it has none, `move` when it has one.
    fn put_in_milestone(
        &mut self,
        feature: i64,
        milestone: i64,
        has_milestone: bool,
    ) -> anyhow::Result<()>;
    /// Make a milestone and put `features` in it, all or nothing; returns its number. Only the
    /// milestone is made when `features` is empty.
    fn new_milestone(&mut self, name: &str, demo: &str, features: &[i64]) -> anyhow::Result<i64>;
}

/// A feature grabbed with `m`, and the milestone `j`/`k` have chosen for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Grab {
    pub feature: i64,
    pub reference: String,
    /// The milestone it is in now (an index into `view.milestones`), if any.
    pub from: Option<usize>,
    /// The chosen milestone (an index into `view.milestones`).
    pub target: usize,
}

/// The prompt of `n` on the last line.
#[derive(Debug, Clone, PartialEq)]
pub struct NewMilestone {
    /// `Some` once the name is confirmed: the prompt now asks for the demo sentence.
    pub name: Option<String>,
    pub draft: String,
}

/// The pane: the data, the selection, and which milestones and features are folded.
#[derive(Default)]
pub struct PlanApp {
    pub view: PlanView,
    pub selected: usize,
    folded: HashSet<String>,
    pub message: Option<String>,
    pub grab: Option<Grab>,
    pub prompt: Option<NewMilestone>,
    /// The features marked with `space` (ids), which `n` puts in the new milestone.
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

    /// A pane that writes through `writer`; without one a move or a new milestone says it is
    /// read-only.
    pub fn with_writer(mut self, writer: Box<dyn Writer>) -> PlanApp {
        self.writer = Some(writer);
        self
    }

    pub fn is_folded(&self, key: &str) -> bool {
        self.folded.contains(key)
    }

    pub fn is_milestone_folded(&self, milestone: &MilestoneNode) -> bool {
        self.is_folded(&milestone.key())
    }

    /// The lines on screen: each milestone, its features, their stories, unless folded.
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for (g, milestone) in self.view.milestones.iter().enumerate() {
            rows.push(Row::Milestone(g));
            if self.is_milestone_folded(milestone) {
                continue;
            }
            for (i, e) in milestone.features.iter().enumerate() {
                rows.push(Row::Feature(g, i));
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
        let ids: HashSet<i64> = self.view.features().map(|e| e.id).collect();
        self.marked.retain(|id| ids.contains(id));
        // A grab follows its feature across a reload; if the feature or the milestone is gone it
        // ends.
        if let Some(grab) = self.grab.take() {
            let at = self
                .view
                .milestones
                .iter()
                .enumerate()
                .find_map(|(g, milestone)| {
                    milestone
                        .features
                        .iter()
                        .any(|e| e.id == grab.feature)
                        .then_some(g)
                });
            if let Some(from) = at {
                let from = self.view.milestones[from].id.map(|_| from);
                let milestones = self.milestone_indices();
                let target = if milestones.contains(&grab.target) {
                    grab.target
                } else {
                    milestones.first().copied().unwrap_or(0)
                };
                if !milestones.is_empty() {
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

    /// The indices of the real milestones (not the group `no milestone`).
    fn milestone_indices(&self) -> Vec<usize> {
        (0..self.view.milestones.len())
            .filter(|&g| self.view.milestones[g].id.is_some())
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
                self.prompt = Some(NewMilestone {
                    name: None,
                    draft: String::new(),
                })
            }
            _ => {}
        }
        false
    }

    /// `space`: mark or unmark the feature under the cursor. A milestone or a story row does
    /// nothing.
    fn toggle_mark(&mut self) {
        let Some(&Row::Feature(g, i)) = self.rows().get(self.selected) else {
            return;
        };
        let id = self.view.milestones[g].features[i].id;
        if !self.marked.remove(&id) {
            self.marked.insert(id);
        }
    }

    /// `m`: grab the feature under the cursor (or the feature the cursor is in).
    fn grab_selected(&mut self) {
        let Some(&row) = self.rows().get(self.selected) else {
            return;
        };
        let (Row::Feature(g, i) | Row::Story(g, i, _)) = row else {
            self.message = Some("m grabs a feature: put the cursor on one".into());
            return;
        };
        let milestones = self.milestone_indices();
        if milestones.is_empty() {
            self.message = Some("no milestone yet: n makes one".into());
            return;
        }
        let feature = &self.view.milestones[g].features[i];
        let from = self.view.milestones[g].id.map(|_| g);
        // Start on the milestone it is in; a feature without one starts on the first milestone.
        let target = from.unwrap_or(milestones[0]);
        self.grab = Some(Grab {
            feature: feature.id,
            reference: feature.reference.clone(),
            from,
            target,
        });
    }

    fn grab_key(&mut self, key: Key) {
        let milestones = self.milestone_indices();
        let Some(grab) = self.grab.as_mut() else {
            return;
        };
        let at = milestones
            .iter()
            .position(|&g| g == grab.target)
            .unwrap_or(0);
        match key {
            Key::Esc => self.grab = None,
            Key::Down if !milestones.is_empty() => {
                grab.target = milestones[(at + 1) % milestones.len()]
            }
            Key::Up if !milestones.is_empty() => {
                grab.target = milestones[(at + milestones.len() - 1) % milestones.len()]
            }
            Key::Enter => {
                let grab = grab.clone();
                self.drop_grab(grab);
            }
            _ => {}
        }
    }

    /// `enter` on a grab: one update of `milestone_id`, or nothing when the milestone is the one it
    /// is in.
    fn drop_grab(&mut self, grab: Grab) {
        let milestone = &self.view.milestones[grab.target];
        let Some(milestone_id) = milestone.id else {
            self.grab = None;
            return;
        };
        if grab.from == Some(grab.target) {
            self.message = Some(format!(
                "{} is already in milestone M{milestone_id}: nothing written",
                grab.reference
            ));
            self.grab = None;
            return;
        }
        let name = milestone.name.clone();
        let result = match self.writer.as_mut() {
            Some(w) => w.put_in_milestone(grab.feature, milestone_id, grab.from.is_some()),
            None => Err(anyhow::anyhow!("this pane is read-only (--demo)")),
        };
        self.message = Some(match result {
            Ok(()) => {
                // Show it at once; the 2 s reload makes it the stored state.
                self.apply_move(grab.feature, grab.target);
                format!("{} moved to M{milestone_id} {name}", grab.reference)
            }
            Err(e) => format!("not moved: {e:#}"),
        });
        self.grab = None;
    }

    /// Move the feature between groups in the view, keeping the selection on it.
    fn apply_move(&mut self, feature: i64, to: usize) {
        let mut taken = None;
        for milestone in &mut self.view.milestones {
            if let Some(p) = milestone.features.iter().position(|e| e.id == feature) {
                taken = Some(milestone.features.remove(p));
            }
        }
        if let Some(feature) = taken {
            self.view.milestones[to].features.push(feature);
            self.view.milestones[to].features.sort_by_key(|e| e.id);
        }
        // The group `no milestone` is shown only while it has a feature.
        self.view
            .milestones
            .retain(|g| g.id.is_some() || !g.features.is_empty());
        self.selected = self
            .rows()
            .iter()
            .position(
                |r| matches!(*r, Row::Feature(g, i) if self.view.milestones[g].features[i].id == feature),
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
                        self.create_milestone(&name, &text);
                    }
                }
            }
            _ => {}
        }
    }

    fn create_milestone(&mut self, name: &str, demo: &str) {
        let features: Vec<i64> = self.marked.iter().copied().collect();
        let result = match self.writer.as_mut() {
            Some(w) => w.new_milestone(name, demo, &features),
            None => Err(anyhow::anyhow!("this pane is read-only (--demo)")),
        };
        self.message = Some(match result {
            Ok(id) => {
                // Show it before the reload: the marked features leave their groups for it.
                let mut features = Vec::new();
                for milestone in &mut self.view.milestones {
                    let (moved, kept) = std::mem::take(&mut milestone.features)
                        .into_iter()
                        .partition(|e| self.marked.contains(&e.id));
                    milestone.features = kept;
                    features.extend(moved);
                }
                features.sort_by_key(|e| e.id);
                self.marked.clear();
                self.view
                    .milestones
                    .retain(|g| g.id.is_some() || !g.features.is_empty());
                let at = self
                    .view
                    .milestones
                    .iter()
                    .take_while(|g| g.id.is_some())
                    .count();
                self.view.milestones.insert(
                    at,
                    MilestoneNode {
                        id: Some(id),
                        name: name.to_owned(),
                        demo: demo.to_owned(),
                        state: "open".into(),
                        features,
                    },
                );
                self.clamp();
                format!("milestone {id} {name} made")
            }
            // Nothing was written and the marks stay, so the owner can fix it and try again.
            Err(e) => format!("no milestone made, nothing written: {e:#}"),
        });
    }

    /// Fold or unfold the milestone or feature the selection is on (or in).
    fn fold(&mut self) {
        let Some(&row) = self.rows().get(self.selected) else {
            return;
        };
        let (key, to) = match row {
            Row::Milestone(g) => (self.view.milestones[g].key(), Row::Milestone(g)),
            Row::Feature(g, i) | Row::Story(g, i, _) => (
                self.view.milestones[g].features[i].reference.clone(),
                Row::Feature(g, i),
            ),
        };
        if !self.folded.remove(&key) {
            self.folded.insert(key);
        }
        // A row that was selected may be gone: the selection goes to its parent.
        self.selected = self.rows().iter().position(|x| *x == to).unwrap_or(0);
    }
}

/// What the two panes of the Plan tab share: the one row of `plan_view`.
pub trait Shared {
    /// The id of the selected feature, if one is stored.
    fn selected(&mut self) -> anyhow::Result<Option<i64>>;
    /// Store the selected feature.
    fn select(&mut self, feature: i64) -> anyhow::Result<()>;
}

impl PlanApp {
    /// A pane that shares its selection through `shared`.
    pub fn with_shared(self, _shared: Box<dyn Shared>) -> PlanApp {
        todo!()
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
        milestones: Vec<(String, String, Vec<i64>)>,
        fail: bool,
        /// A feature that may not move: the whole call is refused.
        stuck: Option<i64>,
    }
    struct Fake(Rc<RefCell<Log>>);
    impl Writer for Fake {
        fn put_in_milestone(&mut self, f: i64, g: i64, has: bool) -> anyhow::Result<()> {
            let mut l = self.0.borrow_mut();
            if l.fail {
                anyhow::bail!("refused");
            }
            l.puts.push((f, g, has));
            Ok(())
        }
        fn new_milestone(&mut self, name: &str, demo: &str, fs: &[i64]) -> anyhow::Result<i64> {
            let mut l = self.0.borrow_mut();
            if l.fail {
                anyhow::bail!("a milestone named {name:?} exists");
            }
            if let Some(f) = l.stuck.filter(|f| fs.contains(f)) {
                anyhow::bail!("demo F{f} is dropped; it has no milestone");
            }
            l.milestones.push((name.into(), demo.into(), fs.to_vec()));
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

    /// Put the selection on the feature with this reference.
    fn select(app: &mut PlanApp, reference: &str) {
        app.selected = app
            .rows()
            .iter()
            .position(|r| matches!(*r, Row::Feature(g, i) if app.view.milestones[g].features[i].reference == reference))
            .unwrap();
    }

    fn type_text(app: &mut PlanApp, s: &str) {
        for c in s.chars() {
            app.key(Key::Char(c));
        }
    }

    #[test]
    fn rows_list_each_milestone_then_its_features_then_their_stories() {
        let app = PlanApp::new(demo::plan());
        let rows = app.rows();
        assert_eq!(rows[0], Row::Milestone(0));
        assert_eq!(rows[1], Row::Feature(0, 0));
        assert_eq!(rows[2], Row::Story(0, 0, 0));
        assert_eq!(rows[5], Row::Story(0, 0, 3));
        assert!(
            matches!(rows.last(), Some(Row::Feature(g, _)) if app.view.milestones[*g].id.is_none()),
            "the group no milestone is last"
        );
    }

    #[test]
    fn enter_folds_an_feature_or_a_milestone_and_the_selection_goes_to_it() {
        let mut app = PlanApp::new(demo::plan());
        let all = app.rows().len();
        app.selected = 3;
        assert!(matches!(app.rows()[3], Row::Story(0, 0, 1)));
        app.key(Key::Enter);
        assert_eq!(app.rows().len(), all - 4, "demo F20 is folded");
        assert_eq!(app.rows()[app.selected], Row::Feature(0, 0));
        app.key(Key::Enter);
        assert_eq!(app.rows().len(), all, "and unfolded again");
        app.selected = 0;
        app.key(Key::Enter);
        assert_eq!(app.rows()[0], Row::Milestone(0));
        assert!(
            app.rows().len() < all - 4,
            "the milestone folds its features"
        );
    }

    #[test]
    fn selection_stays_inside_the_rows_and_new_data_keeps_the_folds() {
        let mut app = PlanApp::new(demo::plan());
        let all = app.rows().len();
        for _ in 0..40 {
            app.key(Key::Down);
        }
        assert_eq!(app.selected, all - 1);
        select(&mut app, "demo F20");
        app.key(Key::Enter);
        app.set_data(demo::plan());
        assert_eq!(
            app.rows().len(),
            all - 4,
            "demo F20 stays folded after a reload"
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
    fn a_move_writes_the_feature_into_the_chosen_milestone() {
        let (mut app, log) = app();
        select(&mut app, "demo F23");
        app.key(Key::Char('m'));
        let grab = app.grab.clone().unwrap();
        assert_eq!(grab.from, None, "demo F23 has no milestone");
        assert_eq!(grab.target, 0, "it starts on the first milestone");
        app.key(Key::Down);
        assert_eq!(app.grab.as_ref().unwrap().target, 1);
        app.key(Key::Enter);
        assert_eq!(
            log.borrow().puts,
            [(23, 2, false)],
            "add: it had no milestone"
        );
        assert!(app.grab.is_none());
        let g2 = app
            .view
            .milestones
            .iter()
            .find(|g| g.id == Some(2))
            .unwrap();
        assert!(g2.features.iter().any(|e| e.id == 23), "shown at once");
        assert!(
            matches!(app.rows()[app.selected], Row::Feature(g, i) if app.view.milestones[g].features[i].id == 23)
        );
    }

    #[test]
    fn a_feature_that_has_a_milestone_is_moved_not_added() {
        let (mut app, log) = app();
        select(&mut app, "demo F20");
        app.key(Key::Char('m'));
        app.key(Key::Down);
        app.key(Key::Enter);
        assert_eq!(log.borrow().puts, [(20, 2, true)]);
    }

    #[test]
    fn cancel_and_the_same_milestone_write_nothing() {
        let (mut app, log) = app();
        select(&mut app, "demo F20");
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
        select(&mut app, "demo F23");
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
    fn m_needs_a_feature_and_a_milestone_and_a_pane_without_writer_is_read_only() {
        let (mut app, _) = app();
        app.selected = 0;
        app.key(Key::Char('m'));
        assert!(app.grab.is_none(), "the cursor is on a milestone");
        let mut ro = PlanApp::new(demo::plan());
        select(&mut ro, "demo F23");
        ro.key(Key::Char('m'));
        ro.key(Key::Enter);
        assert!(ro.message.as_deref().unwrap().contains("read-only"));
        let mut none = PlanApp::new(PlanView {
            milestones: vec![MilestoneNode {
                id: None,
                name: "no milestone".into(),
                demo: String::new(),
                state: "open".into(),
                features: demo::plan().milestones.pop().unwrap().features,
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
            log.borrow().milestones,
            [("ship VA".to_owned(), "invoices show VAT".to_owned(), vec![])]
        );
        assert!(app.view.milestones.iter().any(|g| g.id == Some(9)));
        app.key(Key::Char('n'));
        type_text(&mut app, "x");
        app.key(Key::Esc);
        assert!(!app.editing());
        assert_eq!(log.borrow().milestones.len(), 1, "esc made nothing");
        app.key(Key::Char('n'));
        app.key(Key::Enter);
        assert!(app.editing(), "an empty line is not taken");
    }

    #[test]
    fn a_milestone_that_was_refused_is_not_added_to_the_view() {
        let (mut app, log) = app();
        log.borrow_mut().fail = true;
        let before = app.view.clone();
        app.key(Key::Char('n'));
        type_text(&mut app, "a");
        app.key(Key::Enter);
        type_text(&mut app, "b");
        app.key(Key::Enter);
        assert!(
            app.message
                .as_deref()
                .unwrap()
                .starts_with("no milestone made")
        );
        assert_eq!(app.view, before);
    }

    fn milestone_of(app: &PlanApp, feature: i64) -> Option<i64> {
        app.view
            .milestones
            .iter()
            .find(|g| g.features.iter().any(|e| e.id == feature))
            .and_then(|g| g.id)
    }

    fn make_milestone(app: &mut PlanApp) {
        app.key(Key::Char('n'));
        type_text(app, "ship it");
        app.key(Key::Enter);
        type_text(app, "it ships");
        app.key(Key::Enter);
    }

    #[test]
    fn space_marks_and_unmarks_a_feature_and_ignores_milestone_and_story_rows() {
        let (mut app, _) = app();
        app.selected = 0;
        app.key(Key::Char(' '));
        assert!(app.marked.is_empty(), "a milestone row");
        app.selected = 2;
        assert!(matches!(app.rows()[2], Row::Story(..)));
        app.key(Key::Char(' '));
        assert!(app.marked.is_empty(), "a story row");
        select(&mut app, "demo F20");
        app.key(Key::Char(' '));
        select(&mut app, "demo F23");
        app.key(Key::Char(' '));
        assert_eq!(app.marked.iter().copied().collect::<Vec<_>>(), [20, 23]);
        app.key(Key::Char(' '));
        assert_eq!(app.marked.iter().copied().collect::<Vec<_>>(), [20]);
        select(&mut app, "demo F20");
        let rows = app.rows().len();
        app.key(Key::Enter);
        assert!(app.rows().len() < rows, "enter still folds");
    }

    #[test]
    fn n_with_marked_features_makes_the_milestone_with_them_and_clears_the_marks() {
        let (mut app, log) = app();
        select(&mut app, "demo F20");
        app.key(Key::Char(' '));
        select(&mut app, "demo F23");
        app.key(Key::Char(' '));
        make_milestone(&mut app);
        assert_eq!(
            log.borrow().milestones,
            [("ship it".to_owned(), "it ships".to_owned(), vec![20, 23])]
        );
        assert!(app.marked.is_empty());
        assert_eq!(milestone_of(&app, 20), Some(9));
        assert_eq!(milestone_of(&app, 23), Some(9));
    }

    #[test]
    fn n_with_nothing_marked_makes_an_empty_milestone() {
        let (mut app, log) = app();
        make_milestone(&mut app);
        assert_eq!(
            log.borrow().milestones,
            [("ship it".to_owned(), "it ships".to_owned(), vec![])]
        );
        let g = app
            .view
            .milestones
            .iter()
            .find(|g| g.id == Some(9))
            .unwrap();
        assert!(g.features.is_empty());
    }

    #[test]
    fn cancelling_the_prompt_writes_nothing_and_keeps_the_marks() {
        let (mut app, log) = app();
        select(&mut app, "demo F23");
        app.key(Key::Char(' '));
        let before = app.view.clone();
        app.key(Key::Char('n'));
        type_text(&mut app, "ship it");
        app.key(Key::Enter);
        app.key(Key::Esc);
        assert!(!app.editing());
        assert!(log.borrow().milestones.is_empty());
        assert_eq!(app.marked.iter().copied().collect::<Vec<_>>(), [23]);
        assert_eq!(app.view, before);
    }

    #[test]
    fn one_feature_that_cannot_move_stops_everything_and_the_pane_says_why() {
        let (mut app, log) = app();
        log.borrow_mut().stuck = Some(23);
        select(&mut app, "demo F20");
        app.key(Key::Char(' '));
        select(&mut app, "demo F23");
        app.key(Key::Char(' '));
        let before = app.view.clone();
        make_milestone(&mut app);
        let m = app.message.as_deref().unwrap();
        assert!(
            m.contains("nothing written") && m.contains("demo F23 is dropped"),
            "{m}"
        );
        assert!(log.borrow().milestones.is_empty());
        assert_eq!(app.view, before, "no milestone appears in the view");
        assert_eq!(app.marked.len(), 2, "the marks stay");
    }

    #[test]
    fn marks_of_features_that_vanish_on_refresh_are_dropped() {
        let (mut app, _) = app();
        select(&mut app, "demo F20");
        app.key(Key::Char(' '));
        select(&mut app, "demo F23");
        app.key(Key::Char(' '));
        let mut view = demo::plan();
        for g in &mut view.milestones {
            g.features.retain(|e| e.id != 23);
        }
        app.set_data(view);
        assert_eq!(app.marked.iter().copied().collect::<Vec<_>>(), [20]);
    }

    #[test]
    fn the_read_only_pane_keeps_the_marks_when_a_milestone_is_refused() {
        let mut ro = PlanApp::new(demo::plan());
        select(&mut ro, "demo F23");
        ro.key(Key::Char(' '));
        make_milestone(&mut ro);
        assert!(ro.message.as_deref().unwrap().contains("read-only"));
        assert_eq!(ro.marked.len(), 1);
    }
}
