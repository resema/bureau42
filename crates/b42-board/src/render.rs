//! Draws the bureau42 panel. Pure: no I/O, so it renders into any buffer.
//! Colours are the click dummy's (Tokyo Night).

use crate::auto::AutoMode;
use crate::model::{App, BoardView, Limits, Prompt, Row, Tone, View};
use crate::plan::clean;
use crate::plan_render::prompt_line;
use crate::prs_render::wrap;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Widget},
};

pub const YELLOW: Color = Color::Rgb(0xE0, 0xAF, 0x68);
pub const RED: Color = Color::Rgb(0xF7, 0x76, 0x8E);
pub const GREEN: Color = Color::Rgb(0x9E, 0xCE, 0x6A);
pub const PURPLE: Color = Color::Rgb(0xBB, 0x9A, 0xF7);
pub const BLUE: Color = Color::Rgb(0x7A, 0xA2, 0xF7);
pub const DIM: Color = Color::Rgb(0x7A, 0x82, 0xA8);
pub const TEXT: Color = Color::Rgb(0xC0, 0xCA, 0xF5);
pub const SELECTED: Color = Color::Rgb(0x28, 0x34, 0x57);
pub const TAB_ON: Color = Color::Rgb(0x24, 0x28, 0x3B);

pub fn tone_color(t: Tone) -> Color {
    match t {
        Tone::Touch => YELLOW,
        Tone::Alert => RED,
        Tone::Info => BLUE,
        Tone::Decision => PURPLE,
        Tone::Done => GREEN,
        Tone::Dim => DIM,
        Tone::Plain => TEXT,
    }
}

/// Cut `s` to `width` columns, ending in `…` when it was longer.
pub fn clip(s: &str, width: usize) -> String {
    if s.chars().count() <= width {
        return s.to_string();
    }
    let mut out: String = s.chars().take(width.saturating_sub(1)).collect();
    if width > 0 {
        out.push('…');
    }
    out
}

/// `n` and its noun: `one` for a count of exactly one, else `many`.
pub(crate) fn counted<N>(n: N, one: &str, many: &str) -> String
where
    N: std::fmt::Display + PartialEq + From<u8>,
{
    let noun = if n == N::from(1u8) { one } else { many };
    format!("{n} {noun}")
}

/// Draw `line` on `row`, with `bg` across the whole row.
pub fn put(buf: &mut Buffer, area: Rect, row: u16, line: Line<'_>, bg: Option<Color>) {
    if row >= area.height {
        return;
    }
    let rect = Rect::new(area.x, area.y + row, area.width, 1);
    let mut p = Paragraph::new(line);
    if let Some(bg) = bg {
        p = p.style(Style::default().bg(bg));
    }
    p.render(rect, buf);
}

fn fg(c: Color) -> Style {
    Style::default().fg(c)
}

/// Spans that fill `width`: `left`, then `right` flush against the edge.
fn spread<'a>(left: Vec<Span<'a>>, right: Span<'a>, width: usize) -> Line<'a> {
    let used: usize = left
        .iter()
        .map(|s| s.content.chars().count())
        .sum::<usize>()
        + right.content.chars().count();
    let mut spans = left;
    spans.push(Span::raw(" ".repeat(width.saturating_sub(used).max(1))));
    spans.push(right);
    Line::from(spans)
}

/// The view switcher: `needs you 2  running 4  shipped 3`.
fn tabs(data: &BoardView, current: View, width: usize) -> Line<'static> {
    let mut spans = Vec::new();
    for v in View::ALL {
        if !spans.is_empty() {
            // One cell between the tabs, as in the drawing.
            spans.push(Span::raw(" "));
        }
        let text = format!(" {} {} ", v.label(), data.count(v));
        let style = if v == current {
            Style::default().fg(TEXT).bg(TAB_ON)
        } else {
            fg(DIM)
        };
        spans.push(Span::styled(text, style));
    }
    let mut line = Line::from(spans);
    // Narrow panes: drop the gaps rather than wrap.
    if line.width() > width {
        line = Line::from(
            View::ALL
                .iter()
                .map(|v| {
                    let text = format!("{} {} ", v.label(), data.count(*v));
                    Span::styled(
                        text,
                        if *v == current {
                            fg(TEXT).bg(TAB_ON)
                        } else {
                            fg(DIM)
                        },
                    )
                })
                .collect::<Vec<_>>(),
        );
    }
    line
}

fn row_lines(r: &Row, width: usize) -> [Line<'static>; 2] {
    let color = tone_color(r.tone);
    // The drawing: one cell in, then icon, reference and title one cell apart.
    let head = format!(" {} {} ", r.icon, r.reference);
    let room = width.saturating_sub(head.chars().count());
    let first = Line::from(vec![
        Span::raw(" "),
        Span::styled(format!("{} ", r.icon), fg(color)),
        Span::styled(r.reference.clone(), fg(color)),
        Span::raw(" "),
        Span::styled(clip(&r.title, room), fg(TEXT)),
    ]);
    if let Some(ask) = &r.ask {
        // What the owner is asked, then the age or the count, all dim.
        let both = if r.sub.is_empty() {
            ask.clone()
        } else {
            format!("{ask} · {}", r.sub)
        };
        return [
            first,
            Line::styled(
                format!(" {}", clip(&both, width.saturating_sub(1))),
                fg(DIM),
            ),
        ];
    }
    let mut sub = vec![Span::raw(" ")];
    let mut room = width.saturating_sub(1);
    if let Some(kind) = &r.kind {
        let k = clip(kind, room);
        room = room.saturating_sub(k.chars().count());
        sub.push(Span::styled(k, fg(color)));
        if !r.sub.is_empty() && room > 3 {
            sub.push(Span::styled(" · ", fg(DIM)));
            room -= 3;
        }
    }
    sub.push(Span::styled(clip(&r.sub, room), fg(DIM)));
    [first, Line::from(sub)]
}

/// Claude's plan window, then each CLI’s spend of this month and of today (#190). A limit that
/// makes new runs wait says so after its figure, in red; a narrow pane wraps, never cuts.
fn limit_lines(limits: &Limits, width: usize) -> Vec<Line<'static>> {
    let w = &limits.window;
    let mut claude = match w.claude_pct {
        Some(pct) => format!("claude 5 h {pct:.0}%"),
        None => "claude 5 h not read".to_owned(),
    };
    if let Some(week) = &w.seven_day {
        claude.push_str(&format!(" · 7 days {:.0}%", week.pct));
    }
    if w.usage_limit.is_some() {
        claude.push_str(" · usage limit hit");
    }
    // As in the cost pane: a reading that failed makes runs wait too.
    let claude_waits = w.held() || (w.claude_pct.is_none() && w.unread.is_some());

    let mut lines = vec![(claude, claude_waits)];
    for agent in &limits.agents {
        if let Some(plan) = agent.plan {
            lines.push((plan.text(&agent.agent), plan.held()));
            continue;
        }
        for (name, spent, budget) in [
            ("month", agent.month_usd, Some(agent.month_budget_usd)),
            ("today", agent.day_usd, agent.day_budget_usd),
        ] {
            let of = budget.map_or(String::new(), |b| format!(" of ${b:.2}"));
            lines.push((
                format!("{} {name} ${spent:.2}{of}", agent.agent),
                budget.is_some_and(|b| spent >= b),
            ));
        }
    }
    lines
        .into_iter()
        .flat_map(|(mut text, waits)| {
            let style = if waits {
                text.push_str(" (runs wait)");
                fg(RED).add_modifier(Modifier::BOLD)
            } else {
                fg(TEXT)
            };
            wrap(&text, width)
                .into_iter()
                .map(move |l| Line::styled(l, style))
        })
        .collect()
}

/// The lines of the critical list that fit into `height`: each decision in full, the selected one
/// with its reason and what undoing takes, and scrolled so that it is in view.
fn list_lines(
    app: &App,
    selected: usize,
    width: usize,
    height: usize,
) -> Vec<(Line<'static>, Option<Color>)> {
    if app.data.critical.is_empty() {
        let none = "  no critical decisions wait for review";
        return vec![(Line::styled(clip(none, width), fg(DIM)), None)];
    }
    let mut lines = Vec::new();
    let (mut start, mut end) = (0, 0);
    for (n, d) in app.data.critical.iter().enumerate() {
        let chosen = n == selected;
        let bg = chosen.then_some(SELECTED);
        let offers = if d.offers_undo {
            "keep or undo"
        } else {
            "keep only"
        };
        let mut texts = vec![
            (format!("◆ {} {}", d.number, d.asked), TEXT),
            (format!("answer: {} · {offers}", d.answer), YELLOW),
        ];
        if chosen {
            start = lines.len();
            texts.push((format!("why: {}", d.why), DIM));
            texts.push((format!("undo: {}", d.undo), DIM));
        }
        for (text, color) in texts {
            for part in wrap(&text, width.saturating_sub(1)) {
                let part = format!(" {}", clean(&part));
                lines.push((Line::styled(part, fg(color)), bg));
            }
        }
        if chosen {
            end = lines.len();
        }
    }
    // A block taller than the pane shows its head.
    let offset = end.saturating_sub(height).min(start);
    lines.into_iter().skip(offset).collect()
}

pub struct Screen<'a>(pub &'a App);

impl Widget for Screen<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let app = self.0;
        let w = area.width as usize;
        let h = area.height;
        put(buf, area, 0, tabs(&app.data, app.view, w), None);
        // The banners start in the free row under the tabs: the pause (SYS-175), then the
        // chosen bug (F188). With both, all that follows moves one row down.
        let mut title = 1u16;
        let paused = app.data.paused.as_ref().map(|p| p.fit(w));
        let first = app.data.first.as_ref().map(|f| clip(f, w));
        // Auto mode (F179) wraps: a narrow pane must not lose the times or the count.
        let auto = app.data.auto.as_ref().map(|a| match a {
            AutoMode::On { since, until } => format!("AUTO since {since} until {until}"),
            AutoMode::Ended { at } => {
                let waiting = app.data.critical.len();
                let count = counted(waiting, "decision waits", "decisions wait");
                format!("auto mode ended {at} · {count}")
            }
        });
        let auto = auto.map_or_else(Vec::new, |a| wrap(&a, w));
        for banner in paused.into_iter().chain(auto).chain(first) {
            put(buf, area, title, Line::styled(banner, fg(YELLOW)), None);
            title += 1;
        }
        let title = title.max(2);
        let list = app.list_selected();
        let heading = match list {
            Some(_) => format!("critical list · {}", app.data.critical.len()),
            None => app.data.title(app.view),
        };
        put(
            buf,
            area,
            title,
            Line::styled(clip(&heading, w), fg(BLUE).add_modifier(Modifier::BOLD)),
            None,
        );

        // Rows: two lines each, between the title and the limits above the two footer lines.
        let first = title + 1;
        let footer = h.saturating_sub(2);
        let limits = app
            .data
            .limits
            .as_ref()
            .map_or_else(Vec::new, |l| limit_lines(l, w));
        // A low pane keeps room for one row before it shows the limits.
        let last = footer
            .saturating_sub(limits.len() as u16)
            .max((first + 2).min(footer));
        for (y, line) in (last..footer).zip(limits) {
            put(buf, area, y, line, None);
        }
        if let Some(selected) = list {
            let height = last.saturating_sub(first) as usize;
            for (y, (line, bg)) in (first..last).zip(list_lines(app, selected, w, height)) {
                put(buf, area, y, line, bg);
            }
        } else {
            let capacity = (last.saturating_sub(first) / 2) as usize;
            let rows = app.data.rows(app.view);
            if rows.is_empty() {
                put(
                    buf,
                    area,
                    first,
                    Line::styled(format!("  {}", BoardView::empty_text(app.view)), fg(DIM)),
                    None,
                );
            }
            let offset = (app.selected + 1).saturating_sub(capacity.max(1));
            for (n, r) in rows.iter().skip(offset).take(capacity).enumerate() {
                let y = first + (n as u16) * 2;
                let bg = (offset + n == app.selected).then_some(SELECTED);
                let [a, b] = row_lines(r, w);
                put(buf, area, y, a, bg);
                put(buf, area, y + 1, b, bg);
            }
        }

        // Footer: the prompt line of `p`, the message (e.g. the command Enter named) or the
        // hint, then the daemon line, as in the drawing (no rule between them).
        if h >= 2 {
            let prompt = app.prompt().map(|p| match p {
                Prompt::Pause(note) => prompt_line("pause, note", note, w),
                Prompt::Resume => clip("resume? enter yes · esc no", w),
                Prompt::Auto(time) => prompt_line("auto mode on for", time, w),
            });
            let keys = match list {
                Some(_) => "k keep · u undo · esc back",
                None => "enter answer · tab view · prefix+i",
            };
            let hint = match prompt.or_else(|| app.message.as_ref().map(|m| clip(m, w))) {
                Some(text) => Line::styled(text, fg(YELLOW)),
                None => spread(vec![], Span::styled(keys, fg(DIM)), w),
            };
            put(buf, area, h - 2, hint, None);
            let d = &app.data.daemon;
            put(
                buf,
                area,
                h - 1,
                Line::from(vec![
                    Span::styled("daemon ", fg(DIM)),
                    Span::styled(
                        if d.alive { "●" } else { "○" },
                        fg(if d.alive { GREEN } else { DIM }),
                    ),
                    Span::styled(
                        format!(" {}", clip(&d.detail, w.saturating_sub(9))),
                        fg(DIM),
                    ),
                ]),
                None,
            );
        }
    }
}

/// One frame as plain text, without styling.
pub fn frame_text(app: &App, width: u16, height: u16) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    Screen(app).render(area, &mut buf);
    buffer_text(&buf, area)
}

pub fn buffer_text(buf: &Buffer, area: Rect) -> String {
    let mut lines = Vec::new();
    for y in 0..area.height {
        let line: String = (0..area.width)
            .map(|x| buf[(x, y)].symbol().to_string())
            .collect();
        lines.push(line.trim_end().to_string());
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod u8_tests {
    use super::*;
    use crate::demo;

    #[test]
    fn u8_the_demo_marks_a_typed_into_run() {
        let mut app = App::new(demo::board());
        app.view = View::Running;
        let text = frame_text(&app, 60, 20);
        assert_eq!(text.matches('✎').count(), 1, "{text}");
        assert!(text.contains("fix · run 34 ✎"), "{text}");
    }
}
