//! Draws the plan pane: epics (features) with their stories (slices), the
//! selection lit, and a one-line note that the roadmap comes after G3.
//! Layout and colours follow the click dummy's plan tab.

use crate::plan::{Epic, PlanApp, Row, Story};
use crate::render::{BLUE, DIM, SELECTED, TEXT, buffer_text, clip, put};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Widget,
};

/// Width kept for the state word, so the columns line up.
const STATE: usize = 8;

pub struct Screen<'a>(pub &'a PlanApp);

fn dim() -> Style {
    Style::default().fg(DIM)
}

fn epic_line(e: &Epic, folded: bool, width: usize) -> Line<'static> {
    let (mark, color) = e.mark();
    let fold = if e.stories.is_empty() {
        " "
    } else if folded {
        "▸"
    } else {
        "▾"
    };
    let sub = if e.stories.is_empty() {
        e.stage().to_owned()
    } else {
        format!(
            "{} · {} stories · {} shipped",
            e.stage(),
            e.stories.len(),
            e.shipped()
        )
    };
    let head = format!(" {fold} {mark} {}  ", e.reference);
    let room = width.saturating_sub(head.chars().count());
    // The stage goes after the title when there is room, else the title is cut.
    let title_room = room.saturating_sub(sub.chars().count() + 3);
    let title = if e.title.chars().count() <= title_room {
        e.title.clone()
    } else {
        clip(&e.title, room)
    };
    let mut spans = vec![
        Span::styled(format!(" {fold} "), dim()),
        Span::styled(
            format!("{mark} {}", e.reference),
            Style::default().fg(color),
        ),
        Span::raw("  "),
        Span::styled(title.clone(), Style::default().fg(TEXT)),
    ];
    if title == e.title {
        let used = head.chars().count() + title.chars().count();
        let rest = width.saturating_sub(used + 2);
        spans.push(Span::styled(format!("  {}", clip(&sub, rest)), dim()));
    }
    Line::from(spans)
}

fn story_line(s: &Story, width: usize) -> Line<'static> {
    let needs = if s.after.is_empty() {
        "–".to_owned()
    } else {
        s.after.join(" ")
    };
    let head = format!("     {:<3} ", s.id);
    let mid = format!("  {needs:<7} {}p  ", s.paths);
    let room = width.saturating_sub(head.chars().count() + mid.chars().count() + STATE);
    Line::from(vec![
        Span::styled(head, dim()),
        Span::styled(
            format!("{:<room$}", clip(&s.title, room)),
            Style::default().fg(TEXT),
        ),
        Span::styled(mid, dim()),
        Span::styled(clip(&s.state, STATE), Style::default().fg(s.color())),
    ])
}

impl Widget for Screen<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let app = self.0;
        let w = area.width as usize;
        let stories: usize = app.view.epics.iter().map(|e| e.stories.len()).sum();
        put(
            buf,
            area,
            0,
            Line::from(vec![
                Span::styled(
                    " plan",
                    Style::default().fg(BLUE).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!(" · {} epics · {stories} stories", app.view.epics.len()),
                    dim(),
                ),
            ]),
            None,
        );
        let body = (area.height as usize).saturating_sub(4);
        let rows = app.rows();
        if rows.is_empty() {
            put(
                buf,
                area,
                2,
                Line::styled(
                    " no features yet · b42 feature \"text\" adds an idea",
                    dim(),
                ),
                None,
            );
        }
        // Scroll so that the selection is on screen.
        let first = (app.selected + 1).saturating_sub(body.max(1));
        for (i, row) in rows.iter().enumerate().skip(first).take(body) {
            let line = match *row {
                Row::Epic(e) => {
                    let e = &app.view.epics[e];
                    epic_line(e, app.is_folded(e), w)
                }
                Row::Story(e, s) => story_line(&app.view.epics[e].stories[s], w),
            };
            let bg = (i == app.selected).then_some(SELECTED);
            put(buf, area, (2 + i - first) as u16, line, bg);
        }
        if area.height >= 3 {
            let line = match &app.message {
                Some(m) => Line::styled(format!(" {}", clip(m, w.saturating_sub(1))), dim()),
                None => Line::styled(" roadmap after G3", dim()),
            };
            put(buf, area, area.height - 2, line, None);
            put(
                buf,
                area,
                area.height - 1,
                Line::styled(" j/k move · enter fold · q quit", dim()),
                None,
            );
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
