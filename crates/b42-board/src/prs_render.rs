//! Draws the PRs pane: the merge queue line, one row per open pull request (the ones that wait
//! for you first), then the brief of the selected one (its newest handoff) as `state`,
//! `assumed`, `answers`, `next`. Look: the click dummy (`docs/design/look-test.md`).

use crate::prs::{PrRow, PrsApp, Wait};
use crate::render::{DIM, RED, SELECTED, TEXT, YELLOW, buffer_text, clip, put};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Widget,
};

pub struct Screen<'a>(pub &'a PrsApp);

/// Columns of a row (cell offsets): mark at 1, number at 3, step at 7, what it waits for at 14.
const STEP_AT: usize = 7;
const WAIT_AT: usize = 14;
/// Columns before a brief section's text: one cell, the label (8) and one more.
const VALUE_AT: usize = 10;

fn dim() -> Style {
    Style::default().fg(DIM)
}

fn text() -> Style {
    Style::default().fg(TEXT)
}

fn bold() -> Style {
    text().add_modifier(Modifier::BOLD)
}

/// The colour of a row's mark and number: yours in yellow, an exception in red.
fn tone(w: Wait) -> Option<Color> {
    match w {
        Wait::Owner(_) => Some(YELLOW),
        Wait::Exception => Some(RED),
        _ => None,
    }
}

fn pr_line(r: &PrRow, width: usize) -> Line<'static> {
    let color = tone(r.wait);
    let mark = if color.is_some() { "◆" } else { "○" };
    let number = format!("#{}", r.number);
    let age = crate::model::age(r.age_secs);
    let wait_w = width
        .saturating_sub(WAIT_AT + age.chars().count() + 1)
        .max(4);
    let used = WAIT_AT + wait_w;
    let pad = width.saturating_sub(used + age.chars().count());
    Line::from(vec![
        Span::raw(" "),
        Span::styled(mark, Style::default().fg(color.unwrap_or(DIM))),
        Span::raw(" "),
        Span::styled(
            format!("{number:<4}"),
            Style::default().fg(color.unwrap_or(DIM)),
        ),
        Span::styled(
            format!("{:<w$}", clip(&r.step, STEP_AT - 1), w = WAIT_AT - STEP_AT),
            bold(),
        ),
        Span::styled(format!("{:<wait_w$}", clip(&r.wait.label(), wait_w)), dim()),
        Span::raw(" ".repeat(pad)),
        Span::styled(age, dim()),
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

/// The label of a handoff section as the drawing words it.
fn section_label(heading: &str) -> String {
    match heading.trim().to_lowercase().as_str() {
        "assumptions" => "assumed".into(),
        "owner answers" => "answers".into(),
        other => other.to_owned(),
    }
}

/// The sections of a handoff (`## State` ...) as (label, text); the text of a list is its items
/// with `- ` and `ASSUMPTION: ` taken off, joined by spaces.
pub fn sections(handoff: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for l in handoff.lines() {
        if let Some(h) = l.strip_prefix("## ") {
            out.push((section_label(h), String::new()));
        } else if let Some((_, body)) = out.last_mut() {
            let l = l.trim();
            let l = l.strip_prefix("- ").unwrap_or(l);
            let l = l.strip_prefix("ASSUMPTION: ").unwrap_or(l);
            if l.is_empty() {
                continue;
            }
            if !body.is_empty() {
                body.push(' ');
            }
            body.push_str(l);
        }
    }
    out
}

/// The merge queue line: the pull requests that wait for it, in order.
fn queue_line(app: &PrsApp) -> Line<'static> {
    let mut spans = vec![Span::styled(" queue", dim())];
    let queued: Vec<&PrRow> = app
        .view
        .rows
        .iter()
        .filter(|r| r.wait == Wait::Queue)
        .collect();
    if queued.is_empty() {
        spans.push(Span::styled(" empty", dim()));
    }
    for (i, r) in queued.iter().enumerate() {
        spans.push(Span::styled(if i == 0 { " " } else { " → " }, dim()));
        spans.push(Span::styled(
            format!("#{}", r.number),
            Style::default().fg(YELLOW).add_modifier(Modifier::BOLD),
        ));
    }
    Line::from(spans)
}

impl Widget for Screen<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let app = self.0;
        let w = area.width as usize;
        let h = area.height as usize;
        put(buf, area, 0, queue_line(app), None);
        // The list takes what it needs, but never more than 2/5 of the pane.
        let list = app.view.rows.len().clamp(1, (h * 2 / 5).max(2));
        let top = app.selected.saturating_sub(list - 1);
        if app.view.rows.is_empty() {
            put(
                buf,
                area,
                2,
                Line::styled(" no open pull requests", dim()),
                None,
            );
        }
        for (i, r) in app.view.rows.iter().enumerate().skip(top).take(list) {
            let sel = i == app.selected;
            put(
                buf,
                area,
                (2 + i - top) as u16,
                pr_line(r, w - 1),
                sel.then_some(SELECTED),
            );
        }
        let sep = 3 + list;
        if let Some(cur) = app.current() {
            let mut lines = vec![Line::from(vec![
                Span::raw(" "),
                Span::styled(
                    clip(&format!("#{} {}", cur.number, cur.title), w - 1),
                    bold(),
                ),
            ])];
            if cur.handoff.trim().is_empty() {
                lines.push(Line::styled(" (no handoff stored yet)", dim()));
            }
            for (label, body) in sections(&cur.handoff) {
                for (n, l) in wrap(&body, w.saturating_sub(VALUE_AT + 1))
                    .into_iter()
                    .enumerate()
                {
                    let head = if n == 0 { label.clone() } else { String::new() };
                    let label_style = if label == "next" && tone(cur.wait) == Some(YELLOW) {
                        Style::default().fg(YELLOW)
                    } else {
                        dim()
                    };
                    lines.push(Line::from(vec![
                        Span::styled(format!(" {head:<w$}", w = VALUE_AT - 1), label_style),
                        Span::styled(l, text()),
                    ]));
                }
            }
            // The title stays; the sections scroll (J/K, PgUp/PgDn).
            let room = h.saturating_sub(sep + 1);
            let start = app.scroll.min(lines.len().saturating_sub(room.max(1)));
            for (k, l) in lines.into_iter().skip(start).take(room).enumerate() {
                put(buf, area, (sep + k) as u16, l, None);
            }
        }
        self.footer(area, buf, w, h);
    }
}

impl Screen<'_> {
    fn footer(&self, area: Rect, buf: &mut Buffer, w: usize, h: usize) {
        if h >= 2 {
            let more = self
                .0
                .message
                .clone()
                .unwrap_or_else(|| "j/k pick · J/K brief".to_owned());
            let more = clip(&more, w);
            put(
                buf,
                area,
                (h - 1) as u16,
                Line::styled(format!("{more:>w$}"), dim()),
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
    fn sys33_the_pane_shows_the_queue_the_rows_and_the_selected_brief() {
        for (w, h) in [(34u16, 24u16), (80, 24)] {
            let app = PrsApp::new(demo::prs());
            let text = frame_text(&app, w, h);
            let lines: Vec<&str> = text.lines().collect();
            assert!(lines[0].starts_with(" queue #19"), "{text}");
            assert!(lines[1].is_empty(), "{text}");
            // What waits for you first, then the pipeline order.
            for (n, want) in [
                " ◆ #22 T1     you · T1",
                " ◆ #26 fix    you · exception",
                " ○ #24 CI     CI running",
                " ○ #29 design next step",
                " ○ #19 queue  queue",
            ]
            .iter()
            .enumerate()
            {
                assert!(lines[2 + n].starts_with(want), "{want}\n{text}");
            }
            assert!(lines[2].trim_end().ends_with("4m"), "{text}");
            // The brief of the selected row: its title and its sections.
            for want in [
                " #22 gift wrapping",
                " state    An option at checkout",
                " assumed  The fee already",
                " answers  None yet.",
                " next     You approve the",
            ] {
                assert!(text.contains(want), "{want}\n{text}");
            }
            assert!(text.trim_end().ends_with("j/k pick · J/K brief"), "{text}");
            for l in text.lines() {
                assert!(l.chars().count() <= w as usize, "{l:?}");
            }
        }
    }

    #[test]
    fn sys33_selecting_another_row_shows_its_brief() {
        let mut app = PrsApp::new(demo::prs());
        app.key(Key::Down);
        let text = frame_text(&app, 40, 24);
        assert!(text.contains(" #26 CI red after retry"), "{text}");
        assert!(text.contains("The fix is still red"), "{text}");
        // A row without a stored handoff says so.
        app.key(Key::Down);
        assert!(frame_text(&app, 40, 24).contains("(no handoff stored yet)"));
    }

    #[test]
    fn sys33_the_brief_scrolls_and_an_empty_list_says_so() {
        let mut app = PrsApp::new(demo::prs());
        let before = frame_text(&app, 40, 16);
        app.key(Key::PageDown);
        let after = frame_text(&app, 40, 16);
        assert_ne!(before, after);
        let empty = frame_text(&PrsApp::default(), 40, 10);
        assert!(
            empty.contains("queue empty") && empty.contains("no open pull requests"),
            "{empty}"
        );
    }

    #[test]
    fn the_sections_of_a_handoff_are_labelled_as_the_drawing_words_them() {
        let h = "## State\nDone.\n\n## Assumptions\n- ASSUMPTION: a\n- ASSUMPTION: b\n\n\
                 ## Owner answers\nNone yet.\n\n## Next\nGo.\n";
        assert_eq!(
            sections(h),
            [
                ("state".to_owned(), "Done.".to_owned()),
                ("assumed".to_owned(), "a b".to_owned()),
                ("answers".to_owned(), "None yet.".to_owned()),
                ("next".to_owned(), "Go.".to_owned()),
            ]
        );
    }

    #[test]
    fn wrap_breaks_at_spaces_and_cuts_long_words() {
        assert_eq!(wrap("aa bb cc", 5), ["aa bb", "cc"]);
        assert_eq!(wrap("abcdefgh", 3), ["abc", "def", "gh"]);
        assert_eq!(wrap("a\n\nb", 9), ["a", "", "b"]);
    }
}
