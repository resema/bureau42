//! F188 story `plan-bugs`: the Plan tab lists the bugs, marks the chosen one
//! and selects one (arc42 05 "Plan tab").

mod common;

use b42_board::db::{
    load_plan, load_selected, load_selected_bug, load_window, save_selected, save_selected_bug,
    save_window,
};
use b42_board::model::Key;
use b42_board::plan::{PlanApp, Shared};
use b42_board::tui::Pane;
use b42_board::{demo, plan_render, selected_render};
use b42_store::first;
use common::TestDb;
use ratatui::{buffer::Buffer, layout::Rect, style::Style, widgets::Widget};
use std::time::Duration;
use tokio::runtime::{Handle, Runtime};

/// The width of the pane `roadmap` in the look test's grid.
const WIDE: u16 = 176;
/// Tall enough that nothing of these tests scrolls off.
const TALL: u16 = 80;
/// The inner size of the pane `plan-selected`.
const SEL: (u16, u16) = (105, 12);
/// Every state of a bug that is neither done nor dropped.
const OPEN: [&str; 7] = [
    "recorded",
    "reproducing",
    "red",
    "fixing",
    "green",
    "queued",
    "exception",
];

/// `plan_view` in Postgres, as the panes of `b42` share it.
struct Stored {
    pool: sqlx::PgPool,
    runtime: Handle,
}

impl Shared for Stored {
    fn selected(&mut self) -> anyhow::Result<Option<i64>> {
        self.runtime.block_on(load_selected(&self.pool))
    }
    fn select(&mut self, feature: i64) -> anyhow::Result<()> {
        self.runtime.block_on(save_selected(&self.pool, feature))
    }
    fn selected_bug(&mut self) -> anyhow::Result<Option<i64>> {
        self.runtime.block_on(load_selected_bug(&self.pool))
    }
    fn select_bug(&mut self, bug: i64) -> anyhow::Result<()> {
        self.runtime.block_on(save_selected_bug(&self.pool, bug))
    }
    fn window(&mut self) -> anyhow::Result<(Option<String>, Option<String>)> {
        self.runtime.block_on(load_window(&self.pool))
    }
    fn set_window(&mut self, link: Option<&str>, open: Option<&str>) -> anyhow::Result<()> {
        self.runtime.block_on(save_window(&self.pool, link, open))
    }
}

/// A database with one repository, one milestone and one feature, F31 `export`,
/// in `next`.
struct World {
    runtime: Runtime,
    db: TestDb,
    feature: i64,
}

impl World {
    fn new() -> World {
        let runtime = Runtime::new().unwrap();
        let (db, feature) = runtime.block_on(async {
            let db = TestDb::migrated().await;
            db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
                .await
                .unwrap();
            db.exec("insert into milestones (name, demo) values ('first goal', 'it works')")
                .await
                .unwrap();
            db.exec(
                "insert into features (repo_id, issue_number, title, milestone_id, next_rank) \
                 select r.id, 31, 'export', m.id, nextval('features_next_rank_seq') \
                 from repos r, milestones m",
            )
            .await
            .unwrap();
            let feature: i64 = sqlx::query_scalar("select id from features")
                .fetch_one(&db.pool)
                .await
                .unwrap();
            (db, feature)
        });
        World {
            runtime,
            db,
            feature,
        }
    }

    /// Record a bug; its row id.
    fn bug(&self, issue: i32, title: &str, state: &str, resume: Option<&str>, detail: &str) -> i64 {
        self.runtime
            .block_on(
                sqlx::query_scalar(
                    "insert into bugs (repo_id, issue_number, title, state, resume_state, detail) \
                     select id, $1, $2, $3, $4, $5 from repos returning id",
                )
                .bind(issue)
                .bind(title)
                .bind(state)
                .bind(resume)
                .bind(detail)
                .fetch_one(&self.db.pool),
            )
            .unwrap()
    }

    /// A pane on the stored data that shares its selection through Postgres.
    fn pane(&self) -> PlanApp {
        let view = self.runtime.block_on(load_plan(&self.db.pool)).unwrap();
        PlanApp::new(view).with_shared(Box::new(Stored {
            pool: self.db.pool.clone(),
            runtime: self.runtime.handle().clone(),
        }))
    }

    /// What the pane's loop does within 250 ms of a change by the other pane.
    fn settle(&self, app: &mut PlanApp) {
        std::thread::sleep(Duration::from_millis(250));
        if Pane::sync(app) {
            let view = self.runtime.block_on(load_plan(&self.db.pool)).unwrap();
            app.set_data(view);
        }
    }

    /// (feature_id, bug_id) of the one row of `plan_view`.
    fn stored(&self) -> (Option<i64>, Option<i64>) {
        self.runtime
            .block_on(
                sqlx::query_as("select feature_id, bug_id from plan_view").fetch_one(&self.db.pool),
            )
            .unwrap()
    }

    fn choose(&self, issue: i32) {
        self.runtime
            .block_on(first::choose(&self.db.pool, issue, None))
            .unwrap();
    }

    fn drop(self) {
        self.runtime.block_on(self.db.drop());
    }
}

fn roadmap(app: &PlanApp) -> String {
    plan_render::frame_text(app, WIDE, TALL)
}

fn selected(app: &PlanApp) -> String {
    selected_render::frame_text(app, SEL.0, SEL.1)
}

/// The number of the one line that contains `want`.
fn line_of(text: &str, want: &str) -> usize {
    let found: Vec<usize> = text
        .lines()
        .enumerate()
        .filter(|(_, l)| l.contains(want))
        .map(|(y, _)| y)
        .collect();
    assert_eq!(found.len(), 1, "one line with {want:?}:\n{text}");
    found[0]
}

/// The one line that contains `want`.
fn line<'a>(text: &'a str, want: &str) -> &'a str {
    text.lines().nth(line_of(text, want)).unwrap()
}

/// The line that heads the list `bugs`.
fn heading(text: &str) -> usize {
    text.lines()
        .position(|l| l.trim_start_matches([' ', '─', '│']).starts_with("bugs"))
        .unwrap_or_else(|| panic!("no list `bugs`:\n{text}"))
}

/// Symbol and style of every cell of the roadmap line that contains `want`.
fn cells(app: &PlanApp, want: &str) -> Vec<(String, Style)> {
    let y = line_of(&roadmap(app), want) as u16;
    let area = Rect::new(0, 0, WIDE, TALL);
    let mut buf = Buffer::empty(area);
    plan_render::Screen(app).render(area, &mut buf);
    (0..WIDE)
        .map(|x| (buf[(x, y)].symbol().to_owned(), buf[(x, y)].style()))
        .collect()
}

#[test]
fn plan_bugs_the_list_shows_every_bug_that_is_not_done_or_dropped() {
    let world = World::new();
    let open = [
        (2, "alpha", "recorded", None, ""),
        (3, "bravo", "reproducing", None, ""),
        (4, "charlie", "red", None, ""),
        (5, "delta", "fixing", None, ""),
        (6, "hotel", "green", None, ""),
        (7, "kilo", "queued", None, ""),
        // An exception that is not dropped stays listed.
        (8, "lima", "exception", Some("recorded"), "cannot reproduce"),
    ];
    for (issue, title, state, resume, detail) in open {
        world.bug(issue, title, state, resume, detail);
    }
    world.bug(11, "victor", "done", None, "");
    world.bug(12, "whisky", "exception", None, "dropped");
    world.bug(13, "yankee", "exception", None, "dropped: not a bug");

    let text = roadmap(&world.pane());
    let list = heading(&text);
    assert!(
        line_of(&text, "first goal") < list && line_of(&text, "F31") < list,
        "the list is below the milestone rows:\n{text}"
    );
    for (issue, title, state, _, _) in open {
        let row = line(&text, &format!("#{issue}"));
        assert!(row.contains(title), "#{issue} has its title:\n{text}");
        assert!(row.contains(state), "#{issue} has its state:\n{text}");
        assert!(
            line_of(&text, title) > list,
            "#{issue} in the list:\n{text}"
        );
    }
    for gone in ["#11", "victor", "#12", "whisky", "#13", "yankee"] {
        assert!(!text.contains(gone), "{gone} is done or dropped:\n{text}");
    }
    world.drop();
}

#[test]
fn plan_bugs_the_chosen_bug_is_marked() {
    let world = World::new();
    world.bug(7, "alpha", "recorded", None, "");
    world.bug(9, "bravo", "recorded", None, "");

    let plain = world.pane();
    let (plain7, plain9) = (cells(&plain, "#7"), cells(&plain, "#9"));

    world.choose(9);
    let app = world.pane();
    assert_ne!(
        cells(&app, "#9"),
        plain9,
        "#9 is marked:\n{}",
        roadmap(&app)
    );
    assert_eq!(cells(&app, "#7"), plain7, "#7 is not:\n{}", roadmap(&app));

    // The mark follows the choice.
    world.choose(7);
    let app = world.pane();
    assert_ne!(
        cells(&app, "#7"),
        plain7,
        "#7 is marked:\n{}",
        roadmap(&app)
    );
    assert_eq!(cells(&app, "#9"), plain9, "#9 is not:\n{}", roadmap(&app));
    world.drop();
}

#[test]
fn plan_bugs_j_and_k_select_from_the_features_to_a_bug_and_back() {
    let world = World::new();
    let alpha = world.bug(7, "alpha", "recorded", None, "");
    let bravo = world.bug(9, "bravo", "red", None, "");
    let mut road = world.pane();
    let mut other = world.pane();
    assert!(selected(&road).contains("F31"), "{}", selected(&road));

    // The two bugs in the order of the list.
    let text = roadmap(&road);
    let mut bugs = [
        (line_of(&text, "#7"), alpha, "#7", "alpha", "recorded"),
        (line_of(&text, "#9"), bravo, "#9", "bravo", "red"),
    ];
    bugs.sort_unstable();
    let [first, second] = bugs;

    for (key, (_, id, number, title, state)) in
        [(Key::Down, first), (Key::Down, second), (Key::Up, first)]
    {
        assert!(!road.key(key), "{key:?} does not quit");
        assert_eq!(world.stored(), (None, Some(id)), "{key:?} to {number}");
        world.settle(&mut other);
        for app in [&road, &other] {
            let shown = selected(app);
            for want in [number, title, state] {
                assert!(shown.contains(want), "{key:?}: {want:?}:\n{shown}");
            }
            assert!(
                !shown.contains("F31") && !shown.contains("export"),
                "the feature is no longer selected:\n{shown}"
            );
        }
    }

    // The keys work in the other pane too, and its change is seen here.
    other.key(Key::Down);
    assert_eq!(world.stored(), (None, Some(second.1)));
    world.settle(&mut road);
    assert!(selected(&road).contains(second.3), "{}", selected(&road));
    // A short pane scrolls to the selected bug.
    let short = plan_render::frame_text(&road, WIDE, 6);
    assert!(short.contains(second.3), "{short}");

    // Back up, through the first bug, to the feature.
    road.key(Key::Up);
    road.key(Key::Up);
    assert_eq!(world.stored(), (Some(world.feature), None));
    world.settle(&mut other);
    for app in [&road, &other] {
        let shown = selected(app);
        assert!(shown.contains("F31"), "{shown}");
        for gone in [first.3, second.3] {
            assert!(!shown.contains(gone), "no bug is selected:\n{shown}");
        }
    }
    world.drop();
}

#[test]
fn plan_bugs_the_planning_keys_do_not_act_while_a_bug_is_selected() {
    let world = World::new();
    world.bug(7, "alpha", "recorded", None, "");
    let mut app = world.pane();
    app.key(Key::Down);
    assert!(selected(&app).contains("#7"), "{}", selected(&app));

    // The pane has no writer: an action that called it would leave a refusal.
    for key in ['K', 'J', 'p', 'm'] {
        app.key(Key::Char(key));
        assert_eq!(app.notice(), None, "{key} acts on no feature");
    }
    world.drop();
}

#[test]
fn plan_bugs_a_selected_bug_is_stored_instead_of_the_feature() {
    let world = World::new();
    let bug = world.bug(7, "alpha", "recorded", None, "");
    let pool = &world.db.pool;
    world.runtime.block_on(async {
        assert_eq!(load_selected_bug(pool).await.unwrap(), None);
        save_selected(pool, world.feature).await.unwrap();
        assert_eq!(load_selected_bug(pool).await.unwrap(), None);

        save_selected_bug(pool, bug).await.unwrap();
        assert_eq!(load_selected_bug(pool).await.unwrap(), Some(bug));
        assert_eq!(load_selected(pool).await.unwrap(), None);
    });
    assert_eq!(world.stored(), (None, Some(bug)));

    world
        .runtime
        .block_on(save_selected(pool, world.feature))
        .unwrap();
    assert_eq!(world.stored(), (Some(world.feature), None));
    world.drop();
}

#[test]
fn plan_bugs_titles_lose_control_characters_and_are_cut_to_the_pane() {
    let world = World::new();
    world.bug(7, "al\u{1b}[31mpha\tbra\nvo\u{7}", "recorded", None, "");
    let long = format!("{}ENDMARK", "wide ".repeat(80));
    let long_id = world.bug(13, &long, "red", None, "");

    let app = world.pane();
    let text = plan_render::frame_text(&app, 80, TALL);
    assert!(
        !text.chars().any(|c| c.is_control() && c != '\n'),
        "{text:?}"
    );
    assert!(line(&text, "#7").contains("al[31mphabravo"), "{text}");
    let row = line(&text, "#13");
    assert!(row.contains("wide wide"), "{text}");
    assert!(row.contains("red"), "the state stays in sight:\n{text}");
    assert!(!text.contains("ENDMARK"), "the title is cut:\n{text}");

    world
        .runtime
        .block_on(save_selected_bug(&world.db.pool, long_id))
        .unwrap();
    let shown = selected(&world.pane());
    for want in ["#13", "wide wide", "red"] {
        assert!(shown.contains(want), "{want:?}:\n{shown}");
    }
    assert!(!shown.contains("ENDMARK"), "the title is cut:\n{shown}");
    world.drop();
}

#[test]
fn plan_bugs_the_demo_data_has_sample_bugs() {
    let mut app = PlanApp::new(demo::plan());
    let text = roadmap(&app);
    let rows: Vec<&str> = text
        .lines()
        .skip(heading(&text) + 1)
        .filter(|l| l.contains('#'))
        .collect();
    assert!(rows.len() >= 2, "sample bugs:\n{text}");
    for row in rows {
        assert!(OPEN.iter().any(|s| row.contains(s)), "a state: {row:?}");
    }

    // `j` reaches them in the demo too.
    let reached = (0..20).any(|_| {
        app.key(Key::Down);
        selected(&app).contains('#')
    });
    assert!(reached, "{}", selected(&app));
}
