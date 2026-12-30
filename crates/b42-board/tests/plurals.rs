//! Bug #134: a count of one takes the singular in the plan and cost panes.

use b42_board::cost::{CostApp, CostView};
use b42_board::plan::PlanApp;
use b42_board::{cost_render, demo, plan_render};

#[test]
fn bug134_the_plan_pane_writes_the_singular_for_one() {
    // The drawing's data has no count of one: keep one feature in the last row,
    // `no milestone`.
    let mut view = demo::plan();
    view.milestones.last_mut().unwrap().features.truncate(1);
    let app = PlanApp::new(view);

    let text = plan_render::frame_text(&app, 176, 34);

    assert!(
        text.lines().any(|l| ["done", "now", "next", "later"]
            .iter()
            .all(|c| l.contains(c))),
        "the four column names:\n{text}"
    );
    assert!(text.contains("1 feature"), "{text}");
    assert!(!text.contains("1 features"), "{text}");
}

#[test]
fn bug134_the_cost_pane_writes_the_singular_for_one() {
    let app = CostApp::new(CostView {
        all_runs: 1,
        all_features: 1,
        ..Default::default()
    });

    let text = cost_render::frame_text(&app, 120, 40);

    assert!(text.contains("1 run · 1 feature"), "{text}");
    assert!(!text.contains("1 features"), "{text}");
}
