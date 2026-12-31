//! F188 story `start-key`: `s` on a selected bug puts it first (arc42 05 "Plan
//! tab").

mod common;

use anyhow::{Result, bail};
use b42_board::db::load_plan;
use b42_board::model::Key;
use b42_board::plan::{Bug, PlanApp, PlanView, Writer};
use b42_board::tui::{Pane, SelectedPane};
use b42_board::{demo, plan_render, selected_render};
use b42_store::first;
use common::TestDb;
use ratatui::{buffer::Buffer, layout::Rect, widgets::Widget};
use std::cell::RefCell;
use std::rc::Rc;
use tokio::runtime::{Handle, Runtime};

/// The inner size of the pane `roadmap` in the look test's grid, made tall
/// enough that nothing scrolls off.
const ROAD: (u16, u16) = (176, 80);
/// The inner size of the pane `plan-selected`.
const SEL: (u16, u16) = (105, 12);

/// A writer that records the bugs it is asked to start, as issue number and
/// repository, and refuses with `refuse` when set. Any other call fails.
#[derive(Clone, Default)]
struct Fake {
    started: Rc<RefCell<Vec<(i32, String)>>>,
    refuse: Option<&'static str>,
}

impl Fake {
    fn started(&self) -> Vec<(i32, String)> {
        self.started.borrow().clone()
    }
}

impl Writer for Fake {
    fn earlier(&mut self, _: i64) -> Result<()> {
        panic!("`s` plans no feature")
    }
    fn later(&mut self, _: i64) -> Result<()> {
        panic!("`s` plans no feature")
    }
    fn park(&mut self, _: i64) -> Result<()> {
        panic!("`s` plans no feature")
    }
    fn release(&mut self, _: i64) -> Result<()> {
        panic!("`s` plans no feature")
    }
    fn add(&mut self, _: i64, _: i64) -> Result<()> {
        panic!("`s` plans no feature")
    }
    fn move_to(&mut self, _: i64, _: i64) -> Result<()> {
        panic!("`s` plans no feature")
    }
    fn remove(&mut self, _: i64) -> Result<()> {
        panic!("`s` plans no feature")
    }
    fn new_milestone(&mut self, _: &str, _: &str) -> Result<()> {
        panic!("`s` plans no feature")
    }
    fn new_idea(&mut self, _: Option<i64>, _: Option<i64>, _: &str) -> Result<()> {
        panic!("`s` plans no feature")
    }
    fn start_bug(&mut self, issue: i32, repo: &str) -> Result<()> {
        self.started.borrow_mut().push((issue, repo.to_owned()));
        match self.refuse {
            Some(text) => bail!(text),
            None => Ok(()),
        }
    }
}

fn bug(id: i64, repo: &str, issue: i32) -> Bug {
    Bug {
        id,
        issue,
        reference: format!("{repo}#{issue}"),
        title: format!("bug {id}"),
        state: "recorded".into(),
        chosen: false,
    }
}

/// The demo roadmap with the bugs `demo#1`, `demo#2` and `other#2`.
fn view() -> PlanView {
    let mut view = demo::plan();
    view.bugs = vec![
        bug(101, "demo", 1),
        bug(102, "demo", 2),
        bug(103, "other", 2),
    ];
    view
}

fn app(fake: &Fake) -> PlanApp {
    PlanApp::new(view()).with_writer(Box::new(fake.clone()))
}

/// `j` until the bug with row id `id` is selected.
fn select_bug(app: &mut PlanApp, id: i64) {
    for _ in 0..50 {
        if app.selected_bug().is_some_and(|b| b.id == id) {
            return;
        }
        app.key(Key::Down);
    }
    panic!("`j` does not reach bug {id}");
}

fn road_text(app: &PlanApp) -> String {
    plan_render::frame_text(app, ROAD.0, ROAD.1)
}

fn selected_text(app: &PlanApp) -> String {
    selected_render::frame_text(app, SEL.0, SEL.1)
}

#[test]
fn start_key_s_on_a_selected_bug_calls_the_writer_at_once() {
    let fake = Fake::default();
    let mut road = app(&fake);
    select_bug(&mut road, 102);
    // The pane's loop passes `s` on only when the pane names it.
    assert!(Pane::letters(&road).contains('s'), "`s` reaches the pane");
    assert!(!Pane::key(&mut road, Key::Char('s')), "`s` does not quit");
    assert_eq!(fake.started(), [(2, "demo".to_owned())]);
    assert!(!Pane::editing(&road), "without a question");
    assert_eq!(road.notice(), None);
}

#[test]
fn start_key_s_acts_in_the_selected_pane_too() {
    let fake = Fake::default();
    let mut pane = SelectedPane(app(&fake));
    select_bug(&mut pane.0, 103);
    assert!(Pane::letters(&pane).contains('s'), "`s` reaches the pane");
    assert!(!Pane::key(&mut pane, Key::Char('s')), "`s` does not quit");
    // The repository is the selected bug's: `demo` has a bug #2 as well.
    assert_eq!(fake.started(), [(2, "other".to_owned())]);
    assert!(!Pane::editing(&pane), "without a question");
}

#[test]
fn start_key_s_does_nothing_on_a_feature_and_calls_only_for_a_bug() {
    let fake = Fake::default();
    let mut app = app(&fake);
    let feature = app.selected().expect("a feature is selected").1.id;
    let before = app.view.clone();
    assert!(!app.key(Key::Char('s')));
    assert_eq!(fake.started(), [], "no call for a feature");
    assert_eq!(app.notice(), None);
    assert!(!app.asking());
    assert_eq!(app.view, before);
    assert_eq!(app.selected().expect("still selected").1.id, feature);

    select_bug(&mut app, 101);
    app.key(Key::Char('s'));
    assert_eq!(fake.started(), [(1, "demo".to_owned())]);
}

#[test]
fn start_key_a_refusal_shows_in_that_pane_and_nothing_changes() {
    let fake = Fake {
        refuse: Some("bug #2 is fixing"),
        ..Default::default()
    };
    let mut app = app(&fake);
    select_bug(&mut app, 102);
    let before = app.view.clone();
    app.key(Key::Char('s'));
    assert_eq!(fake.started().len(), 1);
    for text in [road_text(&app), selected_text(&app)] {
        assert!(text.contains("bug #2 is fixing"), "{text}");
    }
    assert_eq!(app.view, before);
    assert_eq!(app.selected_bug().map(|b| b.id), Some(102));
}

#[test]
fn start_key_the_hint_line_names_the_key() {
    let mut app = PlanApp::new(view());
    select_bug(&mut app, 102);
    let text = selected_text(&app);
    let hint = text
        .lines()
        .find(|l| l.contains("j/k h/l select"))
        .unwrap_or_else(|| panic!("no hint line:\n{text}"));
    assert!(
        hint.split(|c: char| !c.is_alphanumeric() && c != '\'')
            .any(|word| word == "s"),
        "the hint names `s`: {hint:?}"
    );
}

/// A writer on Postgres that calls what `b42 bug start` calls.
struct Real {
    pool: sqlx::PgPool,
    runtime: Handle,
}

impl Writer for Real {
    fn earlier(&mut self, _: i64) -> Result<()> {
        bail!("not part of this test")
    }
    fn later(&mut self, _: i64) -> Result<()> {
        bail!("not part of this test")
    }
    fn park(&mut self, _: i64) -> Result<()> {
        bail!("not part of this test")
    }
    fn release(&mut self, _: i64) -> Result<()> {
        bail!("not part of this test")
    }
    fn add(&mut self, _: i64, _: i64) -> Result<()> {
        bail!("not part of this test")
    }
    fn move_to(&mut self, _: i64, _: i64) -> Result<()> {
        bail!("not part of this test")
    }
    fn remove(&mut self, _: i64) -> Result<()> {
        bail!("not part of this test")
    }
    fn new_milestone(&mut self, _: &str, _: &str) -> Result<()> {
        bail!("not part of this test")
    }
    fn new_idea(&mut self, _: Option<i64>, _: Option<i64>, _: &str) -> Result<()> {
        bail!("not part of this test")
    }
    fn start_bug(&mut self, issue: i32, repo: &str) -> Result<()> {
        self.runtime
            .block_on(first::choose(&self.pool, issue, Some(repo)))
            .map(|_| ())
    }
}

/// A database with the repository `demo` and its recorded bugs #1 and #2.
async fn db() -> TestDb {
    let db = TestDb::migrated().await;
    db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
        .await
        .unwrap();
    db.exec(
        "insert into bugs (repo_id, issue_number, title, state) \
         select id, n, 'bug ' || n, 'recorded' from repos, generate_series(1, 2) n",
    )
    .await
    .unwrap();
    db
}

/// The issue numbers of the chosen bugs.
async fn choice(db: &TestDb) -> Vec<i32> {
    sqlx::query_scalar("select b.issue_number from bug_first f join bugs b on b.id = f.bug_id")
        .fetch_all(&db.pool)
        .await
        .unwrap()
}

/// The roadmap with its styles, so that the mark is compared too.
fn road_cells(app: &PlanApp) -> Buffer {
    let area = Rect::new(0, 0, ROAD.0, ROAD.1);
    let mut buf = Buffer::empty(area);
    plan_render::Screen(app).render(area, &mut buf);
    buf
}

#[test]
fn start_key_s_on_2_gives_the_choice_and_the_mark_of_bug_start_2() {
    let runtime = Runtime::new().unwrap();
    let (keyed, commanded) = runtime.block_on(async { (db().await, db().await) });
    let load = |db: &TestDb| runtime.block_on(load_plan(&db.pool)).unwrap();
    let second = |view: &PlanView| view.bugs.iter().find(|b| b.issue == 2).unwrap().id;

    // What `b42 bug start 2` leaves.
    runtime
        .block_on(first::choose(&commanded.pool, 2, None))
        .unwrap();
    let mut want = PlanApp::new(load(&commanded));
    let id = second(&want.view);
    select_bug(&mut want, id);

    let view = load(&keyed);
    let id = second(&view);
    let writer = Real {
        pool: keyed.pool.clone(),
        runtime: runtime.handle().clone(),
    };
    let mut app = PlanApp::new(view).with_writer(Box::new(writer));
    select_bug(&mut app, id);
    app.key(Key::Char('s'));
    assert_eq!(app.notice(), None);
    assert_eq!(runtime.block_on(choice(&keyed)), [2]);
    assert_eq!(runtime.block_on(choice(&commanded)), [2]);
    app.set_data(load(&keyed));
    assert_eq!(app.view, want.view);
    assert_eq!(road_cells(&app), road_cells(&want), "{}", road_text(&app));

    runtime.block_on(async {
        keyed.drop().await;
        commanded.drop().await;
    });
}
