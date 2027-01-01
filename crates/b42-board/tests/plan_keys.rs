//! F149 story `pane-actions`: planning on the selected feature with `K`, `J`,
//! `p`, `m`, `n` and `i` (arc42 05 "One rule for both ways in").

mod common;

use anyhow::{Result, bail};
use b42_board::db::load_plan;
use b42_board::model::Key;
use b42_board::plan::{PlanApp, PlanView, Shared, Writer, idea_repo};
use b42_board::tui::{Pane, SelectedPane};
use b42_board::{demo, plan_render, selected_render};
use b42_feature::{milestone, roadmap};
use common::TestDb;
use ratatui::{buffer::Buffer, layout::Rect, style::Color, widgets::Widget};
use std::cell::RefCell;
use std::rc::Rc;
use tokio::runtime::{Handle, Runtime};

/// The inner size of the pane `roadmap` in the look test's grid.
const ROAD: (u16, u16) = (176, 34);
/// The inner size of the pane `plan-selected`.
const SEL: (u16, u16) = (105, 12);

/// The keys that plan.
const KEYS: [char; 6] = ['K', 'J', 'p', 'm', 'n', 'i'];

/// `plan_view` in memory.
#[derive(Clone, Default)]
struct Row(Rc<RefCell<Option<i64>>>);

impl Shared for Row {
    fn selected(&mut self) -> Result<Option<i64>> {
        Ok(*self.0.borrow())
    }
    fn select(&mut self, feature: i64) -> Result<()> {
        *self.0.borrow_mut() = Some(feature);
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Call {
    Earlier(i64),
    Later(i64),
    Park(i64),
    Release(i64),
    Add(i64, i64),
    Move(i64, i64),
    Remove(i64),
    NewMilestone(String, String),
    NewIdea(Option<i64>, Option<i64>, String),
}

/// A writer that records its calls, and refuses with `refuse` when set.
#[derive(Clone, Default)]
struct Fake {
    calls: Rc<RefCell<Vec<Call>>>,
    refuse: Option<&'static str>,
}

impl Fake {
    fn refusing(text: &'static str) -> Fake {
        Fake {
            refuse: Some(text),
            ..Default::default()
        }
    }

    fn calls(&self) -> Vec<Call> {
        self.calls.borrow().clone()
    }

    fn record(&self, call: Call) -> Result<()> {
        self.calls.borrow_mut().push(call);
        match self.refuse {
            Some(text) => bail!(text),
            None => Ok(()),
        }
    }
}

impl Writer for Fake {
    fn earlier(&mut self, feature: i64) -> Result<()> {
        self.record(Call::Earlier(feature))
    }
    fn later(&mut self, feature: i64) -> Result<()> {
        self.record(Call::Later(feature))
    }
    fn park(&mut self, feature: i64) -> Result<()> {
        self.record(Call::Park(feature))
    }
    fn release(&mut self, feature: i64) -> Result<()> {
        self.record(Call::Release(feature))
    }
    fn add(&mut self, milestone: i64, feature: i64) -> Result<()> {
        self.record(Call::Add(milestone, feature))
    }
    fn move_to(&mut self, milestone: i64, feature: i64) -> Result<()> {
        self.record(Call::Move(milestone, feature))
    }
    fn remove(&mut self, feature: i64) -> Result<()> {
        self.record(Call::Remove(feature))
    }
    fn new_milestone(&mut self, name: &str, demo: &str) -> Result<()> {
        self.record(Call::NewMilestone(name.into(), demo.into()))
    }
    fn new_idea(&mut self, feature: Option<i64>, milestone: Option<i64>, text: &str) -> Result<()> {
        self.record(Call::NewIdea(feature, milestone, text.into()))
    }
}

/// A pane on `view` with `feature` selected, writing to `fake`. In the demo
/// data a feature's id is its issue number.
fn app_on(view: PlanView, feature: i64, fake: &Fake) -> PlanApp {
    let row = Row::default();
    *row.0.borrow_mut() = Some(feature);
    PlanApp::new(view)
        .with_shared(Box::new(row))
        .with_writer(Box::new(fake.clone()))
}

fn app(feature: i64, fake: &Fake) -> PlanApp {
    app_on(demo::plan(), feature, fake)
}

fn roadmap_text(app: &PlanApp) -> String {
    plan_render::frame_text(app, ROAD.0, ROAD.1)
}

fn selected_text(app: &PlanApp) -> String {
    selected_render::frame_text(app, SEL.0, SEL.1)
}

/// The first line with text of the selected pane: ref, title, column, milestone.
fn head(app: &PlanApp) -> String {
    selected_text(app)
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or_default()
        .to_owned()
}

fn selected_id(app: &PlanApp) -> i64 {
    app.selected().expect("a feature is selected").1.id
}

fn press(app: &mut PlanApp, key: char) {
    assert!(!app.key(Key::Char(key)), "{key} does not quit");
}

fn type_text(app: &mut PlanApp, text: &str) {
    for c in text.chars() {
        assert!(!app.key(Key::Char(c)), "{c} is typed, it does not quit");
    }
}

fn enter(app: &mut PlanApp) {
    assert!(!app.key(Key::Enter));
}

/// The colours of the key and of the first letter of the label of the action
/// `text` (`K earlier`) in the selected pane.
fn action_colors(app: &PlanApp, text: &str) -> (Color, Color) {
    let frame = selected_text(app);
    let (y, x) = frame
        .lines()
        .enumerate()
        .find_map(|(y, l)| l.find(text).map(|b| (y, l[..b].chars().count())))
        .unwrap_or_else(|| panic!("no action {text:?}:\n{frame}"));
    let area = Rect::new(0, 0, SEL.0, SEL.1);
    let mut buf = Buffer::empty(area);
    selected_render::Screen(app).render(area, &mut buf);
    let (x, y) = (x as u16, y as u16);
    (buf[(x, y)].fg, buf[(x + 2, y)].fg)
}

/// The colour of the hint line, which is dim.
fn dim_color(app: &PlanApp) -> Color {
    action_colors(app, "j/k h/l select").0
}

/// The actions shown for `feature`: each with whether its column allows it.
fn check_actions(feature: i64, actions: &[(&str, bool)]) {
    let app = app(feature, &Fake::default());
    let dim = dim_color(&app);
    for &(text, allowed) in actions {
        let (key, label) = action_colors(&app, text);
        if allowed {
            assert_ne!(label, dim, "F{feature}: {text:?} is not dim");
            assert_ne!(key, dim, "F{feature}: {text:?} is not dim");
        } else {
            assert_eq!(label, dim, "F{feature}: {text:?} is dim");
            assert_eq!(key, dim, "F{feature}: {text:?} is dim");
        }
    }
}

/// The calls of each of the keys that act at once, on `feature`.
fn calls_of(feature: i64) -> [Vec<Call>; 4] {
    ['K', 'J', 'p', 'm'].map(|key| {
        let fake = Fake::default();
        let mut app = app(feature, &fake);
        press(&mut app, key);
        assert!(!Pane::editing(&app), "{key} asks nothing");
        assert_eq!(selected_id(&app), feature, "{key} keeps the selection");
        fake.calls()
    })
}

#[test]
fn f149_the_selected_pane_shows_the_actions_of_a_done_feature() {
    check_actions(
        12,
        &[
            ("K earlier", false),
            ("J later in the order", false),
            ("p park: put it in later", false),
            ("m move to M2", false),
            ("n new milestone", true),
            ("i new idea", true),
        ],
    );
}

#[test]
fn f149_the_selected_pane_shows_the_actions_of_a_feature_in_now() {
    check_actions(
        20,
        &[
            ("K earlier", false),
            ("J later in the order", false),
            ("p park: put it in later", false),
            ("m move to M2", true),
            ("n new milestone", true),
            ("i new idea", true),
        ],
    );
}

#[test]
fn f149_the_selected_pane_shows_the_actions_of_a_feature_in_next() {
    // F25 is number 2 of 3 in next, and has no milestone.
    check_actions(
        25,
        &[
            ("K earlier", true),
            ("J later in the order", true),
            ("p park: put it in later", true),
            ("m move to M1", true),
            ("n new milestone", true),
            ("i new idea", true),
        ],
    );
}

#[test]
fn f149_the_selected_pane_shows_the_actions_of_a_feature_in_later() {
    // F26 is in M2, the last milestone.
    check_actions(
        26,
        &[
            ("K earlier", false),
            ("J later in the order", false),
            ("p release: put it in next", true),
            ("m move to no milestone", true),
            ("n new milestone", true),
            ("i new idea", true),
        ],
    );
}

#[test]
fn f149_the_keys_of_a_done_feature_call_nothing() {
    assert_eq!(calls_of(12), [vec![], vec![], vec![], vec![]]);
}

#[test]
fn f149_the_keys_of_a_feature_in_now_only_regroup_it() {
    assert_eq!(
        calls_of(20),
        [vec![], vec![], vec![], vec![Call::Move(2, 20)]]
    );
}

#[test]
fn f149_the_keys_of_a_feature_in_next_order_park_and_regroup_it() {
    assert_eq!(
        calls_of(25),
        [
            vec![Call::Earlier(25)],
            vec![Call::Later(25)],
            vec![Call::Park(25)],
            vec![Call::Add(1, 25)],
        ]
    );
}

#[test]
fn f149_the_keys_of_a_feature_in_later_release_and_regroup_it() {
    assert_eq!(
        calls_of(26),
        [
            vec![],
            vec![],
            vec![Call::Release(26)],
            vec![Call::Remove(26)],
        ]
    );
}

#[test]
fn f149_m_takes_the_next_milestone_in_number_order_then_none_then_the_first() {
    for (feature, call) in [
        (24, Call::Move(2, 24)),
        (23, Call::Remove(23)),
        (27, Call::Add(1, 27)),
    ] {
        let fake = Fake::default();
        press(&mut app(feature, &fake), 'm');
        assert_eq!(fake.calls(), [call], "F{feature}");
    }

    // Without a feature outside a milestone there is no row `no milestone`.
    let mut view = demo::plan();
    view.milestones.retain(|m| m.id.is_some());
    let fake = Fake::default();
    press(&mut app_on(view, 23, &fake), 'm');
    assert_eq!(fake.calls(), [Call::Remove(23)]);
}

#[test]
fn f149_the_keys_work_in_both_panes_through_one_handler() {
    let fake = Fake::default();
    let mut road = app(25, &fake);
    let mut sel = SelectedPane(app(25, &fake));
    for key in KEYS {
        assert!(Pane::letters(&road).contains(key), "roadmap takes {key}");
        assert!(Pane::letters(&sel).contains(key), "selected takes {key}");
    }
    for letter in ['h', 'l'] {
        assert!(Pane::letters(&sel).contains(letter), "{letter}");
    }

    for key in ['K', 'J', 'p', 'm'] {
        assert!(!Pane::key(&mut road, Key::Char(key)));
        assert!(!Pane::key(&mut sel, Key::Char(key)));
    }
    assert_eq!(
        fake.calls(),
        [
            Call::Earlier(25),
            Call::Earlier(25),
            Call::Later(25),
            Call::Later(25),
            Call::Park(25),
            Call::Park(25),
            Call::Add(1, 25),
            Call::Add(1, 25),
        ]
    );

    for key in ['n', 'i'] {
        assert!(!Pane::editing(&sel));
        assert!(!Pane::key(&mut sel, Key::Char(key)));
        assert!(Pane::editing(&sel), "{key} asks in the selected pane");
        assert!(!Pane::editing(&road), "only that pane asks");
        assert!(!Pane::key(&mut sel, Key::Esc), "esc cancels, no quit");
        assert!(!Pane::editing(&sel));

        assert!(!Pane::key(&mut road, Key::Char(key)));
        assert!(Pane::editing(&road), "{key} asks in the roadmap pane");
        assert!(!Pane::key(&mut road, Key::Esc));
        assert!(!Pane::editing(&road));
    }
}

#[test]
fn f149_n_asks_the_name_and_the_demo_sentence_then_makes_the_milestone() {
    let fake = Fake::default();
    let mut app = app(20, &fake);
    press(&mut app, 'n');
    assert!(Pane::editing(&app));
    for text in [selected_text(&app), roadmap_text(&app)] {
        assert!(text.contains("name"), "asks the name:\n{text}");
    }

    // Every key is text, also the keys of the pane and `q`.
    type_text(&mut app, "quick jk hl KJpmni 12x");
    app.key(Key::Backspace);
    assert_eq!(selected_id(&app), 20);
    for text in [selected_text(&app), roadmap_text(&app)] {
        assert!(text.contains("quick jk hl KJpmni 12"), "{text}");
    }
    enter(&mut app);

    assert!(Pane::editing(&app), "the second question");
    assert_eq!(fake.calls(), [], "nothing before both answers");
    for text in [selected_text(&app), roadmap_text(&app)] {
        assert!(text.contains("demo sentence"), "{text}");
    }
    type_text(&mut app, "It works.");
    assert!(selected_text(&app).contains("It works."));
    enter(&mut app);

    assert!(!Pane::editing(&app));
    assert_eq!(
        fake.calls(),
        [Call::NewMilestone(
            "quick jk hl KJpmni 12".into(),
            "It works.".into()
        )]
    );
}

#[test]
fn f149_i_asks_one_line_and_files_it_on_the_selected_features_milestone() {
    for (feature, milestone) in [(20, Some(1)), (23, Some(2)), (25, None)] {
        let fake = Fake::default();
        let mut app = app(feature, &fake);
        press(&mut app, 'i');
        assert!(Pane::editing(&app));
        type_text(&mut app, "quit on 5 q");
        for text in [selected_text(&app), roadmap_text(&app)] {
            assert!(text.contains("quit on 5 q"), "{text}");
        }
        assert_eq!(fake.calls(), []);
        enter(&mut app);
        assert!(!Pane::editing(&app), "one line only");
        assert_eq!(
            fake.calls(),
            [Call::NewIdea(
                Some(feature),
                milestone,
                "quit on 5 q".into()
            )]
        );
    }
}

#[test]
fn f149_i_without_a_feature_files_the_idea_without_one() {
    let fake = Fake::default();
    let mut app = PlanApp::new(PlanView::default()).with_writer(Box::new(fake.clone()));
    press(&mut app, 'i');
    type_text(&mut app, "first idea");
    enter(&mut app);
    assert_eq!(
        fake.calls(),
        [Call::NewIdea(None, None, "first idea".into())]
    );
}

#[test]
fn f149_the_idea_goes_to_the_features_repository_else_the_only_one_else_refused() {
    Runtime::new().unwrap().block_on(async {
        let db = TestDb::migrated().await;
        assert!(idea_repo(&db.pool, None).await.is_err(), "no repository");

        db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
            .await
            .unwrap();
        assert_eq!(idea_repo(&db.pool, None).await.unwrap(), "o/demo");

        db.exec("insert into repos (name, github) values ('other', 'o/other')")
            .await
            .unwrap();
        db.exec(
            "insert into features (repo_id, issue_number, title) \
             select id, 7, 't' from repos where name = 'other'",
        )
        .await
        .unwrap();
        let feature: i64 = sqlx::query_scalar("select id from features")
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert_eq!(idea_repo(&db.pool, Some(feature)).await.unwrap(), "o/other");
        assert!(idea_repo(&db.pool, None).await.is_err(), "two repositories");
        db.drop().await;
    });
}

#[test]
fn f149_esc_cancels_a_question_and_nothing_is_written() {
    for (key, answers) in [('n', 0), ('n', 1), ('i', 0)] {
        let fake = Fake::default();
        let mut app = app(20, &fake);
        press(&mut app, key);
        for _ in 0..answers {
            type_text(&mut app, "a name");
            enter(&mut app);
        }
        type_text(&mut app, "half typed");
        assert!(!app.key(Key::Esc), "esc does not quit while asking");
        assert!(!Pane::editing(&app));
        assert_eq!(fake.calls(), []);
        let text = selected_text(&app);
        assert!(!text.contains("half typed"), "{text}");
        assert!(app.key(Key::Esc), "esc quits again");
    }
}

#[test]
fn f149_a_refresh_keeps_the_question_and_what_is_typed() {
    let fake = Fake::default();
    let mut app = app(20, &fake);
    press(&mut app, 'i');
    type_text(&mut app, "export");
    Pane::set_data(&mut app, demo::plan());
    assert!(Pane::editing(&app));
    type_text(&mut app, " to PDF");
    enter(&mut app);
    assert_eq!(
        fake.calls(),
        [Call::NewIdea(Some(20), Some(1), "export to PDF".into())]
    );
}

#[test]
fn f149_a_refusal_shows_in_that_pane_and_nothing_changes() {
    for key in ['K', 'J', 'p', 'm'] {
        let fake = Fake::refusing("demo F25 has started");
        let mut app = app(25, &fake);
        let before = app.view.clone();
        press(&mut app, key);
        assert_eq!(fake.calls().len(), 1, "{key}");
        for text in [selected_text(&app), roadmap_text(&app)] {
            assert!(text.contains("demo F25 has started"), "{key}:\n{text}");
        }
        assert_eq!(app.view, before, "{key}");
        assert_eq!(selected_id(&app), 25, "{key}");
    }
}

#[test]
fn f149_a_refused_answer_shows_in_that_pane() {
    for (key, lines) in [('n', 2), ('i', 1)] {
        let fake = Fake::refusing("2 repositories are registered");
        let mut app = app(20, &fake);
        let before = app.view.clone();
        press(&mut app, key);
        for _ in 0..lines {
            type_text(&mut app, "text");
            enter(&mut app);
        }
        assert!(!Pane::editing(&app), "{key}");
        for text in [selected_text(&app), roadmap_text(&app)] {
            assert!(
                text.contains("2 repositories are registered"),
                "{key}:\n{text}"
            );
        }
        assert_eq!(app.view, before, "{key}");
    }
}

/// A writer on Postgres that calls what the commands call.
struct Real {
    pool: sqlx::PgPool,
    runtime: Handle,
}

impl Writer for Real {
    fn earlier(&mut self, feature: i64) -> Result<()> {
        self.runtime.block_on(roadmap::earlier(&self.pool, feature))
    }
    fn later(&mut self, feature: i64) -> Result<()> {
        self.runtime.block_on(roadmap::later(&self.pool, feature))
    }
    fn park(&mut self, feature: i64) -> Result<()> {
        self.runtime.block_on(roadmap::park(&self.pool, feature))
    }
    fn release(&mut self, feature: i64) -> Result<()> {
        self.runtime.block_on(roadmap::release(&self.pool, feature))
    }
    fn add(&mut self, goal: i64, feature: i64) -> Result<()> {
        self.runtime
            .block_on(milestone::add(&self.pool, goal, feature))
    }
    fn move_to(&mut self, goal: i64, feature: i64) -> Result<()> {
        self.runtime
            .block_on(milestone::move_to(&self.pool, goal, feature))
    }
    fn remove(&mut self, feature: i64) -> Result<()> {
        self.runtime
            .block_on(milestone::remove(&self.pool, feature))
    }
    fn new_milestone(&mut self, _name: &str, _demo: &str) -> Result<()> {
        bail!("not part of these demos")
    }
    fn new_idea(
        &mut self,
        _feature: Option<i64>,
        _milestone: Option<i64>,
        _text: &str,
    ) -> Result<()> {
        bail!("not part of these demos")
    }
}

/// A database with one repository, the milestones M1 and M2 and one idea, F31,
/// in M1, with `next_rank` as given (`null` is parked); and its pane.
struct Planned {
    runtime: Runtime,
    db: TestDb,
    app: SelectedPane,
    feature: i64,
    repo: i64,
}

impl Planned {
    fn new(next_rank: &str) -> Planned {
        let runtime = Runtime::new().unwrap();
        let (db, view, feature, repo) = runtime.block_on(async {
            let db = TestDb::migrated().await;
            db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
                .await
                .unwrap();
            for name in ["alpha goal", "beta goal"] {
                db.exec(&format!(
                    "insert into milestones (name, demo) values ('{name}', 'it works')"
                ))
                .await
                .unwrap();
            }
            db.exec(&format!(
                "insert into features (repo_id, issue_number, title, milestone_id, next_rank) \
                 select r.id, 31, 'export', m.id, {next_rank} from repos r, milestones m \
                 where m.name = 'alpha goal'"
            ))
            .await
            .unwrap();
            let (feature, repo): (i64, i64) = sqlx::query_as("select id, repo_id from features")
                .fetch_one(&db.pool)
                .await
                .unwrap();
            let view = load_plan(&db.pool).await.unwrap();
            (db, view, feature, repo)
        });
        let writer = Real {
            pool: db.pool.clone(),
            runtime: runtime.handle().clone(),
        };
        let app = SelectedPane(PlanApp::new(view).with_writer(Box::new(writer)));
        Planned {
            runtime,
            db,
            app,
            feature,
            repo,
        }
    }

    /// Press `key`, then refresh the pane as its loop does.
    fn press(&mut self, key: char) {
        assert!(!Pane::key(&mut self.app, Key::Char(key)));
        let view = self.runtime.block_on(load_plan(&self.db.pool)).unwrap();
        Pane::set_data(&mut self.app, view);
    }

    fn head(&self) -> String {
        head(&self.app.0)
    }

    /// What the lane starts next.
    fn claim(&self) -> Option<i64> {
        self.runtime
            .block_on(roadmap::claim(&self.db.pool, self.repo))
            .unwrap()
    }

    fn drop(self) {
        self.runtime.block_on(self.db.drop());
    }
}

#[test]
fn f149_release_p_on_a_parked_feature_puts_it_in_next_and_it_starts() {
    let mut t = Planned::new("null");
    assert!(t.head().contains("later"), "{}", t.head());
    t.press('p');
    assert!(t.head().contains("next, number 1"), "{}", t.head());
    assert_eq!(t.claim(), Some(t.feature), "it starts by itself");
    t.drop();
}

#[test]
fn f149_park_p_on_a_feature_in_next_puts_it_in_later_and_it_does_not_start() {
    let mut t = Planned::new("nextval('features_next_rank_seq')");
    assert!(t.head().contains("next"), "{}", t.head());
    t.press('p');
    assert!(t.head().contains("later"), "{}", t.head());
    assert_eq!(t.claim(), None, "a parked feature does not start");
    t.drop();
}

#[test]
fn bug378_k_on_the_first_and_j_on_the_last_of_next_say_so() {
    // F31 is the only feature in next, so it is the first and the last.
    let mut t = Planned::new("nextval('features_next_rank_seq')");
    for (key, want) in [
        ('K', "F31 is already first in next"),
        ('J', "F31 is already last in next"),
    ] {
        t.press(key);
        let text = selected_text(&t.app.0);
        assert!(text.contains(want), "{key}:\n{text}");
    }
    t.drop();
}

#[test]
fn bug378_a_planning_key_that_is_not_allowed_says_why() {
    let order = "only features in next have an order";
    for (feature, key, want) in [
        (20, 'K', format!("F20 is in now: {order}")),
        (20, 'J', format!("F20 is in now: {order}")),
        (26, 'K', format!("F26 is in later: {order}")),
        (12, 'J', format!("F12 is in done: {order}")),
        (20, 'p', "F20 is in now".to_owned()),
        (12, 'm', "F12 is in done".to_owned()),
    ] {
        let fake = Fake::default();
        let mut app = app(feature, &fake);
        press(&mut app, key);
        for text in [selected_text(&app), roadmap_text(&app)] {
            assert!(text.contains(&want), "F{feature} {key}: {want:?}:\n{text}");
        }
        assert_eq!(fake.calls(), [], "F{feature} {key}");
    }
}

#[test]
fn f149_regroup_m_until_no_milestone_puts_the_feature_in_that_row() {
    let mut t = Planned::new("null");
    let ids: Vec<i64> = t
        .app
        .0
        .view
        .milestones
        .iter()
        .filter_map(|m| m.id)
        .collect();
    assert!(t.head().contains(&format!("M{}", ids[0])), "{}", t.head());
    t.press('m');
    assert!(t.head().contains(&format!("M{}", ids[1])), "{}", t.head());
    t.press('m');
    assert!(t.head().contains("no milestone"), "{}", t.head());
    let row = t
        .app
        .0
        .view
        .milestones
        .iter()
        .find(|m| m.id.is_none())
        .expect("the row `no milestone`");
    assert!(row.features.iter().any(|f| f.id == t.feature));
    let road = roadmap_text(&t.app.0);
    assert!(road.contains("no milestone"), "{road}");
    t.drop();
}
