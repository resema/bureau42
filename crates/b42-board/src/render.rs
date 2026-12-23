//! Draws a [`BoardView`]. Pure: no I/O, so it renders into any buffer.

use crate::model::{BoardView, RunState};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::{Paragraph, Widget},
};

pub struct Screen<'a>(pub &'a BoardView);

fn put(buf: &mut Buffer, area: Rect, row: u16, text: &str, style: Style) {
    if row < area.height {
        let line = Rect::new(area.x, area.y + row, area.width, 1);
        Paragraph::new(text.to_string())
            .style(style)
            .render(line, buf);
    }
}

/// `left` with `right` flush against the right edge of `width` columns.
fn spread(left: &str, right: &str, width: u16) -> String {
    let used = left.chars().count() + right.chars().count();
    let gap = (width as usize).saturating_sub(used).max(1);
    format!("{left}{}{right}", " ".repeat(gap))
}

fn mmss(secs: u32) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

fn minutes(m: f64) -> String {
    if m.fract() == 0.0 {
        format!("{m:.0} min")
    } else {
        format!("{m:.1} min")
    }
}

impl Widget for Screen<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let v = self.0;
        let w = area.width;
        let plain = Style::default();
        let head = Style::default().add_modifier(Modifier::BOLD);
        let dim = Style::default().fg(Color::DarkGray);
        let mut row = 0u16;
        let mut line = |buf: &mut Buffer, text: &str, style: Style| {
            put(buf, area, row, text, style);
            row += 1;
        };

        line(buf, &spread("NEEDS YOU", "prefix+i", w), head);
        if v.needs_you.is_empty() {
            line(buf, "  nothing needs you", dim);
        }
        for (n, i) in v.needs_you.iter().enumerate() {
            let options: Vec<String> = i.options.iter().map(|o| format!("[{o}]")).collect();
            let text = spread(
                &format!(
                    "{} {:<8} {}: {}",
                    if n == 0 { "▸" } else { " " },
                    i.subject,
                    i.kind,
                    i.title
                ),
                &options.join(" "),
                w,
            );
            line(buf, &text, Style::default().fg(Color::Yellow));
        }
        line(buf, "", plain);

        line(buf, "RUNNING", head);
        if v.running.is_empty() {
            line(buf, "  nothing runs", dim);
        }
        for r in &v.running {
            let mark = match r.state {
                RunState::Active => "●",
                RunState::Waiting => "◐",
            };
            let mut text = format!("{mark} {:<8} {:<9}", r.subject, r.phase);
            if let Some(id) = r.run_id {
                text.push_str(&format!(" run {id:<4}"));
            }
            if let Some(s) = r.elapsed_secs {
                text.push_str(&format!(" {:>5}", mmss(s)));
            }
            if let Some(c) = r.cost_pu {
                text.push_str(&format!("  {c:.2} pu"));
            }
            if !r.note.is_empty() {
                // A waiting line has no run columns: its note starts where
                // an active line's `run` column does.
                let sep = if r.run_id.is_some() { "  " } else { " " };
                text.push_str(&format!("{sep}{}", r.note));
            }
            line(buf, &text, plain);
        }
        line(buf, "", plain);

        let summary = format!(
            "{} shipped · {:.2} pu",
            v.shipped_today.len(),
            v.shipped_cost_pu
        );
        line(buf, &spread("SHIPPED TODAY", &summary, w), head);
        if v.shipped_today.is_empty() {
            line(buf, "  nothing yet", dim);
        }
        for s in &v.shipped_today {
            let text = format!(
                "✓ {:<8} {:<30} {:<9} PR #{:<4} {}",
                s.subject,
                s.title,
                minutes(s.minutes),
                s.pr,
                s.commit
            );
            line(buf, &text, Style::default().fg(Color::Green));
        }

        // Footer: the daemon line sits on the second-to-last row, keys below.
        if area.height >= 2 {
            let d = &v.daemon;
            let text = format!(
                "daemon {} {}  last pass {}",
                if d.alive { "●" } else { "○" },
                d.last_pass,
                d.last_result
            );
            put(buf, area, area.height - 2, &text, dim);
        }
        put(buf, area, area.height.saturating_sub(1), "q quit", dim);
    }
}

/// One frame as plain text, without styling (the same idea as the Inbox TUI).
pub fn frame_text(view: &BoardView, width: u16, height: u16) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    Screen(view).render(area, &mut buf);
    let mut lines = Vec::new();
    for y in 0..height {
        let line: String = (0..width)
            .map(|x| buf[(x, y)].symbol().to_string())
            .collect();
        lines.push(line.trim_end().to_string());
    }
    lines.join("\n") + "\n"
}
