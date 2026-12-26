//! The interactive panes: redraw and reload every 2 s (SYS-28), `q` quits.

use crate::cost::{CostApp, CostView};
use crate::dbpane::{DbApp, DbView};
use crate::feature::{FeatureApp, FeatureView};
use crate::model::{App, BoardView, Key};
use crate::plan::{PlanApp, PlanView};
use crate::prs::{PrsApp, PrsView};
use crate::steps::StepsView;
use ratatui::{
    Terminal,
    buffer::Buffer,
    crossterm::{
        event::{self, Event, KeyCode, KeyEventKind},
        execute,
        terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
    },
    layout::Rect,
    prelude::CrosstermBackend,
    widgets::Widget,
};
use std::time::{Duration, Instant};

pub const REFRESH: Duration = Duration::from_secs(2);

/// What the loop needs of a pane.
pub trait Pane {
    type Data;
    fn draw(&self, area: Rect, buf: &mut Buffer);
    fn set_data(&mut self, data: Self::Data);
    /// Take what another pane changed; `true` to reload the data now.
    fn sync(&mut self) -> bool {
        false
    }
    /// `true` once when what the keys act on was replaced under them: keys
    /// typed before the new screen is drawn are then dropped.
    fn take_replaced(&mut self) -> bool {
        false
    }
    /// `true` to quit.
    fn key(&mut self, key: Key) -> bool;
    /// Shown in the pane when a refresh failed.
    fn set_error(&mut self, _error: Option<String>) {}
    /// `true` while a text line takes every key (the inbox pane's note).
    fn editing(&self) -> bool {
        false
    }
    /// Letters this pane answers to, besides the common keys.
    fn letters(&self) -> &'static str {
        ""
    }
}

impl Pane for App {
    type Data = BoardView;
    fn draw(&self, area: Rect, buf: &mut Buffer) {
        crate::render::Screen(self).render(area, buf);
    }
    fn set_data(&mut self, data: BoardView) {
        App::set_data(self, data);
    }
    fn sync(&mut self) -> bool {
        App::sync(self)
    }
    fn key(&mut self, key: Key) -> bool {
        App::key(self, key)
    }
    fn set_error(&mut self, error: Option<String>) {
        if let Some(e) = error {
            self.message = Some(e);
        }
    }
}

/// The steps pane has no keys but `q`.
pub struct StepsPane(pub StepsView);

impl Pane for StepsPane {
    type Data = StepsView;
    fn draw(&self, area: Rect, buf: &mut Buffer) {
        crate::steps_render::Screen(&self.0).render(area, buf);
    }
    fn set_data(&mut self, data: StepsView) {
        self.0 = data;
    }
    fn key(&mut self, key: Key) -> bool {
        matches!(key, Key::Quit | Key::Esc)
    }
}

/// The PRs pane: j/k select a pull request, page keys scroll its brief, `q` quits.
impl Pane for PrsApp {
    type Data = PrsView;
    fn draw(&self, area: Rect, buf: &mut Buffer) {
        crate::prs_render::Screen(self).render(area, buf);
    }
    fn set_data(&mut self, data: PrsView) {
        PrsApp::set_data(self, data);
    }
    fn key(&mut self, key: Key) -> bool {
        PrsApp::key(self, key)
    }
    fn set_error(&mut self, error: Option<String>) {
        if error.is_some() {
            self.message = error;
        }
    }
}

/// The cost pane: j/k select a run, page keys scroll its handoff, `q` quits.
impl Pane for CostApp {
    type Data = CostView;
    fn draw(&self, area: Rect, buf: &mut Buffer) {
        crate::cost_render::Screen(self).render(area, buf);
    }
    fn set_data(&mut self, data: CostView) {
        CostApp::set_data(self, data);
    }
    fn key(&mut self, key: Key) -> bool {
        CostApp::key(self, key)
    }
    fn set_error(&mut self, error: Option<String>) {
        if error.is_some() {
            self.message = error;
        }
    }
}

/// The DB pane: j/k select a line of "to watch", `q` quits.
impl Pane for DbApp {
    type Data = DbView;
    fn draw(&self, area: Rect, buf: &mut Buffer) {
        crate::dbpane_render::Screen(self).render(area, buf);
    }
    fn set_data(&mut self, data: DbView) {
        DbApp::set_data(self, data);
    }
    fn key(&mut self, key: Key) -> bool {
        DbApp::key(self, key)
    }
    fn set_error(&mut self, error: Option<String>) {
        if error.is_some() {
            self.message = error;
        }
    }
}

/// The feature rail and spec panes: j/k move or scroll, `q` quits.
impl Pane for FeatureApp {
    type Data = FeatureView;
    fn draw(&self, area: Rect, buf: &mut Buffer) {
        crate::feature_render::Screen(self).render(area, buf);
    }
    fn set_data(&mut self, data: FeatureView) {
        FeatureApp::set_data(self, data);
    }
    fn key(&mut self, key: Key) -> bool {
        FeatureApp::key(self, key)
    }
    fn set_error(&mut self, error: Option<String>) {
        if error.is_some() {
            self.message = error;
        }
    }
}

/// The plan pane: j/k move, enter or space fold, `m` grabs a feature for a milestone, `n` makes a
/// milestone, `q` quits.
impl Pane for PlanApp {
    type Data = PlanView;
    fn draw(&self, area: Rect, buf: &mut Buffer) {
        crate::plan_render::Screen(self).render(area, buf);
    }
    fn set_data(&mut self, data: PlanView) {
        PlanApp::set_data(self, data);
    }
    fn key(&mut self, key: Key) -> bool {
        PlanApp::key(self, key)
    }
    fn set_error(&mut self, error: Option<String>) {
        if error.is_some() {
            self.message = error;
        }
    }
    fn editing(&self) -> bool {
        PlanApp::editing(self)
    }
    fn letters(&self) -> &'static str {
        " mn"
    }
}

fn map_key(code: KeyCode, editing: bool, letters: &str) -> Option<Key> {
    if editing {
        return Some(match code {
            KeyCode::Char(c) => Key::Char(c),
            KeyCode::Backspace => Key::Backspace,
            KeyCode::Enter => Key::Enter,
            KeyCode::Esc => Key::Esc,
            _ => return None,
        });
    }
    Some(match code {
        KeyCode::Char(c) if letters.contains(c) => Key::Char(c),
        KeyCode::Char('q') => Key::Quit,
        KeyCode::Esc => Key::Esc,
        KeyCode::Tab => Key::Tab,
        KeyCode::Char(c @ '1'..='9') => Key::Digit(c),
        KeyCode::Up | KeyCode::Char('k') => Key::Up,
        KeyCode::Down | KeyCode::Char('j') => Key::Down,
        KeyCode::Enter => Key::Enter,
        // J/K (shift) scroll the detail or brief; j/k above select. PgUp/PgDn still work.
        KeyCode::PageUp | KeyCode::Char('K') => Key::PageUp,
        KeyCode::PageDown | KeyCode::Char('J') => Key::PageDown,
        _ => return None,
    })
}

/// Run until `q`. `load` is called every [`REFRESH`]; a failed refresh keeps
/// the old data and says so in the pane.
pub fn run<P: Pane>(
    mut pane: P,
    mut load: impl FnMut() -> anyhow::Result<P::Data>,
) -> anyhow::Result<()> {
    enable_raw_mode()?;
    execute!(std::io::stdout(), EnterAlternateScreen)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(std::io::stdout()))?;
    let result = event_loop(&mut terminal, &mut pane, &mut load);
    disable_raw_mode()?;
    execute!(std::io::stdout(), LeaveAlternateScreen)?;
    result
}

fn event_loop<P: Pane>(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    pane: &mut P,
    load: &mut impl FnMut() -> anyhow::Result<P::Data>,
) -> anyhow::Result<()> {
    let mut last = Instant::now() - REFRESH;
    loop {
        if last.elapsed() >= REFRESH {
            match load() {
                Ok(d) => pane.set_data(d),
                Err(e) => pane.set_error(Some(format!("refresh failed: {e:#}"))),
            }
            last = Instant::now();
        }
        let reload = pane.sync();
        if pane.take_replaced() {
            // Typed while the old screen was up: never for what is drawn next.
            while event::poll(Duration::ZERO)? {
                event::read()?;
            }
        }
        terminal.draw(|f| {
            let area = f.area();
            pane.draw(area, f.buffer_mut());
        })?;
        if reload {
            last = Instant::now() - REFRESH;
        }
        let wait = REFRESH.saturating_sub(last.elapsed());
        if event::poll(wait.min(Duration::from_millis(100)))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
            && let Some(k) = map_key(key.code, pane.editing(), pane.letters())
            && pane.key(k)
        {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::model::App;
    use crate::{demo, plan_render, prs_render, render, steps_render};

    const SIZES: [(u16, u16); 2] = [(60, 30), (40, 30)];

    #[test]
    fn shift_j_and_k_scroll_while_lowercase_j_and_k_select() {
        use super::map_key;
        use crate::model::Key;
        use ratatui::crossterm::event::KeyCode::{Char, PageDown, PageUp};
        // The inbox pane's letters; J/K are not among them.
        let inbox = "asdryon";
        for letters in ["", " ", inbox] {
            assert_eq!(map_key(Char('j'), false, letters), Some(Key::Down));
            assert_eq!(map_key(Char('k'), false, letters), Some(Key::Up));
            assert_eq!(map_key(Char('J'), false, letters), Some(Key::PageDown));
            assert_eq!(map_key(Char('K'), false, letters), Some(Key::PageUp));
            assert_eq!(map_key(PageDown, false, letters), Some(Key::PageDown));
            assert_eq!(map_key(PageUp, false, letters), Some(Key::PageUp));
        }
        // Typing a note: J and K are text.
        assert_eq!(map_key(Char('J'), true, inbox), Some(Key::Char('J')));
    }

    fn check_fits(text: &str, w: u16, h: u16) {
        assert_eq!(text.lines().count(), h as usize, "{text}");
        assert!(
            text.lines().all(|l| l.chars().count() <= w as usize),
            "too wide:\n{text}"
        );
    }

    #[test]
    fn demo_panel_needs_view_shows_its_items_and_the_footer() {
        for (w, h) in SIZES {
            let text = render::frame_text(&App::new(demo::board()), w, h);
            check_fits(&text, w, h);
            for want in [
                "needs you 3",
                "running 4",
                "shipped 3",
                "needs you · 3",
                "◆ demo F21",
                "gift wrapping",
                "approve the intent? · 4m",
                "demo#16",
                "CI red after retry",
                "retry or drop · 12m",
                "◆ PR #29",
                "Q2: may the board chat act?",
                "design decision · 1 of 3 open",
                "enter answer · tab view · prefix+i",
                "daemon ● last pass ok 18:29:40",
            ] {
                assert!(text.contains(want), "{w}x{h}: missing {want:?} in:\n{text}");
            }
        }
    }

    #[test]
    fn demo_panel_running_and_shipped_views() {
        for (w, h) in SIZES {
            let mut app = App::new(demo::board());
            app.key(crate::model::Key::Tab);
            let text = render::frame_text(&app, w, h);
            check_fits(&text, w, h);
            for want in [
                "running · 4",
                "shape · run 35",
                "fix · run 34",
                "waiting for CI",
                "PR #19",
            ] {
                assert!(text.contains(want), "{w}x{h}: missing {want:?} in:\n{text}");
            }
            app.key(crate::model::Key::Tab);
            let text = render::frame_text(&app, w, h);
            check_fits(&text, w, h);
            for want in [
                "shipped today · 3 · 0.22 pu",
                "✓ demo#10",
                "rounding of exact halves",
                "PR #11",
                "5dc864b",
            ] {
                assert!(text.contains(want), "{w}x{h}: missing {want:?} in:\n{text}");
            }
        }
    }

    #[test]
    fn enter_shows_the_answer_command_in_the_footer() {
        let mut app = App::new(demo::board());
        app.key(crate::model::Key::Enter);
        let text = render::frame_text(&app, 60, 30);
        assert!(
            text.contains("answer: b42 inbox answer 21 approve|send back|drop"),
            "{text}"
        );
    }

    #[test]
    fn empty_panel_says_so_in_each_view() {
        let mut app = App::new(Default::default());
        for want in [
            "nothing needs you",
            "nothing runs",
            "nothing shipped yet today",
        ] {
            let text = render::frame_text(&app, 40, 30);
            assert!(text.contains(want), "{text}");
            app.key(crate::model::Key::Tab);
        }
    }

    #[test]
    fn a_long_list_scrolls_to_the_selection() {
        let mut data = demo::board();
        data.needs_you = (0..30)
            .map(|i| crate::model::NeedsYou {
                id: i,
                reference: format!("demo#{i}"),
                kind: "question".into(),
                title: "q".into(),
                options: vec!["yes".into()],
                age_secs: 0,
                detail: None,
            })
            .collect();
        let mut app = App::new(data);
        for _ in 0..29 {
            app.key(crate::model::Key::Down);
        }
        let text = render::frame_text(&app, 40, 30);
        assert!(text.contains("demo#29"), "{text}");
        assert!(!text.contains("demo#0 "), "{text}");
    }

    #[test]
    fn demo_steps_screen_shows_both_lanes() {
        for (w, h) in SIZES {
            let text = steps_render::frame_text(&demo::steps(), w, h);
            check_fits(&text, w, h);
            for want in [
                "features",
                "bugs",
                "idea",
                "shape",
                "◆ T1",
                "design",
                "◆ T2",
                "planned",
                "demo F21",
                "intake",
                "reproduce",
                "CI",
                "queue",
                "shipped",
                "demo#17 demo#16",
                "demo F20",
            ] {
                assert!(text.contains(want), "{w}x{h}: missing {want:?} in:\n{text}");
            }
        }
    }

    #[test]
    fn steps_screen_lights_only_steps_that_need_you() {
        let area = ratatui::layout::Rect::new(0, 0, 60, 30);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        ratatui::widgets::Widget::render(steps_render::Screen(&demo::steps()), area, &mut buf);
        let bg_of = |label: &str| {
            let text = render::buffer_text(&buf, area);
            let y = text.lines().position(|l| l.contains(label)).unwrap() as u16;
            buf[(5, y)].bg
        };
        assert_eq!(bg_of("◆ T1"), render::SELECTED);
        assert_eq!(bg_of("design"), ratatui::style::Color::Reset);
        assert_eq!(bg_of("demo#17"), render::SELECTED);
    }

    #[test]
    fn demo_plan_screen_shows_milestones_features_and_stories() {
        for (w, h) in [(80, 30), (50, 30)] {
            let app = crate::plan::PlanApp::new(demo::plan());
            let text = plan_render::frame_text(&app, w, h);
            check_fits(&text, w, h);
            for want in [
                "plan · 2 milestones · 5 features · 4 stories",
                "◎ M1  VAT on the invoice",
                "no milestone",
                "■ demo F12",
                "▾ ■ demo F20",
                "F20.1 S1",
                "VAT amou",
                "F20.4 S4",
                "S2 S3",
                "shipped",
                "building",
                "waiting",
                "◆ demo F21",
                "○ demo F25",
                "j/k · ⏎ fold · space mark · m move · n milestone",
            ] {
                assert!(text.contains(want), "{w}x{h}: missing {want:?} in:\n{text}");
            }
        }
        let wide = plan_render::frame_text(&crate::plan::PlanApp::new(demo::plan()), 80, 30);
        assert!(wide.contains("planned · 4 stories · 1 shipped"), "{wide}");
        assert!(wide.contains("T1 · needs you"), "{wide}");
        assert!(wide.contains("open · 1 of 2 accepted"), "{wide}");
    }

    #[test]
    fn plan_screen_folds_lights_the_selection_and_says_when_empty() {
        let mut app = crate::plan::PlanApp::new(demo::plan());
        app.key(crate::model::Key::Down);
        app.key(crate::model::Key::Enter);
        let text = plan_render::frame_text(&app, 80, 30);
        assert!(text.contains("▸ ■ demo F20"), "{text}");
        assert!(!text.contains("VAT amount per rate"), "{text}");
        let area = ratatui::layout::Rect::new(0, 0, 80, 30);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        ratatui::widgets::Widget::render(plan_render::Screen(&app), area, &mut buf);
        assert_eq!(buf[(7, 3)].bg, render::SELECTED);
        assert_ne!(buf[(7, 4)].bg, render::SELECTED);
        assert_ne!(
            buf[(5, 2)].bg,
            render::SELECTED,
            "the milestone row is not lit"
        );
        let empty = plan_render::frame_text(&crate::plan::PlanApp::new(Default::default()), 60, 12);
        assert!(empty.contains("no features yet"), "{empty}");
    }

    #[test]
    fn plan_screen_shows_a_grab_a_new_milestone_prompt_and_the_footer_of_each() {
        use crate::model::Key;
        let mut app = crate::plan::PlanApp::new(demo::plan());
        app.selected = app
            .rows()
            .iter()
            .position(|r| matches!(*r, crate::plan::Row::Feature(2, 0)))
            .unwrap();
        app.key(Key::Char('m'));
        app.key(Key::Down);
        let text = plan_render::frame_text(&app, 80, 30);
        check_fits(&text, 80, 30);
        assert!(text.contains("move demo F23 to M2 gift orders"), "{text}");
        assert!(
            text.contains("j/k choose milestone · enter drop · esc cancel"),
            "{text}"
        );
        let area = ratatui::layout::Rect::new(0, 0, 80, 30);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        ratatui::widgets::Widget::render(plan_render::Screen(&app), area, &mut buf);
        let y = (0..30)
            .find(|&y| {
                (0..80)
                    .map(|x| buf[(x, y)].symbol().to_owned())
                    .collect::<String>()
                    .contains("◎ M2")
            })
            .unwrap();
        assert_eq!(
            buf[(5, y)].bg,
            render::SELECTED,
            "the chosen milestone is lit"
        );
        app.key(Key::Esc);
        let mut app = crate::plan::PlanApp::new(demo::plan());
        app.key(Key::Char('n'));
        for c in "ship it".chars() {
            app.key(Key::Char(c));
        }
        let text = plan_render::frame_text(&app, 80, 30);
        assert!(text.contains("new milestone, name: ship it"), "{text}");
        assert!(text.contains("enter next · esc cancel"), "{text}");
        app.key(Key::Enter);
        let text = plan_render::frame_text(&app, 40, 12);
        check_fits(&text, 40, 12);
        assert!(text.contains("what is true"), "{text}");
    }

    #[test]
    fn plan_screen_shows_a_mark_the_count_and_a_footer_that_fits_50_columns() {
        use crate::model::Key;
        let mut app = crate::plan::PlanApp::new(demo::plan());
        app.selected = app
            .rows()
            .iter()
            .position(|r| matches!(*r, crate::plan::Row::Feature(2, 0)))
            .unwrap();
        app.key(Key::Char(' '));
        let text = plan_render::frame_text(&app, 50, 30);
        check_fits(&text, 50, 30);
        assert!(text.contains("✓    ○ demo F23"), "{text}");
        assert!(text.contains("1 marked · n makes a milestone"), "{text}");
        assert!(text.contains("space mark"), "{text}");
        app.key(Key::Char('n'));
        let text = plan_render::frame_text(&app, 80, 30);
        assert!(
            text.contains("new milestone with 1 marked, name:"),
            "{text}"
        );
    }

    #[test]
    fn a_long_plan_scrolls_to_the_selection() {
        let mut v = demo::plan();
        v.milestones[0].features[0].stories = (0..30)
            .map(|i| crate::plan::Story {
                n: i,
                id: format!("S{i}"),
                title: "t".into(),
                after: vec![],
                paths: 1,
                state: "waiting".into(),
            })
            .collect();
        let mut app = crate::plan::PlanApp::new(v);
        for _ in 0..31 {
            app.key(crate::model::Key::Down);
        }
        let text = plan_render::frame_text(&app, 60, 12);
        assert!(text.contains("S29"), "{text}");
        assert!(!text.contains("S0 "), "{text}");
    }

    #[test]
    fn writes_screen_snapshots_when_asked() {
        if let Ok(dir) = std::env::var("B42_BOARD_SNAPSHOT_DIR") {
            let mut app = App::new(demo::board());
            std::fs::write(
                format!("{dir}/panel-needs.txt"),
                render::frame_text(&app, 60, 30),
            )
            .unwrap();
            app.key(crate::model::Key::Tab);
            std::fs::write(
                format!("{dir}/panel-running.txt"),
                render::frame_text(&app, 60, 30),
            )
            .unwrap();
            std::fs::write(
                format!("{dir}/plan.txt"),
                plan_render::frame_text(&crate::plan::PlanApp::new(demo::plan()), 80, 30),
            )
            .unwrap();
            std::fs::write(
                format!("{dir}/prs.txt"),
                prs_render::frame_text(&crate::prs::PrsApp::new(demo::prs()), 80, 30),
            )
            .unwrap();
            std::fs::write(
                format!("{dir}/cost.txt"),
                crate::cost_render::frame_text(&crate::cost::CostApp::new(demo::cost()), 120, 44),
            )
            .unwrap();
            std::fs::write(
                format!("{dir}/db.txt"),
                crate::dbpane_render::frame_text(&crate::dbpane::DbApp::new(demo::db()), 60, 40),
            )
            .unwrap();
            std::fs::write(
                format!("{dir}/steps.txt"),
                steps_render::frame_text(&demo::steps(), 60, 30),
            )
            .unwrap();
        }
    }
}
