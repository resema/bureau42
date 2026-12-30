//! Draws the DB pane (SYS-45): the database in two lines, the "to watch" list with the selected
//! line explained, and the tables with their row counts. Read only.

use crate::dbpane::{DbApp, Level, fmt_age, fmt_size};
use crate::prs_render::wrap;
use crate::render::{BLUE, DIM, GREEN, RED, SELECTED, TEXT, YELLOW, buffer_text, clip, put};
use b42_store::heartbeat::PASS_EVERY;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Widget,
};

pub struct Screen<'a>(pub &'a DbApp);

/// The background of the box that explains the selected line.
const NOTE: Color = Color::Rgb(0x16, 0x16, 0x1E);
/// Width of the tables' detail column.
const DETAIL_W: usize = 19;

fn dim() -> Style {
    Style::default().fg(DIM)
}

fn fg(c: Color) -> Style {
    Style::default().fg(c)
}

fn bold(c: Color) -> Style {
    Style::default().fg(c).add_modifier(Modifier::BOLD)
}

fn level_color(l: Level) -> Color {
    match l {
        Level::Ok => GREEN,
        Level::Warn => YELLOW,
    }
}

fn level_icon(l: Level) -> &'static str {
    match l {
        Level::Ok => "✓",
        Level::Warn => "◆",
    }
}

impl Widget for Screen<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let app = self.0;
        let v = &app.view;
        let w = area.width as usize;
        let h = area.height as usize;
        let mut y: u16 = 0;
        let mut row = |line: Line<'_>, bg: Option<Color>, y: &mut u16| {
            put(buf, area, *y, line, bg);
            *y += 1;
        };

        let migration = match &v.migration {
            Some((n, d)) if d.is_empty() => format!("migration {n}"),
            Some((n, d)) => format!("migration {n} {d}"),
            None => "no migration".to_owned(),
        };
        let name = if v.name.is_empty() {
            "database"
        } else {
            &v.name
        };
        let at = if v.host.is_empty() {
            String::new()
        } else {
            format!(" @ {}", v.host)
        };
        row(
            Line::styled(
                clip(
                    &format!("{name}{at} · {migration} · {}", fmt_size(v.size_bytes)),
                    w,
                ),
                dim(),
            ),
            None,
            &mut y,
        );
        let (beat, colour) = match v.heartbeat_age {
            Some(age) if v.heartbeat_fresh() => (format!("{} ago", fmt_age(age)), GREEN),
            Some(age) => (format!("{} ago, stale", fmt_age(age)), RED),
            None => ("never".to_owned(), RED),
        };
        row(
            Line::from(vec![
                Span::styled("daemon heartbeat ", dim()),
                Span::styled(beat, fg(colour)),
                Span::styled(format!(" · pass every {} s", PASS_EVERY.as_secs()), dim()),
            ]),
            None,
            &mut y,
        );
        let conns = &v.connections;
        row(
            Line::from(vec![
                Span::styled("connections ", dim()),
                Span::styled(
                    format!("{} of {} used", conns.used(), conns.max),
                    fg(if conns.high() { YELLOW } else { GREEN }),
                ),
            ]),
            None,
            &mut y,
        );
        y += 1;

        row(Line::styled("to watch", bold(BLUE)), None, &mut y);
        for (i, wt) in v.watch.iter().enumerate() {
            let sel = i == app.selected;
            let c = level_color(wt.level);
            let count = wt.count.to_string();
            let label_w = w.saturating_sub(5 + count.chars().count());
            row(
                Line::from(vec![
                    Span::styled(if sel { "▸" } else { " " }, fg(BLUE)),
                    Span::styled(format!("{} ", level_icon(wt.level)), fg(c)),
                    Span::styled(format!("{:<label_w$} ", clip(&wt.label, label_w)), fg(TEXT)),
                    Span::styled(count, fg(c)),
                ]),
                sel.then_some(SELECTED),
                &mut y,
            );
        }
        if let Some(wt) = app.current() {
            y += 1;
            for l in wrap(&wt.why, w.saturating_sub(2)).into_iter().take(3) {
                row(
                    Line::styled(format!(" {l}"), fg(Color::Rgb(0xA9, 0xB1, 0xD6))),
                    Some(NOTE),
                    &mut y,
                );
            }
            for l in wt.holds.iter().take(4) {
                row(
                    Line::styled(clip(&format!(" {l}"), w), dim()),
                    Some(NOTE),
                    &mut y,
                );
            }
        }
        y += 1;

        row(Line::styled("tables", bold(BLUE)), None, &mut y);
        let rows_w = 4;
        let detail_w = DETAIL_W.min(w.saturating_sub(rows_w + 3));
        let name_w = w.saturating_sub(rows_w + detail_w + 2).max(1);
        row(
            Line::styled(
                format!(
                    "{:<name_w$} {:>rows_w$} {}",
                    "table",
                    "rows",
                    clip("detail", detail_w)
                ),
                dim(),
            ),
            None,
            &mut y,
        );
        for t in &v.tables {
            row(
                Line::from(vec![
                    Span::styled(format!("{:<name_w$} ", clip(&t.name, name_w)), fg(TEXT)),
                    Span::styled(format!("{:>rows_w$} ", t.rows), fg(TEXT)),
                    Span::styled(clip(&t.detail, detail_w), dim()),
                ]),
                None,
                &mut y,
            );
        }
        y += 1;
        row(Line::styled("connections", bold(BLUE)), None, &mut y);
        for (name, n) in &conns.holders {
            let name = if name.is_empty() { "(no name)" } else { name };
            let name_w = w.saturating_sub(rows_w + 1).max(1);
            row(
                Line::styled(
                    format!("{:<name_w$} {n:>rows_w$}", clip(name, name_w)),
                    fg(TEXT),
                ),
                None,
                &mut y,
            );
        }
        if h >= 2 {
            let more = app
                .message
                .clone()
                .unwrap_or_else(|| "read only · j/k select · q quit".to_owned());
            put(
                buf,
                area,
                (h - 1) as u16,
                Line::styled(clip(&more, w), dim()),
                None,
            );
        }
    }
}

/// One frame as plain text, without styling.
pub fn frame_text(app: &DbApp, width: u16, height: u16) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    Screen(app).render(area, &mut buf);
    buffer_text(&buf, area)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dbpane::DbApp;
    use crate::demo;
    use crate::model::Key;

    #[test]
    fn sys45_the_header_shows_database_migration_size_and_heartbeat() {
        let text = frame_text(&DbApp::new(demo::db()), 60, 40);
        for want in [
            "b42 @ localhost:5442 · migration 19 · 761 MB",
            "daemon heartbeat 2 s ago · pass every 5 s",
            "to watch",
            "▸✓ runs running",
            "✓ features stuck over 1 h (not final)",
            "◆ queue entries failed today",
            "tables",
            "ok 12 · failed 3",
            "read only · j/k select · q quit",
        ] {
            assert!(text.contains(want), "{want}\n{text}");
        }
        assert!(
            !text.contains("budget"),
            "no budget line while none is stored"
        );
    }

    #[test]
    fn sys45_the_selected_watch_line_says_why_it_matters_and_what_it_holds() {
        let mut app = DbApp::new(demo::db());
        let text = frame_text(&app, 60, 40);
        assert!(
            text.contains("b42d marks it lost at the next start"),
            "{text}"
        );
        assert!(text.contains("none running"), "{text}");
        for _ in 0..3 {
            app.key(Key::Down);
        }
        let text = frame_text(&app, 60, 40);
        assert!(text.contains("▸◆ queue entries failed today"), "{text}");
        assert!(
            text.contains("Each failure costs a rerun or a Rebase"),
            "{text}"
        );
        assert!(text.contains("PR #31 · conflict with main"), "{text}");
    }

    #[test]
    fn sys45_a_stale_or_missing_heartbeat_is_red_and_says_so() {
        let mut v = demo::db();
        v.heartbeat_age = Some(40.0);
        let text = frame_text(&DbApp::new(v.clone()), 60, 40);
        assert!(text.contains("40 s ago, stale"), "{text}");
        v.heartbeat_age = None;
        let text = frame_text(&DbApp::new(v), 60, 40);
        assert!(text.contains("daemon heartbeat never"), "{text}");
    }

    #[test]
    fn bug318_the_pane_shows_used_of_max_and_who_holds_the_connections() {
        let text = frame_text(&DbApp::new(demo::db()), 60, 50);
        for want in ["connections 11 of 100 used", "b42d", "b42 db"] {
            assert!(text.contains(want), "{want}\n{text}");
        }
    }

    #[test]
    fn sys45_a_narrow_pane_keeps_to_its_width() {
        let text = frame_text(&DbApp::new(demo::db()), 36, 40);
        for l in text.lines() {
            assert!(l.chars().count() <= 36, "{l:?}");
        }
    }
}
