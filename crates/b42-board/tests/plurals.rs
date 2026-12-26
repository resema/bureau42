//! Bug #134: a count of one takes the singular in the plan and cost panes.

use b42_board::cost::{CostApp, CostView};
use b42_board::plan::{Feature, MilestoneNode, PlanApp, PlanView, Story};
use b42_board::{cost_render, plan_render};

#[test]
fn bug134_the_plan_pane_writes_the_singular_for_one() {
    let story = Story {
        id: "slug".into(),
        n: 1,
        title: "a story".into(),
        after: Vec::new(),
        paths: 1,
        state: "ready".into(),
    };
    let feature = Feature {
        id: 1,
        issue: 1,
        reference: "demo F1".into(),
        title: "a feature".into(),
        state: "planned".into(),
        stories: vec![story],
    };
    let group = |id, features| MilestoneNode {
        id,
        name: "first".into(),
        demo: "it works".into(),
        state: "open".into(),
        features,
    };
    // One milestone, and one feature with one story in the group `no milestone`.
    let app = PlanApp::new(PlanView {
        milestones: vec![group(Some(1), Vec::new()), group(None, vec![feature])],
    });

    let text = plan_render::frame_text(&app, 100, 20);
    let lines: Vec<&str> = text.lines().map(str::trim).collect();

    assert_eq!(
        lines[0], "plan · 1 milestone · 1 feature · 1 story",
        "{text}"
    );
    assert!(
        lines.iter().any(|l| l.ends_with("no milestone  1 feature")),
        "{text}"
    );
    assert!(
        lines.iter().any(|l| l.ends_with("· 1 story · 0 shipped")),
        "{text}"
    );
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
