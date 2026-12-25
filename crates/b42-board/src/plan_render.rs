//! Draws the plan pane: goals, each with its epics (features) and their stories (slices), the
//! selection lit, and a last line for a move or a new goal in progress.
//! Layout and colours follow the click dummy's plan tab.

use crate::plan::{Epic, GoalNode, PlanApp, Row, Story};
use crate::render::{BLUE, DIM, GREEN, SELECTED, TEXT, YELLOW, buffer_text, clip, put};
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

fn epic_line(e: &Epic, folded: bool, marked: bool, width: usize) -> Line<'static> {
    // A marked feature shows `✓` in the first column of its indent.
    let indent = if marked { "✓ " } else { "  " };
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
    let head = format!("{indent} {fold} {mark} {}  ", e.reference);
    let room = width.saturating_sub(head.chars().count());
    // The stage goes after the title when there is room, else the title is cut.
    let title_room = room.saturating_sub(sub.chars().count() + 3);
    let title = if e.title.chars().count() <= title_room {
        e.title.clone()
    } else {
        clip(&e.title, room)
    };
    let mut spans = vec![
        Span::styled(
            format!("{indent} {fold} "),
            if marked {
                Style::default().fg(GREEN)
            } else {
                dim()
            },
        ),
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

/// `no goal` is not a goal: it has no number and no state.
fn goal_line(g: &GoalNode, folded: bool, width: usize) -> Line<'static> {
    let fold = if g.epics.is_empty() {
        " "
    } else if folded {
        "▸"
    } else {
        "▾"
    };
    let Some(id) = g.id else {
        let sub = format!("{} features", g.epics.len());
        return Line::from(vec![
            Span::styled(format!(" {fold} "), dim()),
            Span::styled("no goal", dim().add_modifier(Modifier::BOLD)),
            Span::styled(format!("  {sub}"), dim()),
        ]);
    };
    let color = if g.state == "closed" { GREEN } else { YELLOW };
    let sub = format!(
        "{} · {} of {} accepted",
        g.state,
        g.accepted(),
        g.epics.len()
    );
    let head = format!(" {fold} ◎ goal {id}  ");
    let room = width.saturating_sub(head.chars().count());
    // The name is kept whole when it fits; the state and count take what is left.
    let name = clip(&g.name, room);
    let used = head.chars().count() + name.chars().count();
    let rest = width.saturating_sub(used + 2);
    Line::from(vec![
        Span::styled(format!(" {fold} "), dim()),
        Span::styled(format!("◎ goal {id}"), Style::default().fg(color)),
        Span::raw("  "),
        Span::styled(name, Style::default().fg(TEXT).add_modifier(Modifier::BOLD)),
        Span::styled(format!("  {}", clip(&sub, rest)), dim()),
    ])
}

fn story_line(s: &Story, width: usize) -> Line<'static> {
    let needs = if s.after.is_empty() {
        "–".to_owned()
    } else {
        s.after.join(" ")
    };
    let head = format!("       {:<3} ", s.id);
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
        let stories: usize = app.view.epics().map(|e| e.stories.len()).sum();
        let goals = app.view.goals.iter().filter(|g| g.id.is_some()).count();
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
                    format!(
                        " · {goals} goals · {} epics · {stories} stories",
                        app.view.epics().count()
                    ),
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
                    " no features yet · b42 feature \"text\" adds an idea · n makes a goal",
                    dim(),
                ),
                None,
            );
        }
        // While a feature is grabbed the goal `j`/`k` chose is lit, not the cursor.
        let target = app.grab.as_ref().map(|g| g.target);
        // Scroll so that the selection (or the chosen goal) is on screen.
        let focus = match target {
            Some(t) => rows
                .iter()
                .position(|r| *r == Row::Goal(t))
                .unwrap_or(app.selected),
            None => app.selected,
        };
        let first = (focus + 1).saturating_sub(body.max(1));
        for (i, row) in rows.iter().enumerate().skip(first).take(body) {
            let line = match *row {
                Row::Goal(g) => {
                    let goal = &app.view.goals[g];
                    goal_line(goal, app.is_goal_folded(goal), w)
                }
                Row::Epic(g, e) => {
                    let e = &app.view.goals[g].epics[e];
                    epic_line(
                        e,
                        app.is_folded(&e.reference),
                        app.marked.contains(&e.id),
                        w,
                    )
                }
                Row::Story(g, e, s) => story_line(&app.view.goals[g].epics[e].stories[s], w),
            };
            let lit = match target {
                Some(t) => *row == Row::Goal(t),
                None => i == app.selected,
            };
            put(
                buf,
                area,
                (2 + i - first) as u16,
                line,
                lit.then_some(SELECTED),
            );
        }
        if area.height >= 3 {
            put(buf, area, area.height - 2, status_line(app, w), None);
            put(
                buf,
                area,
                area.height - 1,
                Line::styled(footer(app), dim()),
                None,
            );
        }
    }
}

/// The line above the footer: a prompt, a move in progress, or the last message.
fn status_line(app: &PlanApp, w: usize) -> Line<'static> {
    if let Some(p) = &app.prompt {
        let with = match app.marked.len() {
            0 => String::new(),
            n => format!(" with {n} marked"),
        };
        let ask = if p.name.is_none() {
            format!("new goal{with}, name: ")
        } else {
            format!("new goal{with}, what is true when it is reached: ")
        };
        let text = format!(" {ask}{}▏", p.draft);
        // Keep the end of the text, where the cursor is.
        let skip = text.chars().count().saturating_sub(w);
        return Line::styled(
            text.chars().skip(skip).collect::<String>(),
            Style::default().fg(YELLOW),
        );
    }
    if let Some(g) = &app.grab {
        let goal = &app.view.goals[g.target];
        let text = format!(
            " move {} to goal {} {} · enter drops it there",
            g.reference,
            goal.id.unwrap_or(0),
            goal.name
        );
        return Line::styled(clip(&text, w), Style::default().fg(YELLOW));
    }
    match &app.message {
        Some(m) => Line::styled(format!(" {}", clip(m, w.saturating_sub(1))), dim()),
        None if !app.marked.is_empty() => Line::styled(
            clip(
                &format!(" {} marked · n makes a goal with them", app.marked.len()),
                w,
            ),
            dim(),
        ),
        None => Line::styled("", dim()),
    }
}

fn footer(app: &PlanApp) -> &'static str {
    if app.prompt.is_some() {
        " enter next · esc cancel"
    } else if app.grab.is_some() {
        " j/k choose goal · enter drop · esc cancel"
    } else {
        " j/k · enter fold · space mark · m move · n goal"
    }
}

/// One frame as plain text, without styling.
pub fn frame_text(app: &PlanApp, width: u16, height: u16) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    Screen(app).render(area, &mut buf);
    buffer_text(&buf, area)
}
