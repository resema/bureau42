//! F149 story `roadmap-tab`: the roadmap pane, the pane of the selected feature
//! and the selection they share (SYS-80, SYS-81, SYS-89).

mod common;

use b42_board::db::{load_plan, load_selected, save_selected};
use b42_board::model::Key;
use b42_board::plan::{PlanApp, PlanView, Shared};
use b42_board::tui::Pane;
use b42_board::{demo, plan_render, selected_render};
use common::TestDb;
use ratatui::{buffer::Buffer, layout::Rect, style::Color, widgets::Widget};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

/// The inner size of the pane `roadmap` in the look test's grid.
const ROAD: (u16, u16) = (176, 34);
/// The inner size of the pane `plan-selected`.
const SEL: (u16, u16) = (105, 12);

/// `plan_view` in memory: what two panes share.
#[derive(Clone, Default)]
struct Row(Rc<RefCell<Option<i64>>>);

impl Shared for Row {
    fn selected(&mut self) -> anyhow::Result<Option<i64>> {
        Ok(*self.0.borrow())
    }
    fn select(&mut self, feature: i64) -> anyhow::Result<()> {
        *self.0.borrow_mut() = Some(feature);
        Ok(())
    }
}

/// What the pane's loop does within 250 ms of a change by the other pane.
fn settle(app: &mut PlanApp, view: &PlanView) {
    std::thread::sleep(Duration::from_millis(250));
    if Pane::sync(app) {
        app.set_data(view.clone());
    }
}

fn pane(view: &PlanView, row: &Row) -> PlanApp {
    let mut app = PlanApp::new(view.clone()).with_shared(Box::new(row.clone()));
    settle(&mut app, view);
    app
}

fn id_of(view: &PlanView, issue: i32) -> i64 {
    view.features().find(|f| f.issue == issue).unwrap().id
}

fn roadmap(app: &PlanApp) -> String {
    plan_render::frame_text(app, ROAD.0, ROAD.1)
}

fn selected(app: &PlanApp) -> String {
    selected_render::frame_text(app, SEL.0, SEL.1)
}

/// The first line with text of the selected pane: ref, title, column, milestone.
fn head(app: &PlanApp) -> String {
    selected(app)
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or_default()
        .to_owned()
}

/// The pane of the selected feature when `issue` is the one in `plan_view`.
fn pane_on(view: &PlanView, issue: i32) -> PlanApp {
    let row = Row::default();
    *row.0.borrow_mut() = Some(id_of(view, issue));
    pane(view, &row)
}

/// The column (in cells) at which `word` starts in `line`.
fn col_of(line: &str, word: &str) -> Option<usize> {
    line.find(word).map(|b| line[..b].chars().count())
}

const COLUMNS: [&str; 4] = ["done", "now", "next", "later"];

/// The roadmap as a grid: the milestone column, then the four named ones.
struct Grid {
    lines: Vec<String>,
    /// Where each of the five columns begins.
    starts: [usize; 5],
}

impl Grid {
    fn new(text: &str) -> Grid {
        let lines: Vec<String> = text.lines().map(str::to_owned).collect();
        let header = lines
            .iter()
            .find(|l| COLUMNS.iter().all(|c| l.contains(c)))
            .unwrap_or_else(|| panic!("no line names the four columns:\n{text}"));
        let mut starts = [0; 5];
        for (i, c) in COLUMNS.iter().enumerate() {
            // A card may begin one cell before the word of its column.
            starts[i + 1] = col_of(header, c).unwrap().saturating_sub(1);
        }
        assert!(
            starts.windows(2).all(|w| w[0] < w[1]),
            "done, now, next, later from left to right:\n{text}"
        );
        Grid { lines, starts }
    }

    /// The part of line `y` in column `c` (0 is the milestone column).
    fn cell(&self, y: usize, c: usize) -> String {
        let from = self.starts[c];
        let to = self.starts.get(c + 1).copied().unwrap_or(usize::MAX);
        self.lines[y]
            .chars()
            .skip(from)
            .take(to.saturating_sub(from))
            .collect()
    }

    /// The line on which the row of the milestone named `name` begins.
    fn lane(&self, name: &str) -> usize {
        (0..self.lines.len())
            .find(|&y| self.cell(y, 0).contains(name))
            .unwrap_or_else(|| panic!("no row {name:?}:\n{}", self.lines.join("\n")))
    }

    /// Every card of feature `F<n>` as (line, column); story names (`F<n>.1`)
    /// are not cards.
    fn cards(&self, reference: &str) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        for y in 0..self.lines.len() {
            for c in 0..5 {
                let cell = self.cell(y, c);
                let is_card = cell.match_indices(reference).any(|(at, m)| {
                    !cell[at + m.len()..].starts_with(|x: char| x == '.' || x.is_ascii_digit())
                });
                if is_card {
                    found.push((y, c));
                }
            }
        }
        found
    }

    /// The one card of the feature: it must stand in `column` of the row that
    /// begins at `from` and ends before `to`. Returns the card's lines.
    fn card(&self, reference: &str, column: &str, from: usize, to: usize) -> Vec<String> {
        let all = self.lines.join("\n");
        let cards = self.cards(reference);
        assert_eq!(cards.len(), 1, "{reference} once:\n{all}");
        let (y, c) = cards[0];
        assert_eq!(
            c,
            1 + COLUMNS.iter().position(|x| *x == column).unwrap(),
            "{reference} stands under {column}:\n{all}"
        );
        assert!(
            (from..to).contains(&y),
            "{reference} is in its milestone's row (lines {from}..{to}, is {y}):\n{all}"
        );
        let mut card = vec![self.cell(y, c)];
        for y in y + 1..self.lines.len().min(to) {
            let cell = self.cell(y, c);
            if cell
                .trim_matches([' ', '│', '┌', '┐', '└', '┘', '─'])
                .is_empty()
            {
                break;
            }
            card.push(cell);
        }
        card
    }
}

fn has(card: &[String], want: &str) -> bool {
    card.iter().any(|l| l.contains(want))
}

/// The line of the card that names `story` has the mark of its state before it.
fn story_marked(card: &[String], story: &str, mark: char) -> bool {
    card.iter()
        .any(|l| l.find(story).is_some_and(|at| l[..at].contains(mark)))
}

#[test]
fn f149_the_roadmap_demo_data_is_the_drawings() {
    let view = demo::plan();
    let rows: Vec<(&str, Vec<i32>)> = view
        .milestones
        .iter()
        .map(|m| {
            let mut issues: Vec<i32> = m.features.iter().map(|f| f.issue).collect();
            issues.sort_unstable();
            (m.name.as_str(), issues)
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("VAT on the invoice", vec![12, 20, 24]),
            ("gift orders", vec![21, 23, 26]),
            ("no milestone", vec![25, 27]),
        ]
    );
    for (issue, title) in [
        (12, "invoice total"),
        (20, "VAT lines on the invoice"),
        (21, "gift wrapping"),
        (23, "gift message"),
        (24, "VAT inside a gross price"),
        (25, "discount percentage"),
        (26, "gift receipt without prices"),
        (27, "export to CSV"),
    ] {
        let f = view.features().find(|f| f.issue == issue).unwrap();
        assert_eq!(f.title, title, "F{issue}");
    }
    let stories = |issue| {
        let f = view.features().find(|f| f.issue == issue).unwrap();
        f.stories
            .iter()
            .map(|s| s.state.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(stories(12), ["shipped"]);
    assert_eq!(stories(20), ["shipped", "building", "ready", "waiting"]);
}

#[test]
fn f149_the_roadmap_shows_the_demo_features_in_rows_and_columns() {
    let text = roadmap(&PlanApp::new(demo::plan()));
    let g = Grid::new(&text);
    let (m1, m2, none) = (
        g.lane("VAT on the invoice"),
        g.lane("gift orders"),
        g.lane("no milestone"),
    );
    assert!(m1 < m2 && m2 < none, "`no milestone` is last:\n{text}");
    let end = g.lines.len();

    let f12 = g.card("F12", "done", m1, m2);
    assert!(has(&f12, "23 Dec"), "the day in done:\n{text}");
    assert!(story_marked(&f12, "F12.1", '■'), "{text}");

    let f20 = g.card("F20", "now", m1, m2);
    assert!(has(&f20, "building"), "{text}");
    assert!(has(&f20, "1 of 4"), "{text}");
    for (story, mark) in [
        ("F20.1", '■'),
        ("F20.2", '●'),
        ("F20.3", '○'),
        ("F20.4", '·'),
    ] {
        assert!(story_marked(&f20, story, mark), "{mark} {story}:\n{text}");
    }
    assert!(has(&f20, "VAT amount"), "{text}");

    assert!(
        has(&g.card("F21", "now", m2, none), "waits for you"),
        "{text}"
    );

    // The place in next is one order over all rows.
    for (reference, place, from, to) in [
        ("F24", "1 ·", m1, m2),
        ("F25", "2 ·", none, end),
        ("F23", "3 ·", m2, none),
    ] {
        let card = g.card(reference, "next", from, to);
        let before = &card[0][..card[0].find(reference).unwrap()];
        assert!(before.contains(place), "{reference} is {place}:\n{text}");
    }

    assert!(has(&g.card("F26", "later", m2, none), "parked"), "{text}");
    assert!(has(&g.card("F27", "later", none, end), "parked"), "{text}");

    // No estimate, and no date for anything not done.
    assert!(!text.to_lowercase().contains("estimate"), "{text}");
    for y in 0..g.lines.len() {
        for c in [0, 2, 3, 4] {
            let cell = g.cell(y, c);
            assert!(!cell.contains(" Dec"), "a date outside done:\n{text}");
        }
    }
}

#[test]
fn f149_the_roadmap_from_postgres_puts_each_feature_in_its_column_and_row() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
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
        // (issue, state, in the milestone, rank, started)
        for (n, state, milestone, rank, started) in [
            (11, "accepted", true, "null", "now()"),
            (12, "building", true, "null", "now()"),
            (13, "idea", true, "2", "null"),
            (14, "idea", true, "1", "null"),
            (15, "idea", true, "null", "null"),
            (16, "idea", true, "3", "now()"),
            (17, "dropped", false, "null", "null"),
            (18, "idea", false, "null", "null"),
        ] {
            let milestone = if milestone {
                "(select id from milestones where name = 'alpha goal')"
            } else {
                "null"
            };
            db.exec(&format!(
                "insert into features (repo_id, issue_number, title, state, milestone_id, \
                 next_rank, started_at) select id, {n}, 'idea {n}', '{state}', {milestone}, \
                 {rank}, {started} from repos"
            ))
            .await
            .unwrap();
        }
        db.exec(
            "insert into accepts (feature_id, state, accepted_at) \
             select id, 'accepted', '2026-12-23 12:00:00+00' from features \
             where issue_number = 11",
        )
        .await
        .unwrap();
        db.exec(
            "insert into stories (feature_id, story_id, position, title, after, paths, spec, \
             state) select id, v.sid, v.pos, v.t, '{}', '{x.rs}', 's', v.st \
             from features, (values ('a', 0, 'due date', 'shipped'), \
             ('b', 1, 'discount', 'building')) v(sid, pos, t, st) where issue_number = 12",
        )
        .await
        .unwrap();

        let text = roadmap(&PlanApp::new(load_plan(&db.pool).await.unwrap()));
        let g = Grid::new(&text);
        let (alpha, beta, none) = (
            g.lane("alpha goal"),
            g.lane("beta goal"),
            g.lane("no milestone"),
        );
        // A milestone without a feature has its row too.
        assert!(alpha < beta && beta < none, "{text}");
        assert!(has(&g.card("F11", "done", alpha, beta), "23 Dec"), "{text}");
        let f12 = g.card("F12", "now", alpha, beta);
        assert!(has(&f12, "building"), "{text}");
        assert!(story_marked(&f12, "F12.1", '■'), "{text}");
        assert!(story_marked(&f12, "F12.2", '●'), "{text}");
        for (reference, place) in [("F14", "1 ·"), ("F13", "2 ·")] {
            let card = g.card(reference, "next", alpha, beta);
            let before = &card[0][..card[0].find(reference).unwrap()];
            assert!(before.contains(place), "{reference} is {place}:\n{text}");
        }
        g.card("F15", "later", alpha, beta);
        g.card("F16", "now", alpha, beta);
        assert!(g.cards("F17").is_empty(), "a dropped feature:\n{text}");
        g.card("F18", "later", none, g.lines.len());
        db.drop().await;
    });
}

#[test]
fn f149_the_roadmap_has_no_row_no_milestone_without_a_feature() {
    let mut view = demo::plan();
    view.milestones.retain(|m| m.id.is_some());
    let text = roadmap(&PlanApp::new(view));
    let g = Grid::new(&text);
    g.lane("gift orders");
    assert!(!text.contains("no milestone"), "{text}");
}

#[test]
fn f149_the_roadmap_scrolls_to_the_selected_feature() {
    let view = demo::plan();
    let row = Row::default();
    let mut app = pane(&view, &row);
    let short = plan_render::frame_text(&app, ROAD.0, 9);
    assert!(!short.contains("F27"), "{short}");

    *row.0.borrow_mut() = Some(id_of(&view, 27));
    settle(&mut app, &view);
    let short = plan_render::frame_text(&app, ROAD.0, 9);
    assert!(short.contains("F27"), "{short}");
}

#[test]
fn f149_the_roadmap_has_no_tree_fold_mark_or_grab() {
    let mut app = PlanApp::new(demo::plan());
    for key in [Key::Enter, Key::Char(' '), Key::Enter] {
        app.key(key);
    }
    let text = roadmap(&app);
    Grid::new(&text);
    assert!(text.contains("F20.1") && text.contains("F20.4"), "{text}");
    for gone in ["▾", "▸", "✓", "fold", "space mark", "marked"] {
        assert!(!text.contains(gone), "{gone:?} is gone:\n{text}");
    }
}

#[test]
fn f149_the_selected_pane_shows_ref_title_column_milestone_and_first_line() {
    let view = demo::plan();
    // The drawing has F20 selected.
    let app = PlanApp::new(view.clone());
    let line = head(&app);
    for want in ["F20", "VAT lines on the invoice", "now · M1"] {
        assert!(line.contains(want), "missing {want:?}:\n{}", selected(&app));
    }
    let text = selected(&app);
    assert!(
        text.contains("One line per VAT rate, with its amount."),
        "{text}"
    );
    assert!(text.contains("j/k h/l select"), "the hint:\n{text}");
    assert!(!text.contains("click"), "{text}");

    for (issue, column, milestone) in [
        (12, "done", "M1"),
        (24, "next", "M1"),
        (26, "later", "M2"),
        (25, "next", "no milestone"),
    ] {
        let app = pane_on(&view, issue);
        let line = head(&app);
        for want in [format!("F{issue}").as_str(), column, milestone] {
            assert!(line.contains(want), "missing {want:?}:\n{}", selected(&app));
        }
    }
}

#[test]
fn f149_the_selected_pane_shows_the_first_line_of_the_issue_body() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let db = TestDb::migrated().await;
        db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
            .await
            .unwrap();
        db.exec("insert into milestones (name, demo) values ('alpha goal', 'it works')")
            .await
            .unwrap();
        db.exec(
            "insert into features (repo_id, issue_number, title, body, milestone_id, next_rank) \
             select r.id, 31, 'export as CSV', E'All invoices in one file.\\nSecond line of it.', \
             m.id, 1 from repos r, milestones m",
        )
        .await
        .unwrap();
        let view = load_plan(&db.pool).await.unwrap();
        let app = pane_on(&view, 31);
        let line = head(&app);
        let milestone = format!("M{}", view.milestones[0].id.unwrap());
        for want in ["F31", "export as CSV", "next", milestone.as_str()] {
            assert!(line.contains(want), "missing {want:?}:\n{}", selected(&app));
        }
        let text = selected(&app);
        assert!(text.contains("All invoices in one file."), "{text}");
        assert!(!text.contains("Second line"), "{text}");
        db.drop().await;
    });
}

/// The background under the card of `reference` on the roadmap.
fn card_bg(app: &PlanApp, reference: &str) -> Color {
    let area = Rect::new(0, 0, ROAD.0, ROAD.1);
    let mut buf = Buffer::empty(area);
    plan_render::Screen(app).render(area, &mut buf);
    let text = roadmap(app);
    let g = Grid::new(&text);
    let cards = g.cards(reference);
    assert_eq!(cards.len(), 1, "{reference} once:\n{text}");
    let y = cards[0].0;
    let x = col_of(&g.lines[y], reference).unwrap();
    buf[(x as u16, y as u16)].bg
}

#[test]
fn f149_j_k_h_l_select_a_card_on_the_roadmap() {
    let view = demo::plan();
    let row = Row::default();
    let mut app = pane(&view, &row);
    let letters = Pane::letters(&app);
    assert!(
        letters.contains('h') && letters.contains('l'),
        "{letters:?}"
    );

    let lit = card_bg(&app, "F20");
    let plain = card_bg(&app, "F24");
    assert_ne!(lit, plain, "the selected card is lit");

    for (key, issue) in [
        (Key::Char('l'), 24),
        (Key::Char('h'), 20),
        (Key::Char('h'), 12),
        (Key::Char('l'), 20),
        (Key::Down, 21),
        (Key::Up, 20),
        (Key::Down, 21),
        (Key::Char('l'), 23),
        (Key::Char('l'), 26),
    ] {
        assert!(!app.key(key), "{key:?} does not quit");
        let reference = format!("F{issue}");
        assert!(
            head(&app).contains(&reference),
            "{key:?} selects {reference}:\n{}",
            selected(&app)
        );
        assert_eq!(*row.0.borrow(), Some(id_of(&view, issue)), "{key:?}");
        assert_eq!(card_bg(&app, &reference), lit, "{reference} is lit");
    }
}

#[test]
fn f149_the_selection_of_one_pane_is_seen_by_the_other_within_250_ms() {
    let view = demo::plan();
    let row = Row::default();
    let mut roadmap_pane = pane(&view, &row);
    let mut selected_pane = pane(&view, &row);
    assert!(head(&selected_pane).contains("F20"));

    roadmap_pane.key(Key::Down);
    settle(&mut selected_pane, &view);
    assert!(
        head(&selected_pane).contains("F21"),
        "{}",
        selected(&selected_pane)
    );

    // And the other way: the keys work in either pane.
    selected_pane.key(Key::Up);
    selected_pane.key(Key::Char('l'));
    settle(&mut roadmap_pane, &view);
    assert!(
        head(&roadmap_pane).contains("F24"),
        "{}",
        selected(&roadmap_pane)
    );
    assert_ne!(card_bg(&roadmap_pane, "F24"), card_bg(&roadmap_pane, "F20"));
}

#[tokio::test]
async fn f149_the_selection_is_the_one_row_of_plan_view() {
    let db = TestDb::migrated().await;
    db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
        .await
        .unwrap();
    db.exec(
        "insert into features (repo_id, issue_number, title) \
         select id, n, 't' from repos, (values (41), (42)) v(n)",
    )
    .await
    .unwrap();
    let ids: Vec<i64> = sqlx::query_scalar("select id from features order by issue_number")
        .fetch_all(&db.pool)
        .await
        .unwrap();
    assert_eq!(load_selected(&db.pool).await.unwrap(), None);
    for &id in &ids {
        save_selected(&db.pool, id).await.unwrap();
        assert_eq!(load_selected(&db.pool).await.unwrap(), Some(id));
        let rows: Vec<Option<i64>> = sqlx::query_scalar("select feature_id from plan_view")
            .fetch_all(&db.pool)
            .await
            .unwrap();
        assert_eq!(rows, [Some(id)]);
    }
    db.drop().await;
}
