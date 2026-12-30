//! Draws the pane `roadmap`: one row per milestone, the columns done, now, next and later, and
//! a card per feature with its stories. Layout and colours follow the drawing
//! `PlanRoadmap.dc.html`.

use crate::plan::{COLUMNS, Feature, MilestoneNode, PlanApp, PlanView, column_name};
use crate::render::{
    BLUE, DIM, GREEN, PURPLE, RED, SELECTED, TEXT, YELLOW, buffer_text, clip, counted,
};
use b42_feature::roadmap::Column;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::Widget,
};

/// The widths of the columns (milestone, done, now, next, later), in shares.
const SHARES: [usize; 5] = [27, 28, 42, 42, 34];
const CARD: Color = Color::Rgb(0x1F, 0x21, 0x30);
const LINE: Color = Color::Rgb(0x2F, 0x33, 0x49);
/// The quieter text of the drawing.
pub(crate) const SOFT: Color = Color::Rgb(0xA9, 0xB1, 0xD6);

pub struct Screen<'a>(pub &'a PlanApp);

fn fg(c: Color) -> Style {
    Style::default().fg(c)
}

/// A piece of text in the body, at a line that may be scrolled off.
struct Piece {
    line: usize,
    x: usize,
    width: usize,
    text: String,
    style: Style,
}

fn tone(column: Column) -> Color {
    match column {
        Column::Done => GREEN,
        Column::Now => BLUE,
        Column::Next => TEXT,
        Column::Later => DIM,
    }
}

/// The second line of a card: where the feature is.
fn state_line(f: &Feature) -> (String, Color) {
    let text = match (f.column, f.state.as_str()) {
        (Column::Done, _) => match &f.accepted_on {
            Some(day) => format!("accepted {day}"),
            None => "accepted".to_owned(),
        },
        (Column::Now, "shaped") => return ("◆ waits for you: approve the draft".into(), YELLOW),
        (Column::Now, "cut") => return ("◆ waits for you: approve the stories".into(), YELLOW),
        (Column::Now, "exception") => return ("! waits for you: an exception".into(), RED),
        (Column::Next, state) if f.stories.is_empty() => {
            format!("{state} · stories come after its design")
        }
        (Column::Later, state) => format!("{state} · parked"),
        (_, state) if f.stories.is_empty() => state.to_owned(),
        (_, state) => format!(
            "{state} · {} of {} shipped",
            f.shipped(),
            counted(f.stories.len(), "story", "stories")
        ),
    };
    (text, DIM)
}

fn story_mark(state: &str) -> (&'static str, Color) {
    match state {
        "shipped" => ("■", GREEN),
        "building" => ("●", BLUE),
        "ready" => ("○", SOFT),
        _ => ("·", DIM),
    }
}

/// The lines of a card.
fn card(view: &PlanView, f: &Feature) -> Vec<(String, Color)> {
    let place = f.place.map(|p| format!("{p} · ")).unwrap_or_default();
    let mut lines = vec![
        (format!("{place}{} {}", view.short(f), f.title), TEXT),
        state_line(f),
    ];
    lines.extend(f.stories.iter().map(|s| {
        let (mark, color) = story_mark(&s.state);
        (format!("{mark} F{}.{} {}", f.issue, s.n, s.title), color)
    }));
    lines
}

/// The first column of a row: the milestone, its count and its demo sentence.
fn milestone_lines(g: &MilestoneNode) -> Vec<(String, Style)> {
    let features = counted(g.features.len(), "feature", "features");
    if g.id.is_none() {
        return vec![
            (g.reference(), fg(DIM).add_modifier(Modifier::BOLD)),
            (features, fg(DIM)),
        ];
    }
    let done = g.cards(Column::Done).len();
    vec![
        (
            format!("{} {}", g.reference(), g.name),
            fg(TEXT).add_modifier(Modifier::BOLD),
        ),
        (format!("{done} of {} accepted", g.features.len()), fg(DIM)),
        (g.demo.clone(), fg(SOFT)),
    ]
}

/// `text` in lines of at most `width`, broken between words; a longer word is cut.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(clip(word, width)),
        }
    }
    lines
}

/// Where each column begins and how wide it is: one cell at each edge and between columns.
fn columns(width: usize) -> [(usize, usize); 5] {
    let room = width.saturating_sub(6);
    let all: usize = SHARES.iter().sum();
    let mut at = 1;
    SHARES.map(|share| {
        let w = room * share / all;
        let column = (at, w);
        at += w + 1;
        column
    })
}

/// The body below the header, and the lines of the selected card.
fn body(app: &PlanApp, width: usize) -> (Vec<Piece>, usize, Option<(usize, usize)>) {
    let cols = columns(width);
    let selected = app.selected().map(|(_, f)| f.id);
    let mut pieces = Vec::new();
    let mut focus = None;
    let mut top = 0;
    for g in &app.view.milestones {
        pieces.push(Piece {
            line: top,
            x: 1,
            width: width.saturating_sub(2),
            text: "─".repeat(width.saturating_sub(2)),
            style: fg(LINE),
        });
        top += 1;
        let (x, w) = cols[0];
        let mut head = milestone_lines(g);
        // The demo sentence, after the name and the count, takes the lines it needs.
        if let Some((sentence, style)) = (head.len() > 2).then(|| head.pop()).flatten() {
            head.extend(wrap(&sentence, w).into_iter().map(|line| (line, style)));
        }
        let mut height = head.len();
        for (i, (text, style)) in head.into_iter().enumerate() {
            pieces.push(Piece {
                line: top + i,
                x,
                width: w,
                text: clip(&text, w),
                style,
            });
        }
        // The milestone's number has its own colour.
        if g.id.is_some() {
            pieces.push(Piece {
                line: top,
                x,
                width: w,
                text: clip(&g.reference(), w),
                style: fg(PURPLE),
            });
        }
        for (column, (x, w)) in COLUMNS.into_iter().zip(cols.into_iter().skip(1)) {
            let mut line = 0;
            for f in g.cards(column) {
                if line > 0 {
                    line += 1;
                }
                let lit = selected == Some(f.id);
                let bg = if lit { SELECTED } else { CARD };
                let lines = card(&app.view, f);
                if lit {
                    focus = Some((top + line, top + line + lines.len() - 1));
                }
                for (i, (text, color)) in lines.into_iter().enumerate() {
                    let room = w.saturating_sub(2);
                    let text = clip(&text, room);
                    pieces.push(Piece {
                        line: top + line,
                        x,
                        width: w,
                        text: format!(" {text:<room$} "),
                        style: fg(color).bg(bg),
                    });
                    // The place and the ref carry the column's colour.
                    if i == 0 {
                        let short = app.view.short(f);
                        let end = text.find(&short).map_or(0, |at| at + short.len());
                        pieces.push(Piece {
                            line: top + line,
                            x: x + 1,
                            width: room,
                            text: text[..end].to_owned(),
                            style: fg(tone(column)).bg(bg),
                        });
                    }
                    line += 1;
                }
            }
            height = height.max(line);
        }
        top += height;
    }
    (pieces, top, focus)
}

/// The names of the columns and what they mean.
fn header(buf: &mut Buffer, area: Rect) {
    let words = [
        ("milestone", DIM, ""),
        (column_name(Column::Done), GREEN, " · real dates"),
        (column_name(Column::Now), BLUE, " · bureau42 works on it"),
        (
            column_name(Column::Next),
            TEXT,
            " · starts by itself, in this order",
        ),
        (column_name(Column::Later), DIM, " · waits for you"),
    ];
    for ((word, color, note), (x, w)) in words.into_iter().zip(columns(area.width as usize)) {
        if w == 0 {
            continue;
        }
        let style = if note.is_empty() {
            fg(color)
        } else {
            fg(color).add_modifier(Modifier::BOLD)
        };
        let at = area.x + x as u16;
        let (end, _) = buf.set_stringn(at, area.y, word, w, style);
        let left = w - usize::from(end - at);
        buf.set_stringn(end, area.y, clip(note, left), left, fg(DIM));
    }
}

impl Widget for Screen<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let app = self.0;
        if area.height == 0 {
            return;
        }
        header(buf, area);
        let room = usize::from(area.height - 1);
        let (pieces, height, focus) = body(app, area.width as usize);
        // Scroll just far enough that the selected card is on screen, its first line first.
        let first = focus.map_or(0, |(top, bottom)| {
            (bottom + 1).saturating_sub(room).min(top)
        });
        for p in pieces {
            if p.line >= first && p.line < first + room {
                let y = area.y + 1 + (p.line - first) as u16;
                let width = p.width.min(usize::from(area.width).saturating_sub(p.x));
                buf.set_stringn(area.x + p.x as u16, y, &p.text, width, p.style);
            }
        }
        if height == 0 && room > 1 {
            buf.set_stringn(
                area.x + 1,
                area.y + 2,
                "no features yet · b42 feature \"text\" adds an idea",
                usize::from(area.width).saturating_sub(1),
                fg(DIM),
            );
        }
        let width = usize::from(area.width).saturating_sub(1);
        let status = match app.question() {
            Some((question, typed)) => Some(prompt_line(question, typed, width)),
            None => app.notice().map(|notice| clip(notice, width)),
        };
        if let Some(status) = status {
            buf.set_stringn(
                area.x + 1,
                area.bottom() - 1,
                format!("{status:<width$}"),
                width,
                fg(YELLOW),
            );
        }
    }
}

/// An open question with what is typed, in at most `width`: a long answer shows its end.
pub(crate) fn prompt_line(question: &str, typed: &str, width: usize) -> String {
    let room = width.saturating_sub(question.chars().count() + 3);
    let length = typed.chars().count();
    let shown = if length <= room {
        typed.to_owned()
    } else {
        let tail = typed.chars().skip(length + 1 - room.max(1));
        format!("…{}", tail.collect::<String>())
    };
    clip(&format!("{question}: {shown}▏"), width)
}

/// One frame as plain text, without styling.
pub fn frame_text(app: &PlanApp, width: u16, height: u16) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    Screen(app).render(area, &mut buf);
    buffer_text(&buf, area)
}
