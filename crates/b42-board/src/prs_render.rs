//! Draws the PRs pane: one row per open pull request, then the brief of the selected one
//! (its newest handoff). Colours and layout follow the other board panes.

use crate::prs::{Ci, PrRow, PrsApp, Wait};
use crate::render::{BLUE, DIM, GREEN, RED, SELECTED, TEXT, YELLOW, buffer_text, clip, put};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Widget,
};

pub struct Screen<'a>(pub &'a PrsApp);

/// From this width on a row has the words; below it the short forms.
const WIDE: usize = 56;

fn dim() -> Style {
    Style::default().fg(DIM)
}

fn wait_color(w: Wait) -> Color {
    match w {
        Wait::Owner(_) => YELLOW,
        Wait::Exception => RED,
        Wait::Step => BLUE,
        Wait::Ci | Wait::Queue | Wait::Next => TEXT,
    }
}

fn ci_color(c: Ci) -> Color {
    match c {
        Ci::Green => GREEN,
        Ci::Red => RED,
        Ci::Pending => YELLOW,
        Ci::None => DIM,
    }
}

fn pr_line(r: &PrRow, selected: bool, width: usize) -> Line<'static> {
    let mark = if selected { "▸" } else { " " };
    let number = format!("#{}", r.number);
    let wide = width >= WIDE;
    let (wait, ci) = if wide {
        (r.wait.label(), r.ci.label().to_owned())
    } else {
        (r.wait.short().to_owned(), "●".to_owned())
    };
    let (wait_w, ci_w) = if wide { (15, 7) } else { (5, 1) };
    Line::from(vec![
        Span::styled(format!("{mark}"), Style::default().fg(BLUE)),
        Span::styled(format!("{number:<5} "), Style::default().fg(TEXT)),
        Span::styled(
            format!("{:<9} ", clip(&r.reference, 9)),
            Style::default().fg(TEXT),
        ),
        Span::styled(format!("{:<7} ", clip(&r.step, 7)), dim()),
        Span::styled(
            format!("{:<wait_w$} ", clip(&wait, wait_w)),
            Style::default().fg(wait_color(r.wait)),
        ),
        Span::styled(
            format!("{:<ci_w$}", clip(&ci, ci_w)),
            Style::default().fg(ci_color(r.ci)),
        ),
    ])
}

/// `text` cut into lines of at most `width` characters, at spaces where it can.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for raw in text.lines() {
        let mut line = String::new();
        for word in raw.split(' ') {
            let mut word = word.to_owned();
            // A word longer than the pane is cut.
            while word.chars().count() > width {
                if !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                }
                out.push(word.chars().take(width).collect());
                word = word.chars().skip(width).collect();
            }
            let need = line.chars().count() + usize::from(!line.is_empty()) + word.chars().count();
            if need > width && !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(&word);
        }
        out.push(line);
    }
    out
}

fn brief_line(l: &str) -> Line<'static> {
    if l.starts_with('#') {
        Line::styled(
            format!(" {l}"),
            Style::default().fg(BLUE).add_modifier(Modifier::BOLD),
        )
    } else {
        Line::styled(format!(" {l}"), Style::default().fg(TEXT))
    }
}

impl Widget for Screen<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let app = self.0;
        let w = area.width as usize;
        let h = area.height as usize;
        put(
            buf,
            area,
            0,
            Line::from(vec![
                Span::styled(
                    " prs",
                    Style::default().fg(BLUE).add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!(" · {} open", app.view.rows.len()), dim()),
            ]),
            None,
        );
        // The list takes what it needs, but never more than 2/5 of the pane.
        let list = app.view.rows.len().clamp(1, (h * 2 / 5).max(2));
        let top = app.selected.saturating_sub(list - 1);
        if app.view.rows.is_empty() {
            put(
                buf,
                area,
                1,
                Line::styled(" no open pull requests", dim()),
                None,
            );
        }
        for (i, r) in app.view.rows.iter().enumerate().skip(top).take(list) {
            let sel = i == app.selected;
            put(
                buf,
                area,
                (1 + i - top) as u16,
                pr_line(r, sel, w),
                sel.then_some(SELECTED),
            );
        }
        let sep = 2 + list;
        let Some(cur) = app.current() else {
            self.footer(area, buf, h);
            return;
        };
        let from = cur
            .handoff_step
            .as_deref()
            .map(|s| format!(" · from {s}"))
            .unwrap_or_default();
        put(
            buf,
            area,
            sep as u16,
            Line::styled(
                clip(
                    &format!(" brief · #{} {}{from}", cur.number, cur.reference),
                    w,
                ),
                dim(),
            ),
            None,
        );
        let lines = if cur.handoff.trim().is_empty() {
            vec![" (no handoff stored yet)".to_owned()]
        } else {
            wrap(cur.handoff.trim_end(), w.saturating_sub(2))
        };
        let room = h.saturating_sub(sep + 1 + 1);
        let start = app.scroll.min(lines.len().saturating_sub(room.max(1)));
        for (k, l) in lines.iter().skip(start).take(room).enumerate() {
            put(buf, area, (sep + 1 + k) as u16, brief_line(l), None);
        }
        self.footer(area, buf, h);
    }
}

impl Screen<'_> {
    fn footer(&self, area: Rect, buf: &mut Buffer, h: usize) {
        if h >= 2 {
            let more = self
                .0
                .message
                .clone()
                .unwrap_or_else(|| "j/k select · pgup/pgdn brief · q quit".to_owned());
            put(
                buf,
                area,
                (h - 1) as u16,
                Line::styled(clip(&format!(" {more}"), area.width as usize), dim()),
                None,
            );
        }
    }
}

/// One frame as plain text, without styling.
pub fn frame_text(app: &PrsApp, width: u16, height: u16) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    Screen(app).render(area, &mut buf);
    buffer_text(&buf, area)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;
    use crate::model::Key;

    #[test]
    fn sys33_a_wide_pane_shows_number_ref_step_wait_ci_and_the_selected_brief() {
        let app = PrsApp::new(demo::prs());
        let text = frame_text(&app, 80, 24);
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines[0].contains("prs") && lines[0].contains("4 open"),
            "{text}"
        );
        assert!(
            lines[1].starts_with("▸#19") && lines[1].contains("demo#19"),
            "{text}"
        );
        for want in [
            "#19   demo#19   queue   merge queue     green",
            "#22   demo#21   T1      you · T1        –",
            "#24   demo#17   fix     a step running  –",
            "#26   demo#16   fix     exception       –",
        ] {
            assert!(text.contains(want), "{want}\n{text}");
        }
        // The brief of the selected row: its heading, the step, its sections.
        assert!(text.contains("brief · #19 demo#19 · from fix"), "{text}");
        assert!(
            text.contains("## State") && text.contains("## Next"),
            "{text}"
        );
        assert!(
            text.trim_end()
                .ends_with("j/k select · pgup/pgdn brief · q quit")
        );
    }

    #[test]
    fn sys33_selecting_another_row_shows_its_brief() {
        let mut app = PrsApp::new(demo::prs());
        app.key(Key::Down);
        let text = frame_text(&app, 80, 24);
        assert!(text.contains("▸#22"), "{text}");
        assert!(text.contains("brief · #22 demo#21 · from shape"), "{text}");
        assert!(text.contains("comma separated"), "{text}");
        // A row without a stored handoff says so.
        app.key(Key::Down);
        assert!(frame_text(&app, 80, 24).contains("(no handoff stored yet)"));
    }

    #[test]
    fn sys33_a_narrow_pane_uses_short_forms_and_fits_its_width() {
        let app = PrsApp::new(demo::prs());
        let text = frame_text(&app, 34, 22);
        assert!(text.contains("#22   demo#21   T1      you   ●"), "{text}");
        for l in text.lines() {
            assert!(l.chars().count() <= 34, "{l:?}");
        }
    }

    #[test]
    fn sys33_the_brief_scrolls_and_an_empty_list_says_so() {
        let mut app = PrsApp::new(demo::prs());
        let before = frame_text(&app, 60, 16);
        app.key(Key::PageDown);
        let after = frame_text(&app, 60, 16);
        assert_ne!(before, after);
        let empty = frame_text(&PrsApp::default(), 60, 10);
        assert!(
            empty.contains("0 open") && empty.contains("no open pull requests"),
            "{empty}"
        );
    }

    #[test]
    fn wrap_breaks_at_spaces_and_cuts_long_words() {
        assert_eq!(wrap("aa bb cc", 5), ["aa bb", "cc"]);
        assert_eq!(wrap("abcdefgh", 3), ["abc", "def", "gh"]);
        assert_eq!(wrap("a\n\nb", 9), ["a", "", "b"]);
    }
}
