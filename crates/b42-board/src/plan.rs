//! The data of the Plan tab (SYS-80, SYS-81, SYS-89): the roadmap, one row per milestone and the
//! columns done, now, next and later, and the selected feature both panes of the tab share.
//!
//! Nothing here is estimated. Features without a milestone sit in a last row `no milestone`, shown
//! only while it has a feature (owner decision 2026-12-25, G4 B6).

use crate::model::Key;
use b42_feature::names;
use b42_feature::roadmap::Column;
use std::time::{Duration, Instant};

/// The columns, from left to right.
pub const COLUMNS: [Column; 4] = [Column::Done, Column::Now, Column::Next, Column::Later];

/// How old the shared selection may get before a pane reads it again. With the loop's 100 ms
/// poll the other pane sees a change within 250 ms.
const SYNC: Duration = Duration::from_millis(120);

/// The word of a column.
pub fn column_name(column: Column) -> &'static str {
    match column {
        Column::Done => "done",
        Column::Now => "now",
        Column::Next => "next",
        Column::Later => "later",
    }
}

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

    /// `F20`; with the repository (`demo F20`) once the roadmap holds more than one.
    pub fn short(&self, feature: &Feature) -> String {
        let repo = |f: &Feature| f.reference.rsplit_once(' ').map(|(r, _)| r.to_owned());
        let mine = repo(feature);
        if self.features().all(|f| repo(f) == mine) {
            format!("F{}", feature.issue)
        } else {
            feature.reference.clone()
        }
    }
}

/// A milestone with its features. `id` is `None` for the row `no milestone`.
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
    /// `M1`, or `no milestone`.
    pub fn reference(&self) -> String {
        self.id
            .map_or_else(|| "no milestone".to_owned(), names::milestone)
    }

    /// The cards of one column, in the order they are shown: by place, then by number.
    pub fn cards(&self, column: Column) -> Vec<&Feature> {
        let mut cards: Vec<&Feature> = self
            .features
            .iter()
            .filter(|f| f.column == column)
            .collect();
        cards.sort_by_key(|f| (f.place, f.issue, f.id));
        cards
    }
}

/// One feature.
#[derive(Debug, Clone, PartialEq)]
pub struct Feature {
    /// The feature's row id, what `plan_view` holds.
    pub id: i64,
    /// The GitHub issue number: `F54`.
    pub issue: i32,
    pub reference: String,
    pub title: String,
    /// The feature's state as stored.
    pub state: String,
    pub column: Column,
    /// Its place in `next`, from 1, over all rows.
    pub place: Option<i64>,
    /// The day it was accepted (`We 23 Dec`).
    pub accepted_on: Option<String>,
    /// The first line of the issue body.
    pub about: String,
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
    /// How many paths it touches.
    pub paths: usize,
    pub state: String,
}

impl Feature {
    pub fn shipped(&self) -> usize {
        self.stories.iter().filter(|s| s.state == "shipped").count()
    }
}

/// What the two panes of the Plan tab share: the one row of `plan_view`.
pub trait Shared {
    /// The id of the selected feature, if one is stored.
    fn selected(&mut self) -> anyhow::Result<Option<i64>>;
    /// Store the selected feature.
    fn select(&mut self, feature: i64) -> anyhow::Result<()>;
}

/// What the planning keys write through (arc42 05 "One rule for both ways in"): one method per
/// function the commands call. An error is a refusal.
pub trait Writer {
    /// `K`.
    fn earlier(&mut self, feature: i64) -> anyhow::Result<()>;
    /// `J`.
    fn later(&mut self, feature: i64) -> anyhow::Result<()>;
    /// `p` in `next`.
    fn park(&mut self, feature: i64) -> anyhow::Result<()>;
    /// `p` in `later`.
    fn release(&mut self, feature: i64) -> anyhow::Result<()>;
    /// `m` on a feature without a milestone.
    fn add(&mut self, milestone: i64, feature: i64) -> anyhow::Result<()>;
    /// `m` from one milestone to another.
    fn move_to(&mut self, milestone: i64, feature: i64) -> anyhow::Result<()>;
    /// `m` from the last milestone to none.
    fn remove(&mut self, feature: i64) -> anyhow::Result<()>;
    /// `n`.
    fn new_milestone(&mut self, name: &str, demo: &str) -> anyhow::Result<()>;
    /// `i`: the selected feature, whose repository takes the idea, and its milestone.
    fn new_idea(
        &mut self,
        feature: Option<i64>,
        milestone: Option<i64>,
        text: &str,
    ) -> anyhow::Result<()>;
}

/// The repository (`owner/name`) a new idea goes to: the selected feature's, else the only
/// registered one, else a refusal.
pub async fn idea_repo(pool: &sqlx::PgPool, feature: Option<i64>) -> anyhow::Result<String> {
    todo!()
}

impl PlanApp {
    /// A pane whose planning keys write through `writer`.
    pub fn with_writer(self, writer: Box<dyn Writer>) -> PlanApp {
        todo!()
    }
}

/// Where a card stands: row, column and position in its cell.
#[derive(Clone, Copy)]
struct At {
    row: usize,
    column: usize,
    feature: i64,
}

/// The state of a pane of the Plan tab: the data and the selection.
#[derive(Default)]
pub struct PlanApp {
    pub view: PlanView,
    selected: Option<i64>,
    pub message: Option<String>,
    shared: Option<Box<dyn Shared>>,
    read_at: Option<Instant>,
}

impl PlanApp {
    pub fn new(view: PlanView) -> PlanApp {
        PlanApp {
            view,
            ..Default::default()
        }
    }

    /// A pane that shares its selection through `shared`.
    pub fn with_shared(mut self, shared: Box<dyn Shared>) -> PlanApp {
        self.shared = Some(shared);
        self.read();
        self
    }

    pub fn set_data(&mut self, view: PlanView) {
        self.view = view;
        self.message = None;
    }

    /// Every card, row by row and column by column.
    fn places(&self) -> Vec<At> {
        let mut places = Vec::new();
        for (row, milestone) in self.view.milestones.iter().enumerate() {
            for (column, &c) in COLUMNS.iter().enumerate() {
                places.extend(milestone.cards(c).iter().map(|f| At {
                    row,
                    column,
                    feature: f.id,
                }));
            }
        }
        places
    }

    /// The selected card. Without a stored one, or with one that is not shown: the first card in
    /// `now`, else the first card.
    fn at(&self) -> Option<At> {
        let places = self.places();
        let by = |p: &&At| Some(p.feature) == self.selected;
        places
            .iter()
            .find(by)
            .or_else(|| places.iter().find(|p| COLUMNS[p.column] == Column::Now))
            .or(places.first())
            .copied()
    }

    /// The selected feature and its row.
    pub fn selected(&self) -> Option<(&MilestoneNode, &Feature)> {
        let at = self.at()?;
        let milestone = &self.view.milestones[at.row];
        let feature = milestone.features.iter().find(|f| f.id == at.feature)?;
        Some((milestone, feature))
    }

    /// `h`/`l`: the next column of the same row that has a card.
    fn across(&self, from: At, step: isize) -> Option<i64> {
        let mut column = from.column.checked_add_signed(step)?;
        while column < COLUMNS.len() {
            let found = self
                .places()
                .into_iter()
                .find(|p| p.row == from.row && p.column == column);
            if let Some(p) = found {
                return Some(p.feature);
            }
            column = column.checked_add_signed(step)?;
        }
        None
    }

    /// `j`/`k`: the card below or above in the same column, also in another row.
    fn along(&self, from: At, step: isize) -> Option<i64> {
        let column: Vec<At> = self
            .places()
            .into_iter()
            .filter(|p| p.column == from.column)
            .collect();
        let i = column.iter().position(|p| p.feature == from.feature)?;
        column.get(i.checked_add_signed(step)?).map(|p| p.feature)
    }

    /// `true` to quit.
    pub fn key(&mut self, key: Key) -> bool {
        self.message = None;
        if matches!(key, Key::Quit | Key::Esc) {
            return true;
        }
        let Some(from) = self.at() else {
            return false;
        };
        let to = match key {
            Key::Down => self.along(from, 1),
            Key::Up => self.along(from, -1),
            Key::Char('l') => self.across(from, 1),
            Key::Char('h') => self.across(from, -1),
            _ => None,
        };
        if let Some(to) = to {
            self.selected = Some(to);
            if let Some(shared) = self.shared.as_mut() {
                if let Err(e) = shared.select(to) {
                    self.message = Some(format!("selection not shared: {e:#}"));
                }
                self.read_at = Some(Instant::now());
            }
        }
        false
    }

    /// Read the shared selection; `true` when it changed.
    fn read(&mut self) -> bool {
        let Some(shared) = self.shared.as_mut() else {
            return false;
        };
        self.read_at = Some(Instant::now());
        match shared.selected() {
            Ok(Some(id)) if self.selected != Some(id) => {
                self.selected = Some(id);
                true
            }
            Ok(_) => false,
            Err(e) => {
                self.message = Some(format!("selection not read: {e:#}"));
                false
            }
        }
    }

    /// Take the other pane's selection; `true` when it is a feature this pane does not have yet,
    /// so the data must be loaded again.
    pub fn sync(&mut self) -> bool {
        if self.read_at.is_some_and(|t| t.elapsed() < SYNC) || !self.read() {
            return false;
        }
        !self.view.features().any(|f| Some(f.id) == self.selected)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    fn issue(app: &PlanApp) -> i32 {
        app.selected().unwrap().1.issue
    }

    #[test]
    fn a_move_without_a_card_that_way_stays_and_new_data_keeps_the_selection() {
        let mut app = PlanApp::new(demo::plan());
        app.key(Key::Up);
        assert_eq!(issue(&app), 20);
        app.key(Key::Down);
        app.set_data(demo::plan());
        assert_eq!(issue(&app), 21);
        assert!(app.key(Key::Quit));
    }

    #[test]
    fn an_empty_plan_has_no_selection_and_keys_do_not_panic() {
        let mut app = PlanApp::new(PlanView::default());
        for k in [Key::Down, Key::Up, Key::Char('h'), Key::Char('l')] {
            assert!(!app.key(k));
        }
        assert!(app.selected().is_none());
    }

    #[test]
    fn the_repository_is_named_once_there_are_two() {
        let mut view = demo::plan();
        let first = view.milestones[0].features[0].clone();
        assert!(view.short(&first).starts_with('F'));
        view.milestones[1].features[0].reference = "other F21".into();
        assert_eq!(view.short(&first), first.reference);
    }
}
