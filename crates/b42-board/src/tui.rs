//! The interactive Board: redraws every 2 s, `q` quits.

use crate::model::BoardView;
use crate::render::Screen;
use ratatui::{
    Terminal,
    crossterm::{
        event::{self, Event, KeyCode, KeyEventKind},
        execute,
        terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
    },
    prelude::CrosstermBackend,
};
use std::time::{Duration, Instant};

pub const REFRESH: Duration = Duration::from_secs(2);

/// Run until `q`. `load` is called at start and every [`REFRESH`].
pub fn run(mut load: impl FnMut() -> anyhow::Result<BoardView>) -> anyhow::Result<()> {
    let mut view = load()?;
    enable_raw_mode()?;
    execute!(std::io::stdout(), EnterAlternateScreen)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(std::io::stdout()))?;
    let result = event_loop(&mut terminal, &mut view, &mut load);
    disable_raw_mode()?;
    execute!(std::io::stdout(), LeaveAlternateScreen)?;
    result
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    view: &mut BoardView,
    load: &mut impl FnMut() -> anyhow::Result<BoardView>,
) -> anyhow::Result<()> {
    let mut last = Instant::now();
    loop {
        terminal.draw(|f| f.render_widget(Screen(view), f.area()))?;
        let wait = REFRESH.saturating_sub(last.elapsed());
        if event::poll(wait.min(Duration::from_millis(250)))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
            && matches!(key.code, KeyCode::Char('q') | KeyCode::Esc)
        {
            return Ok(());
        }
        if last.elapsed() >= REFRESH {
            *view = load()?;
            last = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{demo, render};

    #[test]
    fn demo_screen_shows_every_section_and_item() {
        let text = render::frame_text(&demo::view(), 100, 30);
        for want in [
            "NEEDS YOU",
            "RUNNING",
            "SHIPPED TODAY",
            "demo#21",
            "intent:",
            "[approve]",
            "demo#16",
            "exception: CI red after retry",
            "[retry] [drop]",
            "demo#17",
            "fixing",
            "run 34",
            "0:41",
            "Shape",
            "3 shipped · 0.22 pu",
            "rounding of exact halves",
            "discount loses a cent",
            "odd VAT rates rounded",
            "PR #15",
            "b25bcb1",
            "daemon ●",
            "q quit",
        ] {
            assert!(text.contains(want), "missing {want:?} in:\n{text}");
        }
        assert_eq!(text.lines().count(), 30);
        assert!(text.lines().all(|l| l.chars().count() <= 100));
    }

    #[test]
    fn empty_view_says_so() {
        let text = render::frame_text(&Default::default(), 100, 30);
        assert!(text.contains("nothing needs you"));
        assert!(text.contains("nothing runs"));
        assert!(text.contains("nothing yet"));
    }

    #[test]
    fn writes_screen_snapshot_when_asked() {
        if let Ok(path) = std::env::var("B42_BOARD_SNAPSHOT") {
            std::fs::write(path, render::frame_text(&demo::view(), 100, 30)).unwrap();
        }
    }
}
