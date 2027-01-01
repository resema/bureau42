//! F407 (SYS-212): the key `a` of the Plan tab.

use anyhow::Result;
use b42_board::model::Key;
use b42_board::plan::{PlanApp, Writer};
use b42_board::{demo, plan_render, selected_render};
use b42_store::agent_choice::Target;
use std::cell::RefCell;
use std::rc::Rc;

/// A writer that records what `a` stores; the planning keys are not pressed here.
#[derive(Clone, Default)]
struct Fake(Rc<RefCell<Vec<Stored>>>);

type Stored = (Target, Option<String>);

impl Writer for Fake {
    fn set_agent(&mut self, target: &Target, agent: Option<&str>) -> Result<()> {
        self.0
            .borrow_mut()
            .push((target.clone(), agent.map(str::to_owned)));
        Ok(())
    }
    fn earlier(&mut self, _: i64) -> Result<()> {
        unreachable!()
    }
    fn later(&mut self, _: i64) -> Result<()> {
        unreachable!()
    }
    fn park(&mut self, _: i64) -> Result<()> {
        unreachable!()
    }
    fn release(&mut self, _: i64) -> Result<()> {
        unreachable!()
    }
    fn add(&mut self, _: i64, _: i64) -> Result<()> {
        unreachable!()
    }
    fn move_to(&mut self, _: i64, _: i64) -> Result<()> {
        unreachable!()
    }
    fn remove(&mut self, _: i64) -> Result<()> {
        unreachable!()
    }
    fn new_milestone(&mut self, _: &str, _: &str) -> Result<()> {
        unreachable!()
    }
    fn new_idea(&mut self, _: Option<i64>, _: Option<i64>, _: &str) -> Result<()> {
        unreachable!()
    }
}

#[test]
fn f407_a_cycles_the_agent_of_the_selected_feature_and_stores_only_that() {
    let fake = Fake::default();
    let mut app = PlanApp::new(demo::plan()).with_writer(Box::new(fake.clone()));
    let id = app.selected().expect("a feature").1.id;
    let target = Target::Feature(id);
    let mut expected = Vec::new();
    let cycle = [
        (None, Some("claude")),
        (Some("claude"), Some("codex")),
        (Some("codex"), Some("kimi")),
        (Some("kimi"), None),
    ];
    for (now, next) in cycle {
        app.view.agents.clear();
        if let Some(now) = now {
            app.view.agents.insert(target.clone(), now.to_owned());
        }
        app.key(Key::Char('a'));
        expected.push((target.clone(), next.map(str::to_owned)));
    }
    assert_eq!(*fake.0.borrow(), expected);
}

#[test]
fn f407_the_choice_shows_on_the_card_the_story_and_the_selected_pane() {
    let mut app = PlanApp::new(demo::plan());
    let feature = app.selected().expect("a feature").1.clone();
    assert!(
        !feature.stories.is_empty(),
        "the selected feature has stories"
    );
    let road = plan_render::frame_text(&app, 176, 60);
    assert!(!road.contains("codex"), "{road}");

    let story = Target::Story(feature.id, feature.stories[0].id.clone());
    app.view
        .agents
        .insert(Target::Feature(feature.id), "codex".into());
    app.view.agents.insert(story, "kimi".into());
    let road = plan_render::frame_text(&app, 176, 60);
    assert!(road.contains("agent codex"), "{road}");
    assert!(road.contains("[kimi]"), "{road}");
    let selected = selected_render::frame_text(&app, 105, 12);
    assert!(selected.contains("· codex"), "{selected}");
}

#[test]
fn f407_a_on_a_selected_bug_stores_the_bugs_choice() {
    let fake = Fake::default();
    let mut app = PlanApp::new(demo::plan()).with_writer(Box::new(fake.clone()));
    for _ in 0..40 {
        if app.selected_bug().is_some() {
            break;
        }
        app.key(Key::Down);
    }
    let bug = app.selected_bug().expect("a bug").id;
    app.key(Key::Char('a'));
    assert_eq!(
        *fake.0.borrow(),
        [(Target::Bug(bug), Some("claude".into()))]
    );
    app.view.agents.insert(Target::Bug(bug), "claude".into());
    let road = plan_render::frame_text(&app, 176, 60);
    assert!(road.contains("· claude"), "{road}");
}
