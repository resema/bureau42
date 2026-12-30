//! Bug #291: the selection of the Plan tab cannot leave the `done` column.

use anyhow::Result;
use b42_board::demo;
use b42_board::model::Key;
use b42_board::plan::{PlanApp, PlanView, Shared};
use b42_feature::roadmap::Column;
use std::collections::BTreeSet;

/// `plan_view` in memory.
struct Row(Option<i64>);

impl Shared for Row {
    fn selected(&mut self) -> Result<Option<i64>> {
        Ok(self.0)
    }
    fn select(&mut self, feature: i64) -> Result<()> {
        self.0 = Some(feature);
        Ok(())
    }
}

/// A roadmap with one milestone per row, each with the cards `(id, column)`.
fn roadmap(rows: &[&[(i64, Column)]]) -> PlanView {
    let mut view = demo::plan();
    let milestone = view.milestones[0].clone();
    let feature = milestone.features[0].clone();
    view.milestones = (1..)
        .zip(rows)
        .map(|(n, cards)| {
            let mut row = milestone.clone();
            row.id = Some(n);
            row.features = cards
                .iter()
                .map(|&(id, column)| {
                    let mut card = feature.clone();
                    card.id = id;
                    card.issue = id as i32;
                    card.reference = format!("demo F{id}");
                    card.column = column;
                    card
                })
                .collect();
            row
        })
        .collect();
    view
}

/// The card selected after `key` is pressed on the card `from`.
fn after(view: &PlanView, from: i64, key: Key) -> i64 {
    let mut app = PlanApp::new(view.clone()).with_shared(Box::new(Row(Some(from))));
    app.key(key);
    app.selected().expect("a feature is selected").1.id
}

#[test]
fn bug291_j_leaves_a_column_without_a_card_below() {
    let view = roadmap(&[&[(1, Column::Done)], &[(2, Column::Now), (3, Column::Next)]]);
    assert_eq!(after(&view, 1, Key::Down), 2);
}

#[test]
fn bug291_k_leaves_a_column_without_a_card_above() {
    let view = roadmap(&[&[(1, Column::Now), (2, Column::Next)], &[(3, Column::Done)]]);
    assert_eq!(after(&view, 3, Key::Up), 1);
}

#[test]
fn bug291_every_card_is_reached_from_every_other() {
    let view = roadmap(&[
        &[(1, Column::Done)],
        &[(2, Column::Done)],
        &[(3, Column::Now), (4, Column::Next)],
    ]);
    let keys = [Key::Char('h'), Key::Down, Key::Up, Key::Char('l')];
    for start in 1..=4 {
        let mut reached = BTreeSet::from([start]);
        let mut open = vec![start];
        while let Some(from) = open.pop() {
            for key in keys {
                let to = after(&view, from, key);
                if reached.insert(to) {
                    open.push(to);
                }
            }
        }
        assert_eq!(reached, BTreeSet::from([1, 2, 3, 4]), "from F{start}");
    }
}
