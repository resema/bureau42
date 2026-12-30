//! F149 story `requirement-window`: the requirements of the selected feature
//! and the window of one of them (SYS-87, SYS-88, SYS-89), after the drawing
//! `plan-roadmap-requirement.png`.

mod common;

use b42_board::db::{load_plan, load_selected, load_window, save_selected, save_window};
use b42_board::model::Key;
use b42_board::plan::{PlanApp, PlanView, Shared};
use b42_board::tui::{Pane, SelectedPane};
use b42_board::{demo, plan_render, selected_render};
use common::TestDb;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
    widgets::Widget,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

/// The inner size of the pane `roadmap` in the look test's grid.
const ROAD: (u16, u16) = (176, 34);
/// The inner size of the pane `plan-selected`.
const SEL: (u16, u16) = (105, 12);

const STR_FILE: &str = "docs/requirements/stakeholder.md";
const SYS_FILE: &str = "docs/requirements/system.md";

/// What `plan_view` holds.
#[derive(Default)]
struct Stored {
    selected: Option<i64>,
    link: Option<String>,
    open: Option<String>,
}

/// `plan_view` in memory: what two panes share.
#[derive(Clone, Default)]
struct Row(Rc<RefCell<Stored>>);

impl Shared for Row {
    fn selected(&mut self) -> anyhow::Result<Option<i64>> {
        Ok(self.0.borrow().selected)
    }
    fn select(&mut self, feature: i64) -> anyhow::Result<()> {
        self.0.borrow_mut().selected = Some(feature);
        Ok(())
    }
    fn window(&mut self) -> anyhow::Result<(Option<String>, Option<String>)> {
        let stored = self.0.borrow();
        Ok((stored.link.clone(), stored.open.clone()))
    }
    fn set_window(&mut self, link: Option<&str>, open: Option<&str>) -> anyhow::Result<()> {
        let mut stored = self.0.borrow_mut();
        stored.link = link.map(str::to_owned);
        stored.open = open.map(str::to_owned);
        Ok(())
    }
}

/// The two panes of the tab on the same data and the same `plan_view`.
struct Tab {
    view: PlanView,
    row: Row,
    road: PlanApp,
    sel: SelectedPane,
}

impl Tab {
    /// Both panes with the feature of issue `issue` selected.
    fn new(view: PlanView, issue: i32) -> Tab {
        let row = Row::default();
        let id = view.features().find(|f| f.issue == issue).unwrap().id;
        row.0.borrow_mut().selected = Some(id);
        let road = PlanApp::new(view.clone()).with_shared(Box::new(row.clone()));
        let sel = SelectedPane(PlanApp::new(view.clone()).with_shared(Box::new(row.clone())));
        let mut tab = Tab {
            view,
            row,
            road,
            sel,
        };
        tab.settle();
        tab
    }

    /// What the loops of the panes do within 250 ms of a change.
    fn settle(&mut self) {
        std::thread::sleep(Duration::from_millis(250));
        if Pane::sync(&mut self.road) {
            Pane::set_data(&mut self.road, self.view.clone());
        }
        if Pane::sync(&mut self.sel) {
            Pane::set_data(&mut self.sel, self.view.clone());
        }
    }

    /// A key in the pane `plan-selected`, which must not quit.
    fn in_sel(&mut self, key: Key) {
        assert!(!Pane::key(&mut self.sel, key), "{key:?} does not quit");
        self.settle();
    }

    /// A key in the pane `roadmap`, which must not quit.
    fn in_road(&mut self, key: Key) {
        assert!(!Pane::key(&mut self.road, key), "{key:?} does not quit");
        self.settle();
    }

    /// From the selected pane: `tab` to the link number `n` (from 1) and `enter`.
    fn open(&mut self, n: usize) {
        for _ in 0..n {
            self.in_sel(Key::Tab);
        }
        self.in_sel(Key::Enter);
    }

    fn road(&self) -> String {
        plan_render::frame_text(&self.road, ROAD.0, ROAD.1)
    }

    fn sel(&self) -> String {
        selected_render::frame_text(&self.sel.0, SEL.0, SEL.1)
    }
}

type Look = (Color, Color, Modifier);

/// The style of the cell where `word` begins.
fn look_in(widget: impl Widget, size: (u16, u16), word: &str) -> Look {
    let area = Rect::new(0, 0, size.0, size.1);
    let mut buf = Buffer::empty(area);
    widget.render(area, &mut buf);
    let lines: Vec<String> = (0..size.1)
        .map(|y| (0..size.0).map(|x| buf[(x, y)].symbol()).collect())
        .collect();
    let (x, y) = lines
        .iter()
        .enumerate()
        .find_map(|(y, l)| l.find(word).map(|b| (l[..b].chars().count(), y)))
        .unwrap_or_else(|| panic!("no {word:?}:\n{}", lines.join("\n")));
    let cell = &buf[(x as u16, y as u16)];
    (cell.fg, cell.bg, cell.modifier)
}

fn sel_look(tab: &Tab, word: &str) -> Look {
    look_in(selected_render::Screen(&tab.sel.0), SEL, word)
}

fn road_look(tab: &Tab, word: &str) -> Look {
    look_in(plan_render::Screen(&tab.road), ROAD, word)
}

fn assert_has(text: &str, wants: &[&str]) {
    for want in wants {
        assert!(text.contains(want), "missing {want:?} in:\n{text}");
    }
}

fn assert_lacks(text: &str, gone: &[&str]) {
    for g in gone {
        assert!(!text.contains(g), "{g:?} must not be in:\n{text}");
    }
}

/// The line of the selected pane that begins with the label `label`.
fn labelled(text: &str, label: &str) -> String {
    text.lines()
        .find(|l| l.trim_start().starts_with(label))
        .unwrap_or_else(|| panic!("no line {label:?}:\n{text}"))
        .to_owned()
}

/// A repository `demo` with milestone and feature F20 in `state`.
async fn database(state: &str) -> TestDb {
    let db = TestDb::migrated().await;
    db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
        .await
        .unwrap();
    db.exec("insert into milestones (name, demo) values ('VAT on the invoice', 'it works')")
        .await
        .unwrap();
    db.exec(&format!(
        "insert into features (repo_id, issue_number, title, state, milestone_id, started_at) \
         select r.id, 20, 'VAT lines on the invoice', '{state}', m.id, now() \
         from repos r, milestones m"
    ))
    .await
    .unwrap();
    db
}

/// A requirement of the default branch of `demo`, or with `branch` one of the
/// unmerged branch of feature F20.
async fn requirement(
    db: &TestDb,
    id: &str,
    title: &str,
    text: &str,
    of: Option<&str>,
    branch: bool,
) {
    let file = if id.starts_with("StR") {
        STR_FILE
    } else {
        SYS_FILE
    };
    sqlx::query(
        "insert into requirements (repo_id, feature_id, id, title, text, file, str_id) \
         select r.id, case when $6 then f.id end, $1, $2, $3, $4, $5 \
         from repos r join features f on f.repo_id = r.id \
         where r.name = 'demo' and f.issue_number = 20",
    )
    .bind(id)
    .bind(title)
    .bind(text)
    .bind(file)
    .bind(of)
    .bind(branch)
    .execute(&db.pool)
    .await
    .unwrap();
}

/// Feature F20 fulfils these.
async fn fulfils(db: &TestDb, ids: &[&str]) {
    for id in ids {
        db.exec(&format!(
            "insert into feature_requirements (feature_id, requirement_id) \
             select id, '{id}' from features where issue_number = 20"
        ))
        .await
        .unwrap();
    }
}

/// The reserved blocks of F20: its requirements are from it.
async fn reserved(db: &TestDb) {
    for (kind, first, count) in [("StR", 2, 1), ("SYS", 20, 3)] {
        db.exec(&format!(
            "insert into feature_ids (feature_id, kind, first, count) \
             select id, '{kind}', {first}, {count} from features where issue_number = 20"
        ))
        .await
        .unwrap();
    }
}

/// Story `n` of F20.
async fn story(db: &TestDb, n: i32, title: &str, state: &str, builds: &str) {
    db.exec(&format!(
        "insert into stories (feature_id, story_id, position, n, title, after, paths, spec, \
         state, builds) select id, 's{n}', {n} - 1, {n}, '{title}', '{{}}', '{{x.rs}}', 's', \
         '{state}', '{{{builds}}}' from features where issue_number = 20"
    ))
    .await
    .unwrap();
}

const STR_TEXT: &str = "The accountant sees on the invoice how much VAT each rate adds, without a \
                        calculator.";
const SYS_TEXT: &str = "THE SYSTEM SHALL compute the VAT amount of each rate on the invoice.";

/// The drawing's F20 in Postgres: StR-2, SYS-20 to SYS-22 and four stories, one
/// shipped.
async fn drawing() -> TestDb {
    let db = database("building").await;
    requirement(&db, "StR-2", "See the VAT per rate", STR_TEXT, None, false).await;
    for (id, title, text) in [
        ("SYS-20", "Amount per rate", SYS_TEXT),
        ("SYS-21", "One line per rate", "One line per rate."),
        ("SYS-22", "Rounding per line", "Each line is rounded."),
    ] {
        requirement(&db, id, title, text, Some("StR-2"), false).await;
    }
    fulfils(&db, &["StR-2", "SYS-20", "SYS-21", "SYS-22"]).await;
    reserved(&db).await;
    story(&db, 1, "VAT amount per rate", "shipped", "SYS-20").await;
    story(&db, 2, "one line per rate", "building", "SYS-21").await;
    story(&db, 3, "rounding per line", "ready", "SYS-22").await;
    story(
        &db,
        4,
        "demo: two rates on one invoice",
        "waiting",
        "SYS-21",
    )
    .await;
    db
}

async fn tab_of(db: &TestDb) -> Tab {
    Tab::new(load_plan(&db.pool).await.unwrap(), 20)
}

#[tokio::test]
async fn f149_the_selected_pane_lists_the_requirements_by_id_and_title() {
    let db = drawing().await;
    // A requirement the feature does not fulfil is not listed.
    requirement(&db, "StR-9", "Something else", "Else.", None, false).await;
    let text = tab_of(&db).await.sel();
    let stakeholder = labelled(&text, "stakeholder");
    assert_has(&stakeholder, &["StR-2 See the VAT per rate"]);
    assert_lacks(&stakeholder, &["SYS-", "none yet"]);
    let system = labelled(&text, "system");
    assert_has(
        &system,
        &[
            "SYS-20 Amount per rate",
            "SYS-21 One line per rate",
            "SYS-22 Rounding per line",
        ],
    );
    assert_lacks(&text, &["StR-9", "Something else"]);
    // The actions stay in the pane.
    assert_has(&text, &["K earlier", "i new idea", "j/k h/l select"]);
    db.drop().await;
}

#[tokio::test]
async fn f149_the_selected_pane_says_none_yet_without_requirements() {
    let db = database("idea").await;
    let mut tab = tab_of(&db).await;
    let text = tab.sel();
    assert_has(&labelled(&text, "stakeholder"), &["none yet"]);
    assert_has(&labelled(&text, "system"), &["none yet"]);
    // Without a link there is nothing to open.
    let before = tab.road();
    tab.open(1);
    assert_eq!(tab.road(), before);

    requirement(&db, "StR-2", "See the VAT per rate", STR_TEXT, None, false).await;
    fulfils(&db, &["StR-2"]).await;
    let text = tab_of(&db).await.sel();
    let stakeholder = labelled(&text, "stakeholder");
    assert_has(&stakeholder, &["StR-2 See the VAT per rate"]);
    assert_lacks(&stakeholder, &["none yet"]);
    assert_has(&labelled(&text, "system"), &["none yet"]);
    db.drop().await;
}

#[test]
fn f149_the_demo_data_lists_the_drawings_requirements() {
    let text = Tab::new(demo::plan(), 20).sel();
    assert_has(
        &labelled(&text, "stakeholder"),
        &["StR-2 See the VAT per rate"],
    );
    assert_has(
        &labelled(&text, "system"),
        &[
            "SYS-20 Amount per rate",
            "SYS-21 One line per rate",
            "SYS-22 Rounding per line",
        ],
    );
}

#[test]
fn f149_the_demo_data_opens_the_drawings_window() {
    let mut app = PlanApp::new(demo::plan());
    assert!(!app.key(Key::Tab));
    assert!(!app.key(Key::Enter));
    let text = plan_render::frame_text(&app, ROAD.0, ROAD.1);
    assert_has(
        &text,
        &[
            "stakeholder requirement",
            "StR-2 See the VAT per rate",
            "not yet fulfilled · 1 of 4 stories shipped",
            "The accountant sees on the invoice",
            "calculator.",
            "system requirements that serve it",
            "SYS-20 Amount per rate",
            "SYS-21 One line per rate",
            "SYS-22 Rounding per line",
            "built by",
            "■ F20.1 VAT amount per rate · shipped",
            "● F20.2 one line per rate · building",
            "○ F20.3 rounding per line · ready",
            "· F20.4 demo: two rates on one invoice · waiting",
            "from F20 VAT lines on the invoice · docs/requirements/stakeholder.md",
            "esc close",
        ],
    );
}

#[tokio::test]
async fn f149_a_requirements_window_shows_text_status_links_and_stories() {
    let db = drawing().await;
    // Another repository's requirement of the same number is not this one.
    db.exec("insert into repos (name, github) values ('other', 'o/other')")
        .await
        .unwrap();
    db.exec(&format!(
        "insert into requirements (repo_id, id, title, text, file) \
         select id, 'StR-2', 'Foreign title', 'Foreign text.', '{STR_FILE}' \
         from repos where name = 'other'"
    ))
    .await
    .unwrap();
    let mut tab = tab_of(&db).await;
    assert_lacks(&tab.road(), &["The accountant sees", "esc close"]);

    // Given a selected feature with one of four stories shipped, when the
    // owner opens its stakeholder requirement.
    tab.open(1);
    let text = tab.road();
    assert_has(
        &text,
        &[
            "stakeholder requirement",
            "StR-2 See the VAT per rate",
            "not yet fulfilled · 1 of 4 stories shipped",
            "The accountant sees on the invoice",
            "calculator.",
            "system requirements that serve it",
            "SYS-20 Amount per rate",
            "SYS-21 One line per rate",
            "SYS-22 Rounding per line",
            "built by",
            "■ F20.1 VAT amount per rate · shipped",
            "● F20.2 one line per rate · building",
            "○ F20.3 rounding per line · ready",
            "· F20.4 demo: two rates on one invoice · waiting",
            "from F20 VAT lines on the invoice · docs/requirements/stakeholder.md",
            "esc close",
        ],
    );
    assert_lacks(&text, &["Foreign"]);
    // The window is drawn by the roadmap pane only.
    assert_lacks(&tab.sel(), &["The accountant sees", "esc close"]);
    db.drop().await;
}

#[tokio::test]
async fn f149_tab_moves_to_the_next_link_and_both_panes_share_it() {
    let db = drawing().await;
    let mut tab = tab_of(&db).await;
    let links = [
        "StR-2 See",
        "SYS-20 Amount",
        "SYS-21 One",
        "SYS-22 Rounding",
    ];
    let plain: Vec<Look> = links.iter().map(|l| sel_look(&tab, l)).collect();
    // Keys in either pane move the one focus; after the last comes the first.
    for (press, focus) in [0, 1, 2, 3, 0].into_iter().enumerate() {
        if press % 2 == 0 {
            tab.in_sel(Key::Tab);
        } else {
            tab.in_road(Key::Tab);
        }
        for (i, link) in links.iter().enumerate() {
            let look = sel_look(&tab, link);
            if i == focus {
                assert_ne!(look, plain[i], "press {press}: {link} is in focus");
            } else {
                assert_eq!(look, plain[i], "press {press}: {link} is not");
            }
        }
    }
    db.drop().await;
}

#[tokio::test]
async fn f149_enter_opens_the_link_in_focus_from_either_pane() {
    let db = drawing().await;
    let mut tab = tab_of(&db).await;
    tab.in_road(Key::Tab);
    tab.in_road(Key::Tab);
    tab.in_road(Key::Enter);
    let text = tab.road();
    // SYS-20's one story is shipped.
    assert_has(
        &text,
        &[
            "system requirement",
            "SYS-20 Amount per rate",
            "fulfilled",
            "compute the VAT amount",
            "serves the stakeholder requirement",
            "StR-2 See the VAT per rate",
            "■ F20.1 VAT amount per rate · shipped",
            "from F20 VAT lines on the invoice · docs/requirements/system.md",
        ],
    );
    assert_lacks(
        &text,
        &["not yet fulfilled", "F20.2 one line per rate · building"],
    );
    db.drop().await;
}

#[tokio::test]
async fn f149_each_linked_requirement_opens_from_the_window() {
    let db = drawing().await;
    // It serves StR-2, but this feature does not list it.
    requirement(
        &db,
        "SYS-30",
        "Print the rates",
        "Rates are printed.",
        Some("StR-2"),
        false,
    )
    .await;
    let mut tab = tab_of(&db).await;
    tab.open(1);
    let plain = road_look(&tab, "SYS-30 Print");

    // The fourth link of the window is SYS-30.
    for _ in 0..4 {
        tab.in_road(Key::Tab);
    }
    assert_ne!(road_look(&tab, "SYS-30 Print"), plain, "the link in focus");
    tab.in_road(Key::Enter);
    assert_has(
        &tab.road(),
        &[
            "SYS-30 Print the rates",
            "Rates are printed.",
            "serves the stakeholder requirement",
        ],
    );
    assert_lacks(&tab.road(), &["The accountant sees"]);

    // And back through its link, this time with the keys of the other pane.
    tab.in_sel(Key::Tab);
    tab.in_sel(Key::Enter);
    assert_has(
        &tab.road(),
        &[
            "The accountant sees on the invoice",
            "system requirements that serve it",
        ],
    );
    assert_lacks(&tab.road(), &["Rates are printed."]);
    db.drop().await;
}

#[tokio::test]
async fn f149_esc_closes_the_window_in_either_pane() {
    let db = drawing().await;
    let mut tab = tab_of(&db).await;
    for in_road in [false, true] {
        tab.open(1);
        assert_has(&tab.road(), &["The accountant sees", "esc close"]);
        if in_road {
            tab.in_road(Key::Esc);
        } else {
            tab.in_sel(Key::Esc);
        }
        assert_lacks(&tab.road(), &["The accountant sees", "esc close"]);
        assert_eq!(tab.row.0.borrow().open, None);
    }
    // Without a window `esc` quits, as before.
    assert!(Pane::key(&mut tab.road, Key::Esc));
    assert!(Pane::key(&mut tab.sel, Key::Esc));
    db.drop().await;
}

#[tokio::test]
async fn f149_a_refresh_keeps_the_window_open() {
    let db = drawing().await;
    let mut tab = tab_of(&db).await;
    tab.open(1);
    let view = load_plan(&db.pool).await.unwrap();
    Pane::set_data(&mut tab.road, view);
    tab.settle();
    assert_has(&tab.road(), &["The accountant sees", "esc close"]);
    db.drop().await;
}

#[tokio::test]
async fn f149_the_window_reads_fulfilled_once_every_story_is_shipped() {
    let db = drawing().await;
    db.exec("update stories set state = 'shipped' where n < 4")
        .await
        .unwrap();
    db.exec("update stories set state = 'satisfied' where n = 4")
        .await
        .unwrap();
    let mut tab = tab_of(&db).await;
    tab.open(1);
    let text = tab.road();
    assert_has(&text, &["StR-2 See the VAT per rate", "fulfilled"]);
    assert_lacks(&text, &["not yet fulfilled"]);
    db.drop().await;
}

#[tokio::test]
async fn f149_the_window_reads_proposed_or_no_story_yet_without_a_story() {
    // Before `cut-ok` the text is the branch's and reads `proposed`.
    for (state, branch, status) in [
        ("shaped", true, "proposed"),
        ("building", false, "no story yet"),
    ] {
        let db = database(state).await;
        requirement(&db, "StR-2", "See the VAT per rate", STR_TEXT, None, branch).await;
        fulfils(&db, &["StR-2"]).await;
        reserved(&db).await;
        let mut tab = tab_of(&db).await;
        tab.open(1);
        let text = tab.road();
        assert_has(
            &text,
            &["The accountant sees on the invoice", status, "esc close"],
        );
        assert_lacks(&text, &["fulfilled", "stories shipped"]);
        db.drop().await;
    }
}

#[tokio::test]
async fn f149_untrusted_requirement_text_loses_its_control_characters() {
    let db = database("building").await;
    requirement(
        &db,
        "StR-2",
        "Bad\u{1b}]title\u{7}",
        "Before\u{1b}[31mAfter\u{7} bell\u{9b}2J\n\nSecond paragraph.",
        None,
        false,
    )
    .await;
    fulfils(&db, &["StR-2"]).await;
    let mut tab = tab_of(&db).await;
    tab.open(1);
    let (road, sel) = (tab.road(), tab.sel());
    for text in [&road, &sel] {
        assert!(
            text.chars().all(|c| c == '\n' || !c.is_control()),
            "a control character in:\n{text:?}"
        );
        assert_has(text, &["StR-2 Bad]title"]);
    }
    assert_has(&road, &["Before[31mAfter bell2J", "Second paragraph."]);
    db.drop().await;
}

#[tokio::test]
async fn f149_the_windows_text_is_wrapped_to_the_pane() {
    let db = database("building").await;
    let words: Vec<String> = (1..=60).map(|i| format!("word{i:02}")).collect();
    requirement(&db, "StR-2", "Long line", &words.join(" "), None, false).await;
    fulfils(&db, &["StR-2"]).await;
    let mut tab = tab_of(&db).await;
    tab.open(1);
    for width in [ROAD.0, 70] {
        let text = plan_render::frame_text(&tab.road, width, ROAD.1);
        for word in &words {
            assert!(text.contains(word), "{width}: {word} is lost:\n{text}");
        }
        assert!(
            text.lines()
                .all(|l| l.chars().count() <= usize::from(width)),
            "{text}"
        );
    }
    db.drop().await;
}

#[tokio::test]
async fn f149_a_long_requirement_text_scrolls() {
    let db = database("building").await;
    let paragraphs: Vec<String> = (1..=100).map(|i| format!("paragraph{i:03}")).collect();
    requirement(
        &db,
        "StR-2",
        "Long text",
        &paragraphs.join("\n\n"),
        None,
        false,
    )
    .await;
    fulfils(&db, &["StR-2"]).await;
    let mut tab = tab_of(&db).await;
    let selected = tab.row.0.borrow().selected;
    tab.open(1);
    let top = tab.road();
    assert_has(&top, &["paragraph001"]);
    assert_lacks(&top, &["paragraph100", STR_FILE]);

    // `j` scrolls the open window down, to its last line.
    for _ in 0..300 {
        assert!(!Pane::key(&mut tab.road, Key::Down));
    }
    let bottom = tab.road();
    assert_has(&bottom, &["paragraph100", STR_FILE]);
    assert_lacks(&bottom, &["paragraph001"]);
    assert_eq!(tab.row.0.borrow().selected, selected, "no other feature");

    // And `k` up again.
    for _ in 0..300 {
        assert!(!Pane::key(&mut tab.road, Key::Up));
    }
    assert_has(&tab.road(), &["paragraph001"]);
    db.drop().await;
}

#[tokio::test]
async fn f149_the_link_and_the_window_are_stored_in_plan_view() {
    let db = database("building").await;
    assert_eq!(load_window(&db.pool).await.unwrap(), (None, None));

    // Also before any feature was selected.
    save_window(&db.pool, Some("SYS-20"), None).await.unwrap();
    assert_eq!(
        load_window(&db.pool).await.unwrap(),
        (Some("SYS-20".into()), None)
    );
    let id: i64 = sqlx::query_scalar("select id from features")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    save_selected(&db.pool, id).await.unwrap();
    save_window(&db.pool, None, Some("StR-2")).await.unwrap();
    assert_eq!(
        load_window(&db.pool).await.unwrap(),
        (None, Some("StR-2".into()))
    );
    assert_eq!(load_selected(&db.pool).await.unwrap(), Some(id));
    let rows: Vec<(Option<String>, Option<String>)> =
        sqlx::query_as("select link, open_window from plan_view")
            .fetch_all(&db.pool)
            .await
            .unwrap();
    assert_eq!(rows, [(None, Some("StR-2".into()))]);
    db.drop().await;
}
