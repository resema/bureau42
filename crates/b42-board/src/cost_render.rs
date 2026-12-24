//! Draws the cost pane (SYS-45): the totals, the plan window with the guard's mark at 85 %,
//! today by step kind, then one row per container (step run), newest first, and under the list
//! the selected run's detail. Colours and layout follow the other board panes.

use crate::cost::{
    BUDGET_USD, CostApp, CostView, KindRow, Outcome, RunRow, USD_PER_PU, budget_pct, fmt_pct,
    fmt_pu, fmt_tokens, fmt_usd, fmt_wall,
};
use crate::prs_render::wrap;
use crate::render::{BLUE, DIM, GREEN, RED, SELECTED, TEXT, YELLOW, buffer_text, clip, put};
use b42_store::usage::{GUARD_SHARE, Source};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Widget,
};

pub struct Screen<'a>(pub &'a CostApp);

/// From this width on the totals are boxes side by side; below it one line each.
const GRID: usize = 72;
/// Rows under the list: the run's title, up to three lines about it, how it ran.
const DETAIL: usize = 5;
/// Below this width the list drops the "% budget" and "wall" columns.
const COMPACT: usize = 90;
/// Width of the kind column, and of all the columns of the kinds table but "what it is".
const KIND_W: usize = 12;
const KIND_FIXED: usize = 1 + KIND_W + 1 + 5 + 8 + 7 + 8 + 9 + 6;
/// The widths of a run row's columns: time, run, step, tokens, pu, $, %, wall, result.
const RUN_COLS: [usize; 9] = [5, 7, 7, 7, 6, 7, 8, 5, 11];

fn dim() -> Style {
    Style::default().fg(DIM)
}

fn fg(c: Color) -> Style {
    Style::default().fg(c)
}

fn bold(c: Color) -> Style {
    Style::default().fg(c).add_modifier(Modifier::BOLD)
}

fn right(s: &str, w: usize) -> String {
    format!("{:>w$}", clip(s, w))
}

fn left(s: &str, w: usize) -> String {
    format!("{:<w$}", clip(s, w))
}

fn outcome_color(o: &Outcome) -> Color {
    match o {
        Outcome::Running => BLUE,
        Outcome::Ok => GREEN,
        Outcome::Failed(_) | Outcome::Lost => RED,
    }
}

/// `(label, value, sub, value colour)` of the four totals.
fn totals(v: &CostView) -> Vec<(String, String, String, Color)> {
    let month_usd = v.month_pu * USD_PER_PU;
    let month_pct = budget_pct(month_usd);
    vec![
        (
            "today".into(),
            format!("{} pu", fmt_pu(v.today_pu)),
            format!("{} · ${USD_PER_PU:.0} per pu", fmt_usd(v.today_pu)),
            TEXT,
        ),
        (
            "since reset".into(),
            format!("{} pu", fmt_pu(v.all_pu)),
            format!("{} runs · {} features", v.all_runs, v.all_features),
            TEXT,
        ),
        (
            "per feature".into(),
            match v.per_feature {
                Some((pu, _)) => format!("{} pu", fmt_pu(pu)),
                None => "–".into(),
            },
            match v.per_feature {
                Some((pu, n)) => format!("to planned, avg of {n} · {}", fmt_usd(pu)),
                None => "no feature planned yet".into(),
            },
            GREEN,
        ),
        (
            "budget this month".into(),
            format!("${month_usd:.2}"),
            format!("of ${BUDGET_USD:.0} · {month_pct:.1} %"),
            if month_pct >= 80.0 { RED } else { YELLOW },
        ),
    ]
}

fn kind_line(k: &KindRow, w: usize) -> Line<'static> {
    let empty = k.count == 0;
    let st = if empty { dim() } else { fg(TEXT) };
    let what_w = w.saturating_sub(KIND_FIXED);
    let cell = |s: String| Span::styled(s, st);
    let (tok, pu, usd, pct) = if empty {
        ("–".into(), "–".into(), "–".into(), "–".into())
    } else {
        (
            fmt_tokens(k.tokens),
            fmt_pu(k.pu),
            fmt_usd(k.pu),
            fmt_pct(k.pu),
        )
    };
    Line::from(vec![
        cell(format!(" {} ", left(&k.kind, KIND_W))),
        Span::styled(format!("{} ", left(&k.what, what_w)), dim()),
        cell(format!("{} ", right(&k.count.to_string(), 5))),
        Span::styled(format!("{} ", right(&tok, 8)), dim()),
        cell(format!("{} ", right(&pu, 7))),
        cell(format!("{} ", right(&usd, 8))),
        Span::styled(right(&pct, 9), dim()),
    ])
}

/// The rows of the kinds table the pane cannot fill yet.
const NOT_RECORDED: [(&str, &str); 3] = [
    ("CI", "GitHub Actions minutes · not recorded yet"),
    (
        "merge queue",
        "daemon code, 0 tokens itself · not recorded yet",
    ),
    ("sessions", "board chat, orchestrator · not recorded yet"),
];

fn unrecorded_line(kind: &str, what: &str, w: usize) -> Line<'static> {
    let what_w = w.saturating_sub(KIND_FIXED);
    Line::from(vec![
        Span::styled(format!(" {} ", left(kind, KIND_W)), dim()),
        Span::styled(format!("{} ", left(what, what_w)), dim()),
        Span::styled(
            format!(
                "{} {} {} {} {}",
                right("–", 5),
                right("–", 8),
                right("–", 7),
                right("–", 8),
                right("–", 9)
            ),
            dim(),
        ),
    ])
}

/// What a run row takes besides the task: the mark, the columns and their gaps.
fn run_fixed(w: usize) -> usize {
    let cols = if w < COMPACT { 7 } else { RUN_COLS.len() };
    1 + RUN_COLS[..cols].iter().map(|c| c + 1).sum::<usize>() + 1
}

fn run_line(r: &RunRow, selected: bool, w: usize) -> Line<'static> {
    let task_w = w.saturating_sub(run_fixed(w));
    let none = || "–".to_owned();
    let tok = r.tokens.map_or_else(none, fmt_tokens);
    let (pu, usd, pct) = match r.pu {
        Some(pu) => (fmt_pu(pu), fmt_usd(pu), fmt_pct(pu)),
        None => (none(), none(), none()),
    };
    let wall = r.wall_s.map_or_else(none, fmt_wall);
    let c = RUN_COLS;
    let mut spans = vec![
        Span::styled(if selected { "▸" } else { " " }, fg(BLUE)),
        Span::styled(format!("{} ", left(&r.time, c[0])), dim()),
        Span::styled(
            format!("{} ", left(&format!("run {}", r.id), c[1])),
            fg(TEXT),
        ),
        Span::styled(format!("{} ", left(&r.step, c[2])), fg(TEXT)),
        Span::styled(format!("{} ", left(&r.task, task_w.max(1))), dim()),
        Span::styled(format!("{} ", right(&tok, c[3])), dim()),
        Span::styled(format!("{} ", right(&pu, c[4])), fg(TEXT)),
        Span::styled(format!("{} ", right(&usd, c[5])), fg(TEXT)),
    ];
    if w >= COMPACT {
        spans.push(Span::styled(format!("{} ", right(&pct, c[6])), dim()));
        spans.push(Span::styled(format!("{} ", right(&wall, c[7])), dim()));
    }
    spans.push(Span::styled(
        left(r.outcome.label(), c[8]),
        fg(outcome_color(&r.outcome)),
    ));
    Line::from(spans)
}

/// The window bar: used share in cells, the guard's mark at 85 %.
fn bar(v: &CostView, width: usize) -> Line<'static> {
    let share = v.window.share();
    let colour = if v.window.held() { RED } else { GREEN };
    let used = (share.clamp(0.0, 1.0) * width as f64).round() as usize;
    let mark = ((GUARD_SHARE * width as f64).round() as usize).min(width.saturating_sub(1));
    let mut spans = vec![Span::raw(" ")];
    spans.extend((0..width).map(|i| {
        if i == mark {
            Span::styled("┃", fg(RED))
        } else if i < used {
            Span::styled("█", fg(colour))
        } else {
            Span::styled("░", fg(Color::Rgb(0x3B, 0x42, 0x61)))
        }
    }));
    Line::from(spans)
}

impl Widget for Screen<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let app = self.0;
        let v = &app.view;
        let w = area.width as usize;
        let h = area.height as usize;
        let mut y: u16 = 0;
        let mut row = |line: Line<'_>, bg: Option<Color>, y: &mut u16| {
            put(buf, area, *y, line, bg);
            *y += 1;
        };

        row(
            Line::from(vec![
                Span::styled(" cost", bold(BLUE)),
                Span::styled(
                    format!(" · {} runs · ${USD_PER_PU:.0} per pu", v.runs.len()),
                    dim(),
                ),
            ]),
            None,
            &mut y,
        );

        // Totals.
        let totals = totals(v);
        if w >= GRID {
            let cw = w / totals.len();
            for part in 0..3 {
                let spans: Vec<Span<'static>> = totals
                    .iter()
                    .map(|(label, value, sub, colour)| {
                        let (text, st) = match part {
                            0 => (label.clone(), dim()),
                            1 => (value.clone(), bold(*colour)),
                            _ => (sub.clone(), dim()),
                        };
                        Span::styled(format!(" {}", left(&text, cw - 1)), st)
                    })
                    .collect();
                row(Line::from(spans), None, &mut y);
            }
        } else {
            for (label, value, sub, colour) in &totals {
                row(
                    Line::from(vec![
                        Span::styled(format!(" {} ", left(label, 18)), dim()),
                        Span::styled(format!("{value} "), bold(*colour)),
                        Span::styled(clip(sub, w.saturating_sub(24)), dim()),
                    ]),
                    None,
                    &mut y,
                );
            }
        }
        y += 1;

        // The plan window.
        let win = &v.window;
        let colour = if win.held() { RED } else { GREEN };
        let used = format!(
            "{:.0} % used ({}){}",
            win.share() * 100.0,
            win.source.label(),
            win.frees_at
                .as_deref()
                .map(|t| format!(" · frees {t}"))
                .unwrap_or_default()
        );
        let title = " plan window · 5 h";
        let gap = w.saturating_sub(title.chars().count() + used.chars().count() + 1);
        row(
            Line::from(vec![
                Span::styled(title, fg(TEXT)),
                Span::raw(" ".repeat(gap)),
                Span::styled(used, fg(colour)),
            ]),
            None,
            &mut y,
        );
        row(bar(v, w.saturating_sub(2)), None, &mut y);
        row(
            if win.held() {
                Line::from(vec![
                    Span::styled(" new runs wait (SYS-38)", bold(RED)),
                    Span::styled(
                        win.frees_at
                            .as_deref()
                            .map(|t| format!(" · the window frees at {t}"))
                            .unwrap_or_default(),
                        dim(),
                    ),
                ])
            } else {
                let basis = match win.source {
                    Source::Claude => "Claude Code's rate limits".to_owned(),
                    Source::Estimate => format!("window {:.1} pu, ASSUMPTION", win.window_pu),
                };
                Line::styled(
                    clip(
                        &format!(
                            " new runs wait at {:.0} % (red mark) · {basis}",
                            GUARD_SHARE * 100.0
                        ),
                        w,
                    ),
                    dim(),
                )
            },
            None,
            &mut y,
        );
        if let Some(seven) = &win.seven_day {
            row(
                Line::styled(
                    clip(
                        &format!(
                            " 7 days {:.0} % used · frees {} · no guard on it",
                            seven.pct, seven.frees_at
                        ),
                        w,
                    ),
                    dim(),
                ),
                None,
                &mut y,
            );
        }
        y += 1;

        // Today by kind.
        row(Line::styled(" today by kind", bold(BLUE)), None, &mut y);
        row(
            Line::styled(
                format!(
                    " {} {} {} {} {} {} {}",
                    left("kind", KIND_W),
                    left("what it is", w.saturating_sub(KIND_FIXED)),
                    right("count", 5),
                    right("tokens", 8),
                    right("pu", 7),
                    right("$", 8),
                    right("% budget", 9)
                ),
                dim(),
            ),
            None,
            &mut y,
        );
        for k in &v.kinds {
            row(kind_line(k, w), None, &mut y);
        }
        for (kind, what) in NOT_RECORDED {
            row(unrecorded_line(kind, what, w), None, &mut y);
        }
        y += 1;

        // Containers.
        row(
            Line::styled(" containers · newest first", bold(BLUE)),
            None,
            &mut y,
        );
        let c = RUN_COLS;
        let extra = if w >= COMPACT {
            format!("{} {} ", right("% budget", c[6]), right("wall", c[7]))
        } else {
            String::new()
        };
        row(
            Line::styled(
                format!(
                    " {} {} {} {} {} {} {} {}{}",
                    left("time", c[0]),
                    left("run", c[1]),
                    left("step", c[2]),
                    left("task", w.saturating_sub(run_fixed(w)).max(1)),
                    right("tokens", c[3]),
                    right("pu", c[4]),
                    right("$", c[5]),
                    extra,
                    left("result", c[8])
                ),
                dim(),
            ),
            None,
            &mut y,
        );
        let top_rows = y as usize;
        let room = h.saturating_sub(top_rows + DETAIL + 1).max(1);
        if v.runs.is_empty() {
            row(Line::styled(" no step run yet", dim()), None, &mut y);
        }
        let top = app.selected.saturating_sub(room - 1);
        for (i, r) in v.runs.iter().enumerate().skip(top).take(room) {
            let sel = i == app.selected;
            row(run_line(r, sel, w), sel.then_some(SELECTED), &mut y);
        }

        // The selected run.
        if let Some(r) = app.current() {
            let at = y;
            put(
                buf,
                area,
                at,
                Line::styled(
                    clip(&format!(" run {} · {} · {}", r.id, r.step, r.task), w),
                    bold(TEXT),
                ),
                None,
            );
            let about: Vec<String> = if !r.handoff.trim().is_empty() {
                wrap(r.handoff.trim_end(), w.saturating_sub(2))
            } else {
                match &r.outcome {
                    Outcome::Failed(why) => vec![format!("failed: {why}")],
                    Outcome::Lost => vec![
                        "The container was gone when b42d restarted; marked lost (ADR-0010)."
                            .into(),
                    ],
                    Outcome::Running => {
                        vec!["Running; tokens and pu are written when it ends.".into()]
                    }
                    Outcome::Ok => vec!["(no handoff stored for this step)".into()],
                }
            };
            let lines = DETAIL - 2;
            let start = app.scroll.min(about.len().saturating_sub(lines));
            for (k, l) in about.iter().skip(start).take(lines).enumerate() {
                put(
                    buf,
                    area,
                    at + 1 + k as u16,
                    Line::styled(clip(&format!(" {l}"), w), fg(Color::Rgb(0xA9, 0xB1, 0xD6))),
                    None,
                );
            }
            let how = format!(
                " {} · {}",
                r.model.as_deref().unwrap_or("no model recorded"),
                if r.has_transcript {
                    format!("transcript runs/{}", r.id)
                } else {
                    "no transcript".to_owned()
                }
            );
            put(
                buf,
                area,
                at + (DETAIL - 1) as u16,
                Line::styled(clip(&how, w), dim()),
                None,
            );
        }
        if h >= 2 {
            let more = app
                .message
                .clone()
                .unwrap_or_else(|| "j/k select run · pgup/pgdn handoff · q quit".to_owned());
            put(
                buf,
                area,
                (h - 1) as u16,
                Line::styled(clip(&format!(" {more}"), w), dim()),
                None,
            );
        }
    }
}

/// One frame as plain text, without styling.
pub fn frame_text(app: &CostApp, width: u16, height: u16) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    Screen(app).render(area, &mut buf);
    buffer_text(&buf, area)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cost::CostView;
    use crate::demo;
    use crate::model::Key;
    use b42_store::usage::{PlanWindow, Source};

    fn cell_fg(app: &CostApp, w: u16, h: u16, needle: &str) -> Color {
        let area = Rect::new(0, 0, w, h);
        let mut buf = Buffer::empty(area);
        Screen(app).render(area, &mut buf);
        let text = buffer_text(&buf, area);
        let y = text.lines().position(|l| l.contains(needle)).unwrap() as u16;
        let x = text.lines().nth(y as usize).unwrap().find(needle).unwrap();
        let x = text.lines().nth(y as usize).unwrap()[..x].chars().count() as u16;
        buf[(x, y)].fg
    }

    #[test]
    fn sys45_a_wide_pane_shows_totals_window_kinds_and_containers() {
        let app = CostApp::new(demo::cost());
        let text = frame_text(&app, 120, 44);
        for want in [
            "cost · 9 runs · $4 per pu",
            "0.950 pu",
            "$3.80 · $4 per pu",
            "46 runs · 9 features",
            "to planned, avg of 4 · $0.84",
            "$41.20",
            "of $200 · 20.6 %",
            "plan window · 5 h",
            "38 % used (estimate) · frees 16:00",
            "new runs wait at 85 % (red mark)",
            "today by kind",
            "shape        intent, StR, SYS, acceptance demo",
            "0.450    $1.80    0.90 %",
            "rebase       merges main into a design PR",
            "CI           GitHub Actions minutes · not recorded yet",
            "merge queue  daemon code, 0 tokens itself · not recorded yet",
            "sessions     board chat, orchestrator · not recorded yet",
            "containers · newest first",
            "12:41 run 35  cut     demo#30 percent discount line",
            "1.4k  0.073   $0.29   0.15 %  2:23 ok",
            "lost",
            "agent-error",
            "j/k select run · pgup/pgdn handoff · q quit",
        ] {
            assert!(text.contains(want), "{want}\n{text}");
        }
        assert!(!text.contains("(SYS-38)"), "{text}");
    }

    #[test]
    fn sys45_the_selected_run_shows_its_handoff_model_and_transcript() {
        let mut app = CostApp::new(demo::cost());
        app.key(Key::Down);
        let text = frame_text(&app, 120, 44);
        assert!(text.contains("▸12:41 run 35"), "{text}");
        assert!(
            text.contains("run 35 · cut · demo#30 percent discount line"),
            "{text}"
        );
        assert!(
            text.contains("## State") && text.contains("Cut wrote"),
            "{text}"
        );
        assert!(
            text.contains("claude-sonnet-5-5 · transcript runs/35"),
            "{text}"
        );
        // A run without a handoff says why it has none, a lost one has no transcript.
        app.key(Key::Down);
        assert!(frame_text(&app, 120, 44).contains("(no handoff stored for this step)"));
        for _ in 0..5 {
            app.key(Key::Down);
        }
        let text = frame_text(&app, 120, 44);
        assert!(text.contains("marked lost (ADR-0010)"), "{text}");
        assert!(text.contains("no model recorded · no transcript"), "{text}");
    }

    #[test]
    fn sys45_a_held_window_says_new_runs_wait_in_red_with_the_free_time() {
        let mut v = demo::cost();
        v.window = PlanWindow::estimate(2.3, 2.5, Some("16:00".into()));
        let app = CostApp::new(v);
        let text = frame_text(&app, 120, 44);
        assert!(
            text.contains("new runs wait (SYS-38) · the window frees at 16:00"),
            "{text}"
        );
        assert!(
            text.contains("92 % used (estimate) · frees 16:00"),
            "{text}"
        );
        assert!(!text.contains("(red mark)"), "{text}");
        assert_eq!(cell_fg(&app, 120, 44, "new runs wait (SYS-38)"), RED);
        // The mark of the guard stands at 85 % of the bar.
        let bar = text.lines().nth(6).unwrap();
        assert_eq!(bar.chars().position(|c| c == '┃'), Some(101), "{bar}");
    }

    #[test]
    fn sys45_the_kinds_that_did_not_run_today_are_dim_and_the_ones_that_did_are_not() {
        let app = CostApp::new(demo::cost());
        assert_eq!(cell_fg(&app, 120, 44, "rebase"), DIM);
        assert_eq!(cell_fg(&app, 120, 44, "CI  "), DIM);
        assert_eq!(cell_fg(&app, 120, 44, "shape  "), TEXT);
    }

    #[test]
    fn sys45_a_narrow_pane_keeps_to_its_width_and_drops_the_last_columns() {
        let app = CostApp::new(demo::cost());
        let text = frame_text(&app, 70, 40);
        assert_eq!(text.lines().count(), 40);
        for l in text.lines() {
            assert!(l.chars().count() <= 70, "{l:?}");
        }
        assert!(text.contains("budget this month"), "{text}");
        assert!(!text.contains("wall"), "{text}");
        assert!(text.contains("run 35"), "{text}");
    }

    #[test]
    fn sys45_a_long_list_scrolls_to_the_selection_and_an_empty_one_says_so() {
        let mut v = demo::cost();
        let first = v.runs[0].clone();
        v.runs = (0..60)
            .map(|i| {
                let mut r = first.clone();
                r.id = 1000 + i;
                r
            })
            .collect();
        let mut app = CostApp::new(v);
        for _ in 0..59 {
            app.key(Key::Down);
        }
        let text = frame_text(&app, 120, 44);
        assert!(text.contains("run 1059"), "{text}");
        assert!(!text.contains("run 1000"), "{text}");
        let empty = frame_text(&CostApp::new(CostView::default()), 100, 40);
        assert!(
            empty.contains("0 runs") && empty.contains("no step run yet"),
            "{empty}"
        );
        assert!(empty.contains("no feature planned yet"), "{empty}");
    }

    #[test]
    fn real_usage_the_pane_names_claude_as_source_and_shows_the_seven_day_window() {
        use b42_store::usage::Limit;
        let mut v = demo::cost();
        let mut w = PlanWindow::estimate(0.95, 2.5, Some("16:00".into()));
        w.source = Source::Claude;
        w.claude_pct = Some(42.0);
        w.seven_day = Some(Limit {
            pct: 11.0,
            frees_at: "Mon 09:00".into(),
        });
        v.window = w;
        let text = frame_text(&CostApp::new(v), 120, 44);
        assert!(text.contains("42 % used (claude) · frees 16:00"), "{text}");
        assert!(text.contains("Claude Code's rate limits"), "{text}");
        assert!(
            text.contains("7 days 11 % used · frees Mon 09:00 · no guard on it"),
            "{text}"
        );
        assert!(!text.contains("ASSUMPTION"), "{text}");
    }

    #[test]
    fn real_usage_the_pane_marks_the_estimate_as_an_assumption_without_a_seven_day_row() {
        let text = frame_text(&CostApp::new(demo::cost()), 120, 44);
        assert!(text.contains("(estimate)"), "{text}");
        assert!(text.contains("ASSUMPTION"), "{text}");
        assert!(!text.contains("7 days"), "{text}");
    }
}
