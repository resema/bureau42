//! Draws the feature rail and spec panes (G3 B4). Layout follows the other panes: a header line,
//! the body, and a key line at the bottom.

use crate::feature::{FeatureApp, FeatureView, Mode, SliceLine, wrap};
use crate::render::{BLUE, DIM, GREEN, SELECTED, TEXT, YELLOW, buffer_text, clip, put};
use crate::steps::FEATURE_STEPS;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Widget,
};

pub struct Screen<'a>(pub &'a FeatureApp);

fn dim() -> Style {
    Style::default().fg(DIM)
}

fn header(v: &FeatureView, what: &str, w: usize) -> Line<'static> {
    let head = format!(" {what} {} · {}", v.reference, v.state);
    let room = w.saturating_sub(head.chars().count() + 3);
    Line::from(vec![
        Span::styled(head, Style::default().fg(BLUE).add_modifier(Modifier::BOLD)),
        Span::styled(format!(" · {}", clip(&v.title, room)), dim()),
    ])
}

/// The feature steps, `done` before the current one, wrapped to `width`.
fn step_lines(v: &FeatureView, width: usize) -> Vec<Line<'static>> {
    let at = v
        .step
        .as_deref()
        .and_then(|s| FEATURE_STEPS.iter().position(|x| *x == s));
    let mut lines: Vec<Vec<Span<'static>>> = vec![vec![]];
    let mut used = 1;
    for (i, step) in FEATURE_STEPS.iter().enumerate() {
        let (text, style) = match at {
            Some(a) if i == a => (format!("[{step}]"), Style::default().fg(YELLOW)),
            Some(a) if i < a => (format!("✓{step}"), Style::default().fg(GREEN)),
            _ => (step.to_string(), dim()),
        };
        let n = text.chars().count() + 1;
        if used + n > width && used > 1 {
            lines.push(vec![]);
            used = 1;
        }
        lines.last_mut().unwrap().push(Span::styled(text, style));
        lines.last_mut().unwrap().push(Span::raw(" "));
        used += n;
    }
    lines
        .into_iter()
        .map(|mut spans| {
            spans.insert(0, Span::raw(" "));
            Line::from(spans)
        })
        .collect()
}

fn slice_line(s: &SliceLine, w: usize) -> Line<'static> {
    let needs = if s.after.is_empty() {
        "–".to_owned()
    } else {
        s.after.join(",")
    };
    let pr = s.pr.map(|p| format!(" #{p}")).unwrap_or_default();
    let tail = format!("  {needs:<5} {:<9}{pr:<5}", s.state);
    let head = format!("  {:<3} ", s.id);
    let room = w.saturating_sub(head.chars().count() + tail.chars().count());
    Line::from(vec![
        Span::styled(head, dim()),
        Span::styled(
            format!("{:<room$}", clip(&s.title, room)),
            Style::default().fg(TEXT),
        ),
        Span::styled(tail, Style::default().fg(s.color())),
    ])
}

fn rail(app: &FeatureApp, area: Rect, buf: &mut Buffer) {
    let v = &app.view;
    let w = area.width as usize;
    put(buf, area, 0, header(v, "feature", w), None);
    let mut row = 2u16;
    for l in step_lines(v, w) {
        put(buf, area, row, l, None);
        row += 1;
    }
    row += 1;
    put(
        buf,
        area,
        row,
        Line::styled(
            format!(" slices · {} of {} shipped", v.shipped(), v.slices.len()),
            dim(),
        ),
        None,
    );
    row += 1;
    if v.slices.is_empty() {
        put(buf, area, row, Line::styled(" no slices yet", dim()), None);
        row += 1;
    }
    for (i, s) in v.slices.iter().enumerate() {
        let bg = (i == app.selected).then_some(SELECTED);
        put(buf, area, row, slice_line(s, w), bg);
        row += 1;
    }
    if let Some(s) = v.slices.get(app.selected) {
        let note = if s.detail.is_empty() {
            format!(" {}: {}", s.id, s.paths.join(", "))
        } else {
            format!(" {}: {}", s.id, s.detail)
        };
        row += 1;
        put(
            buf,
            area,
            row,
            Line::styled(clip(&note, w.saturating_sub(1)), dim()),
            None,
        );
        row += 1;
    }
    row += 1;
    put(buf, area, row, Line::styled(" dag", dim()), None);
    row += 1;
    let levels = v.levels();
    for (i, level) in levels.iter().enumerate() {
        let ids: Vec<&str> = level.iter().map(|s| s.id.as_str()).collect();
        let arrow = if i + 1 < levels.len() { "  ↓" } else { "" };
        put(
            buf,
            area,
            row,
            Line::from(vec![
                Span::styled(format!("  {}", ids.join("  ")), Style::default().fg(TEXT)),
                Span::styled(arrow, dim()),
            ]),
            None,
        );
        row += 1;
    }
    if area.height >= 2 {
        let line = match &app.message {
            Some(m) => Line::styled(format!(" {}", clip(m, w.saturating_sub(1))), dim()),
            None => Line::raw(""),
        };
        put(buf, area, area.height - 2, line, None);
        put(
            buf,
            area,
            area.height - 1,
            Line::styled(" j/k move · q quit", dim()),
            None,
        );
    }
}

fn spec(app: &FeatureApp, area: Rect, buf: &mut Buffer) {
    let v = &app.view;
    let w = area.width as usize;
    put(buf, area, 0, header(v, "spec", w), None);
    let mut lines: Vec<Line<'static>> = Vec::new();
    for s in v.spec_slices() {
        lines.push(Line::from(vec![
            Span::styled(format!(" {} ", s.id), Style::default().fg(s.color())),
            Span::styled(
                clip(&s.title, w.saturating_sub(6)),
                Style::default().fg(TEXT),
            ),
        ]));
        lines.push(Line::styled(
            format!(" paths: {}", clip(&s.paths.join(", "), w.saturating_sub(9))),
            dim(),
        ));
        for l in wrap(&s.spec, w.saturating_sub(2)) {
            lines.push(Line::styled(format!(" {l}"), Style::default().fg(TEXT)));
        }
        lines.push(Line::raw(""));
    }
    if lines.is_empty() {
        lines.push(Line::styled(" no slices yet", dim()));
    }
    let body = (area.height as usize).saturating_sub(3);
    let scroll = app.scroll.min(lines.len().saturating_sub(body.max(1)));
    for (i, l) in lines.into_iter().skip(scroll).take(body).enumerate() {
        put(buf, area, 2 + i as u16, l, None);
    }
    if area.height >= 2 {
        put(
            buf,
            area,
            area.height - 1,
            Line::styled(" j/k scroll · q quit", dim()),
            None,
        );
    }
}

impl Widget for Screen<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        match self.0.mode {
            Mode::Rail => rail(self.0, area, buf),
            Mode::Spec => spec(self.0, area, buf),
        }
    }
}

/// One frame as plain text, without styling.
pub fn frame_text(app: &FeatureApp, width: u16, height: u16) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    Screen(app).render(area, &mut buf);
    buffer_text(&buf, area)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feature::{FeatureApp, Mode, demo};
    use crate::model::Key;

    #[test]
    fn sys42_the_rail_shows_steps_slices_with_state_and_the_dag() {
        let app = FeatureApp::new(demo(), Mode::Rail);
        let text = frame_text(&app, 60, 24);
        for want in [
            "feature demo#4 · building",
            "Payment terms on an invoice",
            "✓planned",
            "[building]",
            "slices · 1 of 3 shipped",
            "a   Due date",
            "shipped   #12",
            "b   Early payment amount",
            "c   Printout line",
            "a,b",
            "waiting",
            "dag",
            "a  b",
            "↓",
            "j/k move",
        ] {
            assert!(text.contains(want), "missing {want:?} in\n{text}");
        }
        assert!(
            text.contains("a: src/a.rs"),
            "selected slice's paths\n{text}"
        );
    }

    #[test]
    fn sys42_the_dag_levels_follow_after_and_survive_a_cycle() {
        let v = demo();
        let lv: Vec<Vec<&str>> = v
            .levels()
            .iter()
            .map(|l| l.iter().map(|s| s.id.as_str()).collect())
            .collect();
        assert_eq!(lv, vec![vec!["a", "b"], vec!["c"]]);
        let mut cyc = demo();
        cyc.slices[0].after = vec!["c".into()];
        assert_eq!(cyc.levels().iter().map(Vec::len).sum::<usize>(), 3);
    }

    #[test]
    fn sys42_the_spec_pane_shows_the_slices_being_built() {
        let app = FeatureApp::new(demo(), Mode::Spec);
        let text = frame_text(&app, 50, 14);
        assert!(text.contains("spec demo#4"), "{text}");
        assert!(text.contains("b Early payment amount"), "{text}");
        assert!(text.contains("Slice b: Early payment amount"), "{text}");
        assert!(!text.contains("Slice a:"), "a is shipped:\n{text}");
        assert!(!text.contains("Slice c:"), "c waits:\n{text}");
    }

    #[test]
    fn spec_slices_fall_back_to_ready_then_first_open_then_all() {
        let mut v = demo();
        v.slices[1].state = "ready".into();
        assert_eq!(v.spec_slices()[0].id, "b");
        v.slices[1].state = "waiting".into();
        assert_eq!(v.spec_slices()[0].id, "b");
        for s in &mut v.slices {
            s.state = "shipped".into();
        }
        assert_eq!(v.spec_slices().len(), 3);
    }

    #[test]
    fn keys_move_the_selection_and_scroll_the_spec_and_q_quits() {
        let mut app = FeatureApp::new(demo(), Mode::Rail);
        for _ in 0..9 {
            app.key(Key::Down);
        }
        assert_eq!(app.selected, 2);
        app.key(Key::Up);
        assert_eq!(app.selected, 1);
        let mut spec = FeatureApp::new(demo(), Mode::Spec);
        spec.key(Key::Down);
        spec.key(Key::PageDown);
        assert_eq!(spec.scroll, 11);
        assert!(spec.key(Key::Quit));
    }

    #[test]
    fn an_empty_feature_draws_and_wrap_breaks_long_words() {
        let app = FeatureApp::new(FeatureView::default(), Mode::Rail);
        assert!(frame_text(&app, 40, 12).contains("no slices yet"));
        let app = FeatureApp::new(FeatureView::default(), Mode::Spec);
        assert!(frame_text(&app, 40, 12).contains("no slices yet"));
        assert_eq!(wrap("abcdefgh", 3), vec!["abc", "def", "gh"]);
        assert_eq!(wrap("a b\n\nc", 10), vec!["a b", "", "c"]);
    }
}
