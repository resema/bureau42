//! Draws the pane `plan-selected`: the feature or bug selected on the roadmap.

use crate::plan::{PlanApp, clean, column_name};
use crate::plan_render::{SOFT, link_spans, prompt_line};
use crate::render::{BLUE, DIM, TEXT, YELLOW, buffer_text, clip, put};
use b42_feature::requirements::Requirement;
use b42_feature::roadmap::Column;
use b42_store::agent_choice::Target;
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
            let mut at = format!(
                " · {}{place} · {}",
                column_name(f.column),
                milestone.reference()
            );
            if let Some(agent) = app.agent(Target::Feature(f.id)) {
                at.push_str(&format!(" · {agent}"));
            }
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
        } else if let Some(bug) = app.selected_bug() {
            let number = app.view.short_bug(bug);
            let mut state = format!(" · {}", clean(&bug.state));
            if let Some(agent) = app.agent(Target::Bug(bug.id)) {
                state.push_str(&format!(" · {agent}"));
            }
            // The title is cut before the state is.
            let title_room =
                room.saturating_sub(number.chars().count() + state.chars().count() + 1);
            let head = Line::from(vec![
                Span::styled(format!(" {number}"), Style::default().fg(YELLOW)),
                Span::styled(
                    format!(" {}", clip(&clean(&bug.title), title_room)),
                    Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
                ),
                Span::styled(state, dim),
            ]);
            put(buf, area, 0, head, None);
        } else {
            put(buf, area, 0, Line::styled(" no feature yet", dim), None);
        }
        if app.selected().is_some() {
            let listed = app.listed();
            for (row, label, kind) in [(2, "stakeholder", "StR-"), (3, "system", "SYS-")] {
                let of_kind: Vec<&Requirement> = listed
                    .iter()
                    .copied()
                    .filter(|r| r.id.starts_with(kind))
                    .collect();
                let line = requirement_line(label, &of_kind, app.focused_link(), room);
                put(buf, area, row, line, None);
            }
        }
        // The actions, from the sixth line, above the status line and the hint.
        for (row, line) in (5..area.height.saturating_sub(2)).zip(action_lines(app, room)) {
            put(buf, area, row, line, None);
        }
        if area.height > 2 {
            // `s` acts on a bug only, so it is named only while one is selected.
            let start = match app.selected_bug() {
                Some(_) => " · s start first",
                None => "",
            };
            let text = format!(" j/k h/l select · a agent{start} · nothing here is estimated");
            let hint = Line::styled(text, dim);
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

/// The label and the links of one kind of requirement on one line. When not all fit, it starts
/// late enough to show the link in focus and ends in `…`.
fn requirement_line(
    label: &str,
    requirements: &[&Requirement],
    focus: Option<&str>,
    room: usize,
) -> Line<'static> {
    let dim = Style::default().fg(DIM);
    let mut spans = vec![Span::styled(format!(" {label:<13}"), dim)];
    if requirements.is_empty() {
        spans.push(Span::styled("none yet", dim));
        return Line::from(spans);
    }
    // Two cells stay free for each `…`.
    let room = room.saturating_sub(17);
    let widths: Vec<usize> = requirements
        .iter()
        .map(|r| Span::raw(format!("{} {}", r.id, clean(&r.title))).width())
        .collect();
    let mut first = requirements
        .iter()
        .position(|r| Some(r.id.as_str()) == focus)
        .unwrap_or(0);
    let mut used = widths[first];
    while first > 0 && used + 2 + widths[first - 1] <= room {
        first -= 1;
        used += 2 + widths[first];
    }
    if first > 0 {
        spans.push(Span::styled("… ", dim));
    }
    let mut left = room;
    for (i, r) in requirements.iter().enumerate().skip(first) {
        if i > first {
            if widths[i] + 2 > left {
                spans.push(Span::styled(" …", dim));
                break;
            }
            spans.push(Span::raw("  "));
            left -= 2;
        }
        let title = clip(&clean(&r.title), left.saturating_sub(r.id.len() + 1));
        let focused = focus == Some(r.id.as_str());
        spans.extend(link_spans(&r.id, &format!(" {title}"), focused));
        left = left.saturating_sub(widths[i]);
    }
    Line::from(spans)
}

/// The actions of the selected feature, as many on a line as fit; a dim one is not allowed.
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
