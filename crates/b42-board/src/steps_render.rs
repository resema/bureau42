//! Draws the steps panel: two lanes, one line per step.

use crate::render::{BLUE, DIM, SELECTED, TEXT, YELLOW, buffer_text, clip, put};
use crate::steps::{StepLine, StepsView};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::Widget,
};

pub struct Screen<'a>(pub &'a StepsView);

const LABEL: usize = 10;
const COUNT: usize = 2;

fn step_line(s: &StepLine, width: usize) -> Line<'static> {
    let head = Style::default().fg(if s.touch { YELLOW } else { TEXT });
    let label = if s.touch {
        format!("◆ {}", s.label)
    } else {
        s.label.to_string()
    };
    let count = if s.items.is_empty() {
        String::new()
    } else {
        s.items.len().to_string()
    };
    let refs: Vec<&str> = s.items.iter().map(|i| i.reference.as_str()).collect();
    let room = width.saturating_sub(1 + LABEL + 1 + COUNT + 1);
    Line::from(vec![
        Span::raw(" "),
        Span::styled(format!("{label:<LABEL$}"), head),
        Span::raw(" "),
        Span::styled(format!("{count:>COUNT$}"), head),
        Span::raw(" "),
        Span::styled(clip(&refs.join(" "), room), Style::default().fg(DIM)),
    ])
}

impl Widget for Screen<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let w = area.width as usize;
        let mut row = 0u16;
        for (name, lane) in [("features", &self.0.features), ("bugs", &self.0.bugs)] {
            put(
                buf,
                area,
                row,
                Line::styled(name, Style::default().fg(DIM)),
                None,
            );
            row += 1;
            for s in lane {
                // A step holding something for the owner is lit.
                let bg = s.needs_you().then_some(SELECTED);
                put(buf, area, row, step_line(s, w), bg);
                row += 1;
            }
            row += 1;
        }
        if area.height >= 2 {
            put(
                buf,
                area,
                area.height - 2,
                Line::from(vec![
                    Span::styled("◆", Style::default().fg(YELLOW)),
                    Span::styled(" your touch · ", Style::default().fg(DIM)),
                    Span::styled("lit", Style::default().fg(BLUE).bg(SELECTED)),
                    Span::styled(" needs you", Style::default().fg(DIM)),
                ]),
                None,
            );
            put(
                buf,
                area,
                area.height - 1,
                Line::styled("q quit", Style::default().fg(DIM)),
                None,
            );
        }
    }
}

/// One frame as plain text, without styling.
pub fn frame_text(view: &StepsView, width: u16, height: u16) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    Screen(view).render(area, &mut buf);
    buffer_text(&buf, area)
}
