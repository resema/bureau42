//! #471: the Plan tab shows a `satisfied` story as done, as the feature pane
//! does.

use b42_board::model::Key;
use b42_board::plan::PlanApp;
use b42_board::render::GREEN;
use b42_board::{demo, feature, plan_render};
use ratatui::{buffer::Buffer, layout::Rect, style::Color, widgets::Widget};

/// Wide and tall enough that nothing is cut or scrolls off.
const AREA: (u16, u16) = (400, 100);
/// Every state of a story (migration 0025).
const STATES: [&str; 10] = [
    "waiting",
    "ready",
    "testing",
    "building",
    "green",
    "queued",
    "shipped",
    "satisfied",
    "exception",
    "dropped",
];

/// The demo plan, in which F20 has one story per entry of `states`.
fn app(states: &[&str]) -> PlanApp {
    let mut view = demo::plan();
    let f20 = view
        .milestones
        .iter_mut()
        .flat_map(|m| m.features.iter_mut())
        .find(|f| f.issue == 20)
        .expect("the demo plan has F20");
    f20.stories.truncate(states.len());
    assert_eq!(f20.stories.len(), states.len());
    for (story, state) in f20.stories.iter_mut().zip(states) {
        story.state = (*state).to_owned();
    }
    PlanApp::new(view)
}

/// The mark and its colour before `story`, on the one line that shows it.
fn mark(app: &PlanApp, story: &str) -> (String, Color) {
    let area = Rect::new(0, 0, AREA.0, AREA.1);
    let mut buf = Buffer::empty(area);
    plan_render::Screen(app).render(area, &mut buf);
    let mut found = Vec::new();
    for y in 0..AREA.1 {
        let row: String = (0..AREA.0).map(|x| buf[(x, y)].symbol()).collect();
        if let Some(at) = row.find(story) {
            let x = row[..at].chars().count() as u16 - 2;
            found.push((buf[(x, y)].symbol().to_owned(), buf[(x, y)].fg));
        }
    }
    let text = plan_render::frame_text(app, AREA.0, AREA.1);
    assert_eq!(found.len(), 1, "one line with {story:?}:\n{text}");
    found.remove(0)
}

/// Whether the feature pane shows a story of this state as done.
fn done_in_the_feature_pane(state: &str) -> bool {
    let mut story = feature::demo().stories.remove(0);
    story.state = state.to_owned();
    story.color() == GREEN
}

#[test]
fn bug471_a_satisfied_story_is_marked_and_counted_as_done() {
    let app = app(&["shipped", "satisfied"]);
    let text = plan_render::frame_text(&app, AREA.0, AREA.1);
    assert_eq!(mark(&app, "F20.2 "), mark(&app, "F20.1 "), "{text}");
    assert!(text.contains("2 of 2 stories"), "{text}");
}

#[test]
fn bug471_the_plan_and_feature_panes_agree_on_every_story_state() {
    let mut wrong = Vec::new();
    for state in STATES {
        let app = app(&[state]);
        let done = done_in_the_feature_pane(state);
        let text = plan_render::frame_text(&app, AREA.0, AREA.1);
        if (mark(&app, "F20.1 ").1 == GREEN) != done {
            wrong.push(format!("{state}: mark, done is {done}"));
        }
        if !text.contains(&format!("{} of 1 story", u8::from(done))) {
            wrong.push(format!("{state}: count, done is {done}"));
        }
    }
    assert!(wrong.is_empty(), "the Plan tab disagrees: {wrong:#?}");
}

#[test]
fn bug471_the_requirement_window_marks_a_satisfied_story_as_done() {
    let mut app = app(&["satisfied"]);
    for requirement in app.view.requirements.values_mut() {
        for story in &mut requirement.stories {
            story.state = "satisfied".to_owned();
        }
    }
    // F20 is selected: focus its first requirement and open it.
    app.key(Key::Tab);
    app.key(Key::Enter);
    assert!(app.open_requirement().is_some(), "the window is open");
    let (symbol, color) = mark(&app, "F20.1 VAT amount per rate · satisfied");
    assert_eq!((symbol.as_str(), color), ("■", GREEN));
}
