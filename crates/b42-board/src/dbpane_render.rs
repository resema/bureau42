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

        row(
            Line::from(vec![
                Span::styled(" db · postgres", bold(BLUE)),
                Span::styled(" · read only", dim()),
            ]),
            None,
            &mut y,
        );
        let migration = match &v.migration {
            Some((n, d)) => format!("migration {n} {d}"),
            None => "no migration".to_owned(),
        };
        row(
            Line::styled(
                clip(
                    &format!(
                        " {} · {migration} · {}",
                        if v.name.is_empty() {
                            "database"
                        } else {
                            &v.name
                        },
                        fmt_size(v.size_bytes)
                    ),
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
                Span::styled(" daemon heartbeat ", dim()),
                Span::styled(beat, fg(colour)),
                Span::styled(format!(" · pass every {} s", PASS_EVERY.as_secs()), dim()),
            ]),
            None,
            &mut y,
        );
        y += 1;

        row(Line::styled(" to watch", bold(BLUE)), None, &mut y);
        for (i, wt) in v.watch.iter().enumerate() {
            let sel = i == app.selected;
            let c = level_color(wt.level);
            let count = wt.count.to_string();
            let label_w = w.saturating_sub(5 + count.chars().count() + 1);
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
                    None,
                    &mut y,
                );
            }
            for l in wt.holds.iter().take(4) {
                row(Line::styled(clip(&format!(" {l}"), w), dim()), None, &mut y);
            }
        }
        y += 1;

        row(Line::styled(" tables", bold(BLUE)), None, &mut y);
        let rows_w = 7;
        let name_w = 16usize.min(w.saturating_sub(rows_w + 3));
        let detail_w = w.saturating_sub(1 + name_w + 1 + rows_w + 1);
        row(
            Line::styled(
                format!(
                    " {:<name_w$} {:>rows_w$} {}",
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
                    Span::styled(format!(" {:<name_w$} ", clip(&t.name, name_w)), fg(TEXT)),
                    Span::styled(format!("{:>rows_w$} ", t.rows), fg(TEXT)),
                    Span::styled(clip(&t.detail, detail_w), dim()),
                ]),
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
                Line::styled(clip(&format!(" {more}"), w), dim()),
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
            "db · postgres · read only",
            "b42 · migration 20 handoff · 761 MB",
            "daemon heartbeat 2 s ago · pass every 5 s",
            "to watch",
            "▸✓ runs running",
            "◆ queue entries failed today",
            "tables",
            "step_runs             15 succeeded 12 · failed 3",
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
        assert!(text.contains("run 36 · running 3 m"), "{text}");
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
    fn sys45_a_narrow_pane_keeps_to_its_width() {
        let text = frame_text(&DbApp::new(demo::db()), 36, 40);
        for l in text.lines() {
            assert!(l.chars().count() <= 36, "{l:?}");
        }
    }
}
