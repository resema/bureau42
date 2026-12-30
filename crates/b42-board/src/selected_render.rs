//! Draws the pane `plan-selected`: the feature selected on the roadmap.

use crate::plan::{PlanApp, column_name};
use crate::plan_render::{SOFT, prompt_line};
use crate::render::{BLUE, DIM, TEXT, YELLOW, buffer_text, clip, put};
use b42_feature::roadmap::Column;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Widget,
};

pub struct Screen<'a>(pub &'a PlanApp);

impl Widget for Screen<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let app = self.0;
        let dim = Style::default().fg(DIM);
        let room = usize::from(area.width).saturating_sub(2);
        if let Some((milestone, f)) = app.selected() {
            let place = match (f.column, f.place) {
                (Column::Next, Some(p)) => format!(", number {p}"),
                _ => String::new(),
            };
            let at = format!(
                " · {}{place} · {}",
                column_name(f.column),
                milestone.reference()
            );
            let name = app.view.short(f);
            // The title is cut before the column and the milestone are.
            let title_room = room.saturating_sub(name.chars().count() + at.chars().count() + 1);
            let head = Line::from(vec![
                Span::styled(format!(" {name}"), Style::default().fg(YELLOW)),
                Span::styled(
                    format!(" {}", clip(&f.title, title_room)),
                    Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
                ),
                Span::styled(at, dim),
            ]);
            put(buf, area, 0, head, None);
            let about = format!(" {}", clip(&f.about, room));
            put(
                buf,
                area,
                1,
                Line::styled(about, Style::default().fg(SOFT)),
                None,
            );
        } else {
            put(buf, area, 0, Line::styled(" no feature yet", dim), None);
        }
        // The actions, from the fourth line, above the status line and the hint.
        for (row, line) in (3..area.height.saturating_sub(2)).zip(action_lines(app, room)) {
            put(buf, area, row, line, None);
        }
        if area.height > 2 {
            let hint = Line::styled(" j/k h/l select · nothing here is estimated", dim);
            put(buf, area, area.height - 1, hint, None);
        }
        // An open question shows at any height; a notice only where it covers nothing.
        let status = match app.question() {
            Some((question, typed)) => Some(prompt_line(question, typed, room)),
            None => app
                .notice()
                .filter(|_| area.height > 3)
                .map(|notice| clip(notice, room)),
        };
        if let Some(status) = status {
            let line = Line::styled(format!(" {status}"), Style::default().fg(YELLOW));
            put(buf, area, area.height.saturating_sub(2), line, None);
        }
    }
}

/// The actions of the selected feature, as many on a line as fit; a dim one does nothing.
fn action_lines(app: &PlanApp, room: usize) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = Vec::new();
    for action in app.actions() {
        let (key, label) = if action.allowed {
            (BLUE, TEXT)
        } else {
            (DIM, DIM)
        };
        let spans = [
            Span::styled(action.key.to_string(), Style::default().fg(key)),
            Span::styled(format!(" {}", action.label), Style::default().fg(label)),
        ];
        let width = spans.iter().map(Span::width).sum::<usize>();
        match lines.last_mut() {
            Some(line) if line.width() + 2 + width <= room + 1 => {
                line.spans.push(Span::raw("  "));
                line.spans.extend(spans);
            }
            _ => {
                let mut line = Line::from(" ");
                line.spans.extend(spans);
                lines.push(line);
            }
        }
    }
    lines
}

/// One frame as plain text, without styling.
pub fn frame_text(app: &PlanApp, width: u16, height: u16) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    Screen(app).render(area, &mut buf);
    buffer_text(&buf, area)
}
