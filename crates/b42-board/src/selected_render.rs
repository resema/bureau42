//! Draws the pane `plan-selected`: the feature selected on the roadmap.

use crate::plan::{PlanApp, column_name};
use crate::plan_render::SOFT;
use crate::render::{DIM, TEXT, YELLOW, buffer_text, clip, put};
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
        if area.height > 3
            && let Some(message) = &app.message
        {
            let message = format!(" {}", clip(message, room));
            put(
                buf,
                area,
                area.height - 2,
                Line::styled(message, Style::default().fg(YELLOW)),
                None,
            );
        }
        if area.height > 2 {
            let hint = Line::styled(" j/k h/l select · nothing here is estimated", dim);
            put(buf, area, area.height - 1, hint, None);
        }
    }
}

/// One frame as plain text, without styling.
pub fn frame_text(app: &PlanApp, width: u16, height: u16) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    Screen(app).render(area, &mut buf);
    buffer_text(&buf, area)
}
