//! Draws the pane `roadmap`: one row per milestone, the columns done, now, next and later, and
//! a card per feature with its stories. Layout and colours follow the drawing
//! `PlanRoadmap.dc.html`.

use crate::plan::{
    COLUMNS, Feature, MilestoneNode, PlanApp, PlanView, Waiting, clean, column_name, repo_name,
};
use crate::render::{
    BLUE, DIM, GREEN, PURPLE, RED, SELECTED, TEXT, YELLOW, buffer_text, clip, counted,
};
use b42_feature::requirements::{Requirement, Status};
use b42_feature::roadmap::Column;
use b42_store::agent_choice::Target;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Clear, Widget},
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

/// The lines of a card about what the feature waits for. Only an open Inbox item makes it wait
/// for the owner, and the line names that item as the inbox shows it (#247).
fn waiting_lines(state: &str, waits: &Waiting) -> Vec<(String, Color)> {
    match waits {
        Waiting::Owner(item) => {
            let (mark, what, color) = match state {
                "shaped" => ("◆", "draft", YELLOW),
                "cut" => ("◆", "stories", YELLOW),
                _ => ("!", "exception", RED),
            };
            vec![(
                format!("{mark} waits for you: Inbox #{item} · {what}"),
                color,
            )]
        }
        Waiting::Answered => vec![(format!("{state} · answered, not moved on yet"), DIM)],
        Waiting::Check {
            running,
            failed,
            held,
        } => {
            let first = if *running {
                "the Check step is running"
            } else {
                "waits for the Check step"
            };
            let mut lines = vec![(format!("{state} · {first}"), DIM)];
            if let Some(reason) = failed {
                lines.push((format!("last Check failed: {reason}"), RED));
            }
            lines.extend(held.iter().map(|why| (why.clone(), DIM)));
            lines
        }
    }
}

/// The lines of a card under its title: where the feature is.
fn state_lines(f: &Feature) -> Vec<(String, Color)> {
    let text = match (f.column, f.state.as_str()) {
        (Column::Done, _) => match &f.accepted_on {
            Some(day) => format!("accepted {day}"),
            None => "accepted".to_owned(),
        },
        (Column::Now, state @ ("shaped" | "cut" | "exception")) => match &f.waits {
            Some(waits) => return waiting_lines(state, waits),
            None => state.to_owned(),
        },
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
    vec![(text, DIM)]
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
    let mut lines = vec![(format!("{place}{} {}", view.short(f), f.title), TEXT)];
    lines.extend(state_lines(f));
    if let Some(agent) = view.agents.get(&Target::Feature(f.id)) {
        lines.push((format!("agent {agent}"), DIM));
    }
    lines.extend(f.stories.iter().map(|s| {
        let (mark, color) = story_mark(&s.state);
        let own = view
            .agents
            .get(&Target::Story(f.id, s.id.clone()))
            .map_or_else(String::new, |a| format!("[{a}] "));
        (
            format!("{mark} F{}.{} {own}{}", f.issue, s.n, s.title),
            color,
        )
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
    bug_list(app, width, &mut pieces, &mut top, &mut focus);
    (pieces, top, focus)
}

/// The list `bugs` below the milestone rows: number, title and state, the bug put first marked.
/// Without a bug there is no list.
fn bug_list(
    app: &PlanApp,
    width: usize,
    pieces: &mut Vec<Piece>,
    top: &mut usize,
    focus: &mut Option<(usize, usize)>,
) {
    let view = &app.view;
    if view.bugs.is_empty() {
        return;
    }
    let inner = width.saturating_sub(2);
    let mut push = |line, x, width, text, style| {
        pieces.push(Piece {
            line,
            x,
            width,
            text,
            style,
        });
    };
    push(*top, 1, inner, "─".repeat(inner), fg(LINE));
    let heading = fg(TEXT).add_modifier(Modifier::BOLD);
    push(*top + 1, 1, inner, "bugs".to_owned(), heading);
    *top += 2;
    let selected = app.selected_bug().map(|b| b.id);
    for bug in &view.bugs {
        let lit = selected == Some(bug.id);
        let base = if lit {
            Style::default().bg(SELECTED)
        } else {
            Style::default()
        };
        let mark = if bug.chosen { "▶" } else { " " };
        let number = view.short_bug(bug);
        let mut state = format!(" · {}", clean(&bug.state));
        if let Some(agent) = view.agents.get(&Target::Bug(bug.id)) {
            state.push_str(&format!(" · {agent}"));
        }
        // The mark, the number and the state stay; the title is cut.
        let before = number.chars().count() + 3;
        let room = inner.saturating_sub(before + state.chars().count());
        let title = clip(&clean(&bug.title), room);
        let after = before + title.chars().count();
        if lit {
            *focus = Some((*top, *top));
            push(*top, 1, inner, " ".repeat(inner), base);
        }
        push(*top, 1, inner, mark.to_owned(), base.fg(YELLOW));
        push(*top, 3, inner.saturating_sub(2), number, base.fg(RED));
        let title_x = 1 + before;
        push(*top, title_x, room, title, base.fg(TEXT));
        push(
            *top,
            1 + after,
            inner.saturating_sub(after),
            state,
            base.fg(DIM),
        );
        *top += 1;
    }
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
        if let Some(requirement) = app.open_requirement() {
            window(app, requirement, area, buf);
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

/// A requirement link: the id in its kind's colour, `rest` after it, underlined; the one in
/// focus is lit.
pub(crate) fn link_spans(id: &str, rest: &str, focused: bool) -> [Span<'static>; 2] {
    let color = if id.starts_with("StR") { PURPLE } else { BLUE };
    let mut style = Style::default().add_modifier(Modifier::UNDERLINED);
    if focused {
        style = style.bg(SELECTED).add_modifier(Modifier::BOLD);
    }
    [
        Span::styled(id.to_owned(), style.fg(color)),
        Span::styled(rest.to_owned(), style.fg(TEXT)),
    ]
}

/// The columns `text` takes.
fn cells(text: &str) -> usize {
    Span::raw(text).width()
}

/// All of `text` in lines of at most `width`, broken between words; a longer word is broken
/// where the line ends.
fn fold(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in clean_words(text) {
        let line = lines.last_mut().expect("never empty");
        if !line.is_empty() {
            if cells(line) + 1 + cells(&word) <= width {
                line.push(' ');
                line.push_str(&word);
                continue;
            }
            lines.push(String::new());
        }
        for c in word.chars() {
            let line = lines.last_mut().expect("never empty");
            if !line.is_empty() && cells(line) + cells(c.encode_utf8(&mut [0; 4])) > width {
                lines.push(c.to_string());
            } else {
                line.push(c);
            }
        }
    }
    lines
}

/// The words of untrusted text, without control characters.
fn clean_words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split_whitespace()
        .map(clean)
        .filter(|word| !word.is_empty())
}

/// The paragraphs, list items and table rows of a requirement's text; an empty one stands for a
/// blank line. The lines of one paragraph are joined, to be wrapped anew.
fn blocks(text: &str) -> Vec<String> {
    let mut blocks: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim) {
        let number = line.trim_start_matches(|c: char| c.is_ascii_digit());
        let starts = ["- ", "* ", "|"].iter().any(|s| line.starts_with(s))
            || (number.len() < line.len() && number.starts_with(". "));
        match blocks.last_mut() {
            Some(last) if !starts && !line.is_empty() && !last.is_empty() => {
                last.push(' ');
                last.push_str(line);
            }
            _ => blocks.push(line.to_owned()),
        }
    }
    blocks
}

/// What the window of a requirement shows.
struct Window {
    /// The first line of the id and title, which does not scroll away.
    head: Line<'static>,
    body: Vec<Line<'static>>,
    /// The lines of the link in focus, in `body`.
    focus: Option<(usize, usize)>,
}

fn window_lines(app: &PlanApp, r: &Requirement, width: usize) -> Window {
    let mut body = Vec::new();
    let mut focus = None;
    let plain = |body: &mut Vec<Line<'static>>, text: &str, style: Style| {
        body.extend(
            fold(text, width)
                .into_iter()
                .map(|l| Line::styled(l, style)),
        );
    };
    let bold = fg(TEXT).add_modifier(Modifier::BOLD);
    // `esc close` stands at the right of the first line.
    let title = fold(
        &format!("{} {}", r.id, r.title),
        width.saturating_sub(11).max(1),
    );
    let mut title = title.into_iter();
    let first = title.next().unwrap_or_default();
    let color = if r.id.starts_with("StR") {
        PURPLE
    } else {
        BLUE
    };
    let mut head = match first.strip_prefix(r.id.as_str()) {
        Some(rest) => vec![
            Span::styled(r.id.clone(), bold.fg(color)),
            Span::styled(rest.to_owned(), bold),
        ],
        None => vec![Span::styled(first, bold)],
    };
    let used: usize = head.iter().map(Span::width).sum();
    head.push(Span::raw(" ".repeat(width.saturating_sub(used + 9).max(1))));
    head.push(Span::styled("esc", bold.fg(BLUE)));
    head.push(Span::styled(" close", fg(TEXT)));
    body.extend(title.map(|l| Line::styled(l, bold)));
    let (status, color) = match r.status {
        Status::Fulfilled => (r.status.to_string(), GREEN),
        Status::NotYet { .. } => (format!("not yet fulfilled · {}", r.status), SOFT),
        Status::Proposed | Status::NoStoryYet => (r.status.to_string(), YELLOW),
    };
    plain(&mut body, &status, fg(color));
    body.push(Line::default());
    for block in blocks(&r.text) {
        plain(&mut body, &block, fg(TEXT));
    }
    let links = app.linked(r);
    if !links.is_empty() {
        body.push(Line::default());
        let label = if r.id.starts_with("StR") {
            "system requirements that serve it"
        } else {
            "serves the stakeholder requirement"
        };
        plain(&mut body, label, fg(DIM));
        for link in links {
            let focused = app.focused_link() == Some(link.id.as_str());
            let start = body.len();
            for (i, line) in fold(&format!("{} {}", link.id, link.title), width)
                .into_iter()
                .enumerate()
            {
                let (id, rest) = match line.strip_prefix(link.id.as_str()) {
                    Some(rest) if i == 0 => (link.id.as_str(), rest),
                    _ => ("", line.as_str()),
                };
                body.push(Line::from(link_spans(id, rest, focused).to_vec()));
            }
            if focused {
                focus = Some((start, body.len() - 1));
            }
        }
    }
    body.push(Line::default());
    plain(&mut body, "built by", fg(DIM));
    // The feature of the roadmap with this number, in the selected one's repository.
    let repo = app.selected().map_or("", |(_, f)| repo_name(f));
    let feature = |issue: i32| {
        app.view
            .features()
            .find(|f| f.issue == issue && repo_name(f) == repo)
    };
    for s in &r.stories {
        let story = feature(s.feature).and_then(|f| f.stories.iter().find(|t| t.id == s.slug));
        let (n, title) = story.map_or((s.n, s.slug.as_str()), |t| (t.n, t.title.as_str()));
        let (mark, color) = story_mark(&s.state);
        let text = format!("{mark} F{}.{n} {title} · {}", s.feature, s.state);
        plain(&mut body, &text, fg(color));
    }
    if r.stories.is_empty() {
        plain(&mut body, "· no story yet", fg(DIM));
    }
    body.push(Line::default());
    let from = r.feature.map(|issue| match feature(issue) {
        Some(f) => format!("from {} {} · ", app.view.short(f), f.title),
        None => format!("from F{issue} · "),
    });
    let source = format!("{}{}", from.unwrap_or_default(), r.file);
    plain(&mut body, &source, fg(DIM));
    Window {
        head: Line::from(head),
        body,
        focus,
    }
}

/// The window of a requirement, in its frame over the middle of the dimmed roadmap.
fn window(app: &PlanApp, requirement: &Requirement, area: Rect, buf: &mut Buffer) {
    buf.set_style(area, Style::default().add_modifier(Modifier::DIM));
    let width = (area.width.saturating_mul(92) / 100)
        .max(area.width.min(40))
        .min(100);
    let side = if width >= 20 { 3 } else { 0 };
    let text_width = width.saturating_sub(2 + 2 * side);
    let content = window_lines(app, requirement, usize::from(text_width));
    let most = (area.height.saturating_mul(9) / 10).max(area.height.min(8));
    // The frame, a blank line above and below, the head and the body.
    let wanted = u16::try_from(content.body.len()).map_or(u16::MAX, |n| n.saturating_add(5));
    let height = wanted.min(most);
    let frame = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    let kind = if requirement.id.starts_with("StR") {
        " stakeholder requirement "
    } else {
        " system requirement "
    };
    Clear.render(frame, buf);
    let block = Block::bordered()
        .border_style(fg(BLUE))
        .title(Span::styled(kind, fg(BLUE)));
    let inner = block.inner(frame);
    block.render(frame, buf);
    let pad = u16::from(inner.height >= 6);
    let x = inner.x + side;
    let room = usize::from(inner.height.saturating_sub(2 * pad + 1));
    if inner.height == 0 {
        return;
    }
    buf.set_line(x, inner.y + pad, &content.head, text_width);
    let last = content.body.len().saturating_sub(room);
    let mut first = app.scroll.get().min(last);
    if app.reveal.take()
        && let Some((top, bottom)) = content.focus
    {
        first = first.max((bottom + 1).saturating_sub(room)).min(top);
    }
    app.scroll.set(first);
    for (i, line) in content.body.iter().skip(first).take(room).enumerate() {
        buf.set_line(x, inner.y + pad + 1 + i as u16, line, text_width);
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
