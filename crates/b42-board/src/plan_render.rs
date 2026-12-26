//! Draws the plan pane: milestones, each with its features and their stories, the
//! selection lit, and a last line for a move or a new milestone in progress.
//! Layout and colours follow the click dummy's plan tab.

use crate::feature::depths;
use crate::plan::{Feature, MilestoneNode, PlanApp, Row, Story};
use crate::render::{BLUE, DIM, GREEN, SELECTED, TEXT, YELLOW, buffer_text, clip, counted, put};
use b42_feature::names;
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

fn feature_line(e: &Feature, folded: bool, marked: bool, width: usize) -> Line<'static> {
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
            "{} · {} · {} shipped",
            e.stage(),
            counted(e.stories.len(), "story", "stories"),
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

/// `no milestone` is not a milestone: it has no number and no state.
fn milestone_line(g: &MilestoneNode, folded: bool, width: usize) -> Line<'static> {
    let fold = if g.features.is_empty() {
        " "
    } else if folded {
        "▸"
    } else {
        "▾"
    };
    let Some(id) = g.id else {
        let sub = counted(g.features.len(), "feature", "features");
        return Line::from(vec![
            Span::styled(format!(" {fold} "), dim()),
            Span::styled("no milestone", dim().add_modifier(Modifier::BOLD)),
            Span::styled(format!("  {sub}"), dim()),
        ]);
    };
    let color = if g.state == "closed" { GREEN } else { YELLOW };
    let sub = format!(
        "{} · {} of {} accepted",
        g.state,
        g.accepted(),
        g.features.len()
    );
    let name_id = names::milestone(id);
    let head = format!(" {fold} ◎ {name_id}  ");
    let room = width.saturating_sub(head.chars().count());
    // The name is kept whole when it fits; the state and count take what is left.
    let name = clip(&g.name, room);
    let used = head.chars().count() + name.chars().count();
    let rest = width.saturating_sub(used + 2);
    Line::from(vec![
        Span::styled(format!(" {fold} "), dim()),
        Span::styled(format!("◎ {name_id}"), Style::default().fg(color)),
        Span::raw("  "),
        Span::styled(name, Style::default().fg(TEXT).add_modifier(Modifier::BOLD)),
        Span::styled(format!("  {}", clip(&sub, rest)), dim()),
    ])
}

/// One story: its level in the build order, `F54.2 slug`, what it needs and its state. `col` is
/// the width of the widest name of the feature.
fn story_line(s: &Story, issue: i32, level: usize, col: usize, width: usize) -> Line<'static> {
    let needs = if s.after.is_empty() {
        "–".to_owned()
    } else {
        s.after.join(" ")
    };
    let name = clip(&names::story(issue, s.n, &s.id), col);
    let head = format!("     {level} {name:<col$}  ");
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
        let stories: usize = app.view.features().map(|e| e.stories.len()).sum();
        let milestones = app
            .view
            .milestones
            .iter()
            .filter(|g| g.id.is_some())
            .count();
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
                        " · {} · {} · {}",
                        counted(milestones, "milestone", "milestones"),
                        counted(app.view.features().count(), "feature", "features"),
                        counted(stories, "story", "stories")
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
                    " no features yet · b42 feature \"text\" adds an idea · n makes a milestone",
                    dim(),
                ),
                None,
            );
        }
        // While a feature is grabbed the milestone `j`/`k` chose is lit, not the cursor.
        let target = app.grab.as_ref().map(|g| g.target);
        // Scroll so that the selection (or the chosen milestone) is on screen.
        let focus = match target {
            Some(t) => rows
                .iter()
                .position(|r| *r == Row::Milestone(t))
                .unwrap_or(app.selected),
            None => app.selected,
        };
        let first = (focus + 1).saturating_sub(body.max(1));
        for (i, row) in rows.iter().enumerate().skip(first).take(body) {
            let line = match *row {
                Row::Milestone(g) => {
                    let milestone = &app.view.milestones[g];
                    milestone_line(milestone, app.is_milestone_folded(milestone), w)
                }
                Row::Feature(g, e) => {
                    let e = &app.view.milestones[g].features[e];
                    feature_line(
                        e,
                        app.is_folded(&e.reference),
                        app.marked.contains(&e.id),
                        w,
                    )
                }
                Row::Story(g, e, s) => {
                    let e = &app.view.milestones[g].features[e];
                    let levels = depths(
                        &e.stories
                            .iter()
                            .map(|s| (s.id.as_str(), s.after.as_slice()))
                            .collect::<Vec<_>>(),
                    );
                    let col = e
                        .stories
                        .iter()
                        .map(|s| names::story(e.issue, s.n, &s.id).chars().count())
                        .max()
                        .unwrap_or(0)
                        .min((w / 3).max(8));
                    story_line(&e.stories[s], e.issue, levels[s] + 1, col, w)
                }
            };
            let lit = match target {
                Some(t) => *row == Row::Milestone(t),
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
            format!("new milestone{with}, name: ")
        } else {
            format!("new milestone{with}, what is true when it is reached: ")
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
        let milestone = &app.view.milestones[g.target];
        let text = format!(
            " move {} to {} {} · enter drops it there",
            g.reference,
            names::milestone(milestone.id.unwrap_or(0)),
            milestone.name
        );
        return Line::styled(clip(&text, w), Style::default().fg(YELLOW));
    }
    match &app.message {
        Some(m) => Line::styled(format!(" {}", clip(m, w.saturating_sub(1))), dim()),
        None if !app.marked.is_empty() => Line::styled(
            clip(
                &format!(
                    " {} marked · n makes a milestone with them",
                    app.marked.len()
                ),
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
        " j/k choose milestone · enter drop · esc cancel"
    } else {
        " j/k · ⏎ fold · space mark · m move · n milestone"
    }
}

/// One frame as plain text, without styling.
pub fn frame_text(app: &PlanApp, width: u16, height: u16) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    Screen(app).render(area, &mut buf);
    buffer_text(&buf, area)
}
