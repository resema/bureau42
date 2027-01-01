//! Draws the feature rail and spec panes (G3 B4). The layout is the owner's drawing, the
//! `feature-tab.png` of the look test: sections with a dim heading, the steps with the current
//! one lit, the stories with their level, the order they build in; on the spec pane the
//! acceptance lines and the handoffs. The panes have no frame of their own: herdr draws it.

use crate::feature::{FeatureApp, FeatureView, Mode, StoryLine, wrap};
use crate::render::{BLUE, DIM, SELECTED, TEXT, buffer_text, clip, put};
use crate::steps::FEATURE_STEPS;
use b42_feature::names;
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

fn text() -> Style {
    Style::default().fg(TEXT)
}

fn bold() -> Style {
    text().add_modifier(Modifier::BOLD)
}

/// A line and the background across the whole row, if any.
type Row = (Line<'static>, bool);

fn plain(l: Line<'static>) -> Row {
    (l, false)
}

fn blank() -> Row {
    plain(Line::raw(""))
}

fn heading(s: &str) -> Row {
    plain(Line::styled(s.to_owned(), dim()))
}

fn steps(v: &FeatureView) -> Vec<Row> {
    let at = v
        .step
        .as_deref()
        .and_then(|s| FEATURE_STEPS.iter().position(|x| *x == s));
    // The drawing leaves out `idea`'s siblings nothing: every step of the lane, in order.
    FEATURE_STEPS
        .iter()
        .enumerate()
        .map(|(i, step)| {
            let label = if matches!(*step, "T1" | "T2") {
                format!("◆ {step}")
            } else {
                (*step).to_owned()
            };
            let (style, mark, mark_style) = match at {
                Some(a) if i == a => (Style::default().fg(BLUE), "●", Style::default().fg(BLUE)),
                Some(a) if i < a => (text(), "✓", text()),
                _ => (dim(), "", dim()),
            };
            let line = Line::from(vec![
                Span::styled(format!(" {label:<10} "), style),
                Span::styled(mark, mark_style),
            ]);
            (line, at == Some(i))
        })
        .collect()
}

fn state_color(s: &StoryLine) -> ratatui::style::Color {
    s.color()
}

fn stories(v: &FeatureView, width: usize) -> Vec<Row> {
    let repo = v.reference.split(' ').next().unwrap_or("");
    let levels = v.levels();
    // Wide enough for the longest `F4.2 slug`, but never past half of the pane.
    let name = |s: &StoryLine| names::story(v.issue, s.n, &s.id);
    let col = v
        .stories
        .iter()
        .map(|s| name(s).chars().count() + 1)
        .max()
        .unwrap_or(0)
        .clamp(12, (width / 2).max(12));
    let mut rows = vec![plain(Line::styled(
        format!("    {:<col$}state     PR · after", "story"),
        dim(),
    ))];
    for (n, level) in levels.iter().enumerate() {
        for s in level {
            let tail = match (s.pr, s.after.is_empty()) {
                (Some(pr), _) => format!("{repo}#{pr}"),
                (None, false) => format!("after {}", s.after.join(", ")),
                (None, true) => "–".to_owned(),
            };
            rows.push(plain(Line::from(vec![
                Span::styled(format!(" {}  ", n + 1), dim()),
                Span::styled(format!("{:<col$}", clip(&name(s), col - 1)), text()),
                Span::styled(
                    format!("{:<10}", s.state),
                    Style::default().fg(state_color(s)),
                ),
                Span::styled(
                    clip(
                        &match &s.agent {
                            Some(agent) => format!("{tail} · {agent}"),
                            None => tail,
                        },
                        width.saturating_sub(col + 16),
                    ),
                    dim(),
                ),
            ])));
        }
    }
    rows
}

fn rail_rows(v: &FeatureView, width: usize) -> Vec<Row> {
    let mut rows = vec![
        plain(Line::from(vec![
            Span::styled(v.reference.clone(), bold()),
            Span::styled(format!(" {}", v.title), text()),
        ])),
        plain(Line::styled(
            format!(
                "{} · {} of {} shipped{} · {} running{}",
                v.state,
                v.shipped(),
                v.stories.len(),
                match v.satisfied() {
                    0 => String::new(),
                    n => format!(" · {n} satisfied"),
                },
                v.active(),
                v.agent
                    .as_ref()
                    .map_or_else(String::new, |a| format!(" · agent {a}"))
            ),
            Style::default().fg(BLUE),
        )),
        blank(),
        heading("steps"),
    ];
    rows.extend(steps(v));
    rows.push(blank());
    rows.push(heading("stories"));
    if v.stories.is_empty() {
        rows.push(plain(Line::styled(" no stories yet", dim())));
    } else {
        rows.extend(stories(v, width));
        rows.push(blank());
        rows.push(heading("order"));
        for (n, level) in v.levels().iter().enumerate() {
            let ids: Vec<&str> = level.iter().map(|s| s.id.as_str()).collect();
            rows.push(plain(Line::styled(
                format!("{} {}", n + 1, ids.join(" · ")),
                text(),
            )));
        }
    }
    rows
}

fn spec_rows(v: &FeatureView, width: usize) -> Vec<Row> {
    let mut rows = Vec::new();
    for (i, s) in v.spec_stories().into_iter().enumerate() {
        if i > 0 {
            rows.push(blank());
        }
        rows.push(plain(Line::from(vec![
            Span::styled(names::story(v.issue, s.n, &s.id), bold()),
            Span::styled(format!(" {}", s.title), text()),
        ])));
        for (label, list) in [("paths", &s.paths), ("never", &s.never)] {
            if !list.is_empty() {
                rows.push(plain(Line::from(vec![
                    Span::styled(format!("{label} "), dim()),
                    Span::styled(clip(&list.join(" · "), width.saturating_sub(6)), text()),
                ])));
            }
        }
        if !s.spec.trim().is_empty() {
            rows.push(blank());
            rows.push(heading("acceptance"));
            for l in wrap(&s.spec, width) {
                rows.push(plain(Line::styled(l, text())));
            }
        }
        if !s.handoffs.is_empty() {
            rows.push(blank());
            rows.push(heading("handoffs"));
            for h in &s.handoffs {
                rows.push(plain(Line::styled(
                    format!("{} {} · run {}", h.step, h.note, h.run),
                    text(),
                )));
            }
        }
    }
    if rows.is_empty() {
        rows.push(plain(Line::styled("no stories yet", dim())));
    }
    rows
}

impl Widget for Screen<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let app = self.0;
        let w = area.width as usize;
        let rows = match app.mode {
            Mode::Rail => rail_rows(&app.view, w),
            Mode::Spec => spec_rows(&app.view, w),
        };
        // The last row holds a message after a failed refresh.
        let body = (area.height as usize).saturating_sub(usize::from(app.message.is_some()));
        let scroll = app.scroll.min(rows.len().saturating_sub(body.max(1)));
        for (i, (line, lit)) in rows.into_iter().skip(scroll).take(body).enumerate() {
            put(buf, area, i as u16, line, lit.then_some(SELECTED));
        }
        if let Some(m) = &app.message
            && area.height >= 1
        {
            put(
                buf,
                area,
                area.height - 1,
                Line::styled(clip(m, w), dim()),
                None,
            );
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
    fn sys42_the_rail_shows_steps_stories_with_state_and_the_order() {
        let app = FeatureApp::new(demo(), Mode::Rail);
        let text = frame_text(&app, 52, 26);
        let want = "\
demo F28 gift wrapping fee on an invoice
building · 1 of 3 shipped · 1 running

steps
 idea       ✓
 shape      ✓
 ◆ T1       ✓
 design     ✓
 cut        ✓
 ◆ T2       ✓
 planned    ✓
 building   ●
 built

stories
    story            state     PR · after
 1  F28.1 fee-type   building  –
 1  F28.2 fee-totals shipped   demo#36
 2  F28.3 fee-render waiting   after fee-type, fe…

order
1 fee-type · fee-totals
2 fee-render";
        for (got, want) in text.lines().zip(want.lines()) {
            assert_eq!(got.trim_end(), want, "in\n{text}");
        }
    }

    #[test]
    fn sys42_the_dag_levels_follow_after_and_survive_a_cycle() {
        let v = demo();
        let lv: Vec<Vec<&str>> = v
            .levels()
            .iter()
            .map(|l| l.iter().map(|s| s.id.as_str()).collect())
            .collect();
        assert_eq!(lv, vec![vec!["fee-type", "fee-totals"], vec!["fee-render"]]);
        let mut cyc = demo();
        cyc.stories[0].after = vec!["fee-render".into()];
        assert_eq!(cyc.levels().iter().map(Vec::len).sum::<usize>(), 3);
    }

    #[test]
    fn sys42_the_spec_pane_shows_the_stories_being_built() {
        let app = FeatureApp::new(demo(), Mode::Spec);
        let text = frame_text(&app, 60, 16);
        let want = "\
F28.1 fee-type a gift wrapping fee type
paths invoice/fees.py · tests/test_gift_wrap_fee.py
never invoice/vat.py

acceptance
- an invoice can carry one gift wrapping fee
- the fee has a net amount and the invoice VAT rate
- a second fee is refused with a clear error

handoffs
test 3 tests red on CI · run 49
build running · run 51";
        for (got, want) in text.lines().zip(want.lines()) {
            assert_eq!(got.trim_end(), want, "in\n{text}");
        }
        assert!(
            !text.contains("fee-render"),
            "waiting stories are not shown"
        );
    }

    #[test]
    fn spec_stories_fall_back_to_ready_then_first_open_then_all() {
        let mut v = demo();
        v.stories[0].state = "ready".into();
        assert_eq!(v.spec_stories()[0].id, "fee-type");
        v.stories[0].state = "waiting".into();
        assert_eq!(v.spec_stories()[0].id, "fee-type");
        for s in &mut v.stories {
            s.state = "shipped".into();
        }
        assert_eq!(v.spec_stories().len(), 3);
    }

    #[test]
    fn a_satisfied_story_is_green_and_counted() {
        let mut v = demo();
        v.stories[0].state = "satisfied".into();
        assert_eq!(v.stories[0].color(), crate::render::GREEN);
        assert_eq!(v.satisfied(), 1);
        assert_ne!(v.spec_stories()[0].id, "fee-type", "not an open story");
        let text = frame_text(&FeatureApp::new(v, Mode::Rail), 100, 30);
        assert!(text.contains("1 satisfied"), "{text}");
    }

    #[test]
    fn keys_scroll_and_q_quits() {
        let mut app = FeatureApp::new(demo(), Mode::Spec);
        app.key(Key::Down);
        app.key(Key::PageDown);
        assert_eq!(app.scroll, 11);
        app.key(Key::PageUp);
        assert_eq!(app.scroll, 1);
        assert!(app.key(Key::Quit));
    }

    #[test]
    fn an_empty_feature_draws_and_wrap_breaks_long_words() {
        let app = FeatureApp::new(FeatureView::default(), Mode::Rail);
        assert!(frame_text(&app, 40, 24).contains("no stories yet"));
        let app = FeatureApp::new(FeatureView::default(), Mode::Spec);
        assert!(frame_text(&app, 40, 12).contains("no stories yet"));
        assert_eq!(wrap("abcdefgh", 3), vec!["abc", "def", "gh"]);
        assert_eq!(wrap("a b\n\nc", 10), vec!["a b", "", "c"]);
    }
}
