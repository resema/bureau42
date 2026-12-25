//! The plan pane's data (U9): the features as epics, each with its slices from
//! Cut as stories, and the pane's own state (selection, folded epics).
//!
//! The roadmap with time estimates is not here: UI design Q3 B puts it after G3.
//!
//! `ASSUMPTION`: a slice has no stored size (`slices.toml` and the `slices`
//! table have none), so a story shows how many paths it touches instead.

use crate::model::Key;
use crate::render::{BLUE, DIM, GREEN, RED, YELLOW};
use ratatui::style::Color;
use std::collections::HashSet;

/// Every epic, in issue order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlanView {
    pub epics: Vec<Epic>,
}

/// One feature.
#[derive(Debug, Clone, PartialEq)]
pub struct Epic {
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
            "planned" | "built" | "accepted" => ("■", GREEN),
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
    Epic(usize),
    Story(usize, usize),
}

/// The pane: the data, the selection, and which epics are folded.
#[derive(Debug, Clone, Default)]
pub struct PlanApp {
    pub view: PlanView,
    pub selected: usize,
    folded: HashSet<String>,
    pub message: Option<String>,
}

impl PlanApp {
    pub fn new(view: PlanView) -> PlanApp {
        PlanApp {
            view,
            ..Default::default()
        }
    }

    pub fn is_folded(&self, epic: &Epic) -> bool {
        self.folded.contains(&epic.reference)
    }

    /// The lines on screen: each epic, and its stories unless it is folded.
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for (i, e) in self.view.epics.iter().enumerate() {
            rows.push(Row::Epic(i));
            if !self.is_folded(e) {
                rows.extend((0..e.stories.len()).map(|j| Row::Story(i, j)));
            }
        }
        rows
    }

    pub fn set_data(&mut self, view: PlanView) {
        self.view = view;
        self.message = None;
        self.clamp();
    }

    fn clamp(&mut self) {
        self.selected = self.selected.min(self.rows().len().saturating_sub(1));
    }

    /// `true` to quit.
    pub fn key(&mut self, key: Key) -> bool {
        match key {
            Key::Quit | Key::Esc => return true,
            Key::Down => {
                self.selected += 1;
                self.clamp();
            }
            Key::Up => self.selected = self.selected.saturating_sub(1),
            Key::Enter | Key::Char(' ') => self.fold(),
            _ => {}
        }
        false
    }

    /// Fold or unfold the epic the selection is on (or in).
    fn fold(&mut self) {
        let Some(&row) = self.rows().get(self.selected) else {
            return;
        };
        let (Row::Epic(i) | Row::Story(i, _)) = row;
        let epic = &self.view.epics[i];
        let r = epic.reference.clone();
        if !self.folded.remove(&r) {
            self.folded.insert(r);
        }
        // A story that was selected is gone: the selection goes to its epic.
        let at = self
            .rows()
            .iter()
            .position(|x| *x == Row::Epic(i))
            .unwrap_or(0);
        self.selected = at;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    #[test]
    fn rows_list_each_epic_then_its_stories() {
        let app = PlanApp::new(demo::plan());
        let rows = app.rows();
        assert_eq!(rows[0], Row::Epic(0));
        assert_eq!(rows[1], Row::Story(0, 0));
        assert_eq!(rows[4], Row::Story(0, 3));
        assert_eq!(rows[5], Row::Epic(1));
        assert_eq!(rows.len(), 5 + 3);
    }

    #[test]
    fn enter_and_space_fold_an_epic_and_move_the_selection_to_it() {
        let mut app = PlanApp::new(demo::plan());
        app.key(Key::Down);
        app.key(Key::Down);
        assert_eq!(app.rows()[app.selected], Row::Story(0, 1));
        app.key(Key::Enter);
        assert_eq!(app.rows().len(), 4, "demo#20 is folded");
        assert_eq!(app.rows()[app.selected], Row::Epic(0));
        app.key(Key::Char(' '));
        assert_eq!(app.rows().len(), 8, "and unfolded again");
    }

    #[test]
    fn selection_stays_inside_the_rows_and_new_data_keeps_the_folds() {
        let mut app = PlanApp::new(demo::plan());
        for _ in 0..40 {
            app.key(Key::Down);
        }
        assert_eq!(app.selected, 7);
        app.selected = 0;
        app.key(Key::Enter);
        app.set_data(demo::plan());
        assert_eq!(app.rows().len(), 4, "demo#20 stays folded after a reload");
        assert!(app.key(Key::Quit));
    }

    #[test]
    fn an_empty_plan_has_no_rows_and_keys_do_not_panic() {
        let mut app = PlanApp::new(PlanView::default());
        app.key(Key::Down);
        app.key(Key::Enter);
        assert!(app.rows().is_empty());
    }
}
