//! Draws the cost pane (SYS-45): the totals, the plan window with the guard's mark at the limit,
//! today by step kind, then one row per container (step run), newest first, and under the list
//! the selected run's detail. Colours and layout follow the other board panes and the
//! drawing of the data tab (`docs/design/prototypes/board/data-tab.png`).

use crate::cost::{
    BUDGET_USD, CostApp, CostView, ExtraKind, KindRow, Outcome, RunRow, USD_PER_PU, budget_pct,
    fmt_pct, fmt_pu, fmt_pu2, fmt_tokens, fmt_usd, fmt_wall,
};
use crate::prs_render::wrap;
use crate::render::{
    BLUE, DIM, GREEN, RED, SELECTED, TEXT, YELLOW, buffer_text, clip, counted, put,
};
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
/// Rows of text under a total's value.
const SUB_ROWS: usize = 3;
/// Rows under the list: the run's title, up to three lines about it, how it ran.
const DETAIL: usize = 5;
/// Below this width the list drops the "% budget" and "wall" columns.
const COMPACT: usize = 90;
/// Width of the plan window's bar, in cells.
const BAR_W: usize = 40;
/// Width of the kind column, and of the columns of the kinds table but "what it is".
const KIND_W: usize = 17;
/// Width of the "tokens / min" column.
const USE_W: usize = 12;
const KIND_FIXED: usize = KIND_W + 1 + 1 + 5 + 1 + USE_W + 1 + 7 + 1 + 8 + 1 + 9;
/// The widths of a run row's columns: time, run, step, tokens, pu, $, %, wall, result.
const RUN_COLS: [usize; 9] = [6, 7, 8, 7, 6, 7, 9, 6, 10];
/// Width of the CLI column, drawn after the step when the runs name their CLI (#190).
const CLI_W: usize = 6;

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

/// `(label, value, sub, value colour)` of the totals: today, since reset, CI today when it is
/// known, per feature, budget this month.
fn totals(v: &CostView) -> Vec<(String, String, String, Color)> {
    let month_usd = v.month_pu * USD_PER_PU;
    let month_pct = budget_pct(month_usd);
    let steps_pu: f64 = v.kinds.iter().map(|k| k.pu).sum();
    let today_sub = match v.extra_kinds.iter().find(|k| k.kind == "sessions") {
        Some(s) => format!(
            "steps {} · sessions {}{}",
            fmt_pu2(steps_pu),
            fmt_pu2(s.pu),
            if s.sample { " (sample)" } else { "" }
        ),
        None => format!("{} · ${USD_PER_PU:.0} per pu", fmt_usd(v.today_pu)),
    };
    let mut out = vec![
        (
            "today".into(),
            format!("{} pu", fmt_pu2(v.today_pu)),
            today_sub,
            TEXT,
        ),
        (
            "since reset".into(),
            format!("{} pu", fmt_pu2(v.all_pu)),
            format!(
                "{} · {}",
                counted(v.all_runs, "run", "runs"),
                counted(v.all_features, "feature", "features")
            ),
            TEXT,
        ),
    ];
    if let Some(ci) = &v.ci {
        out.push((
            "CI today".into(),
            format!("{} min", ci.minutes),
            format!(
                "of {} free a month{}",
                ci.free_per_month,
                if ci.sample { " (sample)" } else { "" }
            ),
            BLUE,
        ));
    }
    out.push((
        "per feature".into(),
        match v.per_feature {
            Some((pu, _)) => format!("{} pu", fmt_pu2(pu)),
            None => "–".into(),
        },
        match v.per_feature {
            Some((pu, n)) => format!("idea to planned, avg of {n} · {}", fmt_usd(pu)),
            None => "no feature planned yet".into(),
        },
        GREEN,
    ));
    out.push((
        "budget this month".into(),
        format!("${month_usd:.2}"),
        format!(
            "of ${BUDGET_USD:.0} · {month_pct:.1} % · today {} · ${USD_PER_PU:.0} per pu",
            fmt_usd(v.today_pu)
        ),
        if month_pct >= 80.0 { RED } else { YELLOW },
    ));
    out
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
            format!("{} tok", fmt_tokens(k.tokens)),
            fmt_pu(k.pu),
            fmt_usd(k.pu),
            fmt_pct(k.pu),
        )
    };
    Line::from(vec![
        cell(format!("{} ", left(&k.kind, KIND_W))),
        Span::styled(format!("{} ", left(&k.what, what_w)), dim()),
        cell(format!("{} ", right(&k.count.to_string(), 5))),
        Span::styled(format!("{} ", right(&tok, USE_W)), dim()),
        cell(format!("{} ", right(&pu, 7))),
        cell(format!("{} ", right(&usd, 8))),
        Span::styled(right(&pct, 9), dim()),
    ])
}

/// The rows of the kinds table the pane cannot fill unless the data has them.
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
        Span::styled(format!("{} ", left(kind, KIND_W)), dim()),
        Span::styled(format!("{} ", left(what, what_w)), dim()),
        Span::styled(
            format!(
                "{} {} {} {} {}",
                right("–", 5),
                right("–", USE_W),
                right("–", 7),
                right("–", 8),
                right("–", 9)
            ),
            dim(),
        ),
    ])
}

/// A row of CI, the merge queue or sessions whose figures the data has.
fn extra_line(k: &ExtraKind, w: usize) -> Line<'static> {
    let what_w = w.saturating_sub(KIND_FIXED);
    let colour = match k.kind.as_str() {
        "CI" => BLUE,
        "merge queue" => GREEN,
        _ => YELLOW,
    };
    let pu = if k.pu == 0.0 {
        "0".to_owned()
    } else {
        fmt_pu(k.pu)
    };
    Line::from(vec![
        Span::styled(format!("{} ", left(&k.kind, KIND_W)), fg(colour)),
        Span::styled(format!("{} ", left(&k.what, what_w)), fg(TEXT)),
        Span::styled(format!("{} ", right(&k.count.to_string(), 5)), fg(TEXT)),
        Span::styled(format!("{} ", right(&k.usage, USE_W)), dim()),
        Span::styled(format!("{} ", right(&pu, 7)), fg(colour)),
        Span::styled(format!("{} ", right(&fmt_usd(k.pu), 8)), fg(TEXT)),
        Span::styled(right(&fmt_pct(k.pu), 9), dim()),
    ])
}

/// Width of the `$` column: one wider with the CLI, for a Codex run's `~$100.00`.
fn usd_w(cli: bool) -> usize {
    RUN_COLS[5] + usize::from(cli)
}

/// What a run row takes besides the task: the mark, the columns and their gaps.
fn run_fixed(w: usize, cli: bool) -> usize {
    let cols = if w < COMPACT { 7 } else { RUN_COLS.len() };
    let cli_cols = if cli { CLI_W + 1 + 1 } else { 0 };
    1 + RUN_COLS[..cols].iter().map(|c| c + 1).sum::<usize>() + 1 + cli_cols
}

/// How the run ended, as words; a long one goes on a second line.
fn result_words(r: &RunRow) -> Vec<String> {
    wrap(&r.outcome.label().replace('-', " "), RUN_COLS[8])
}

/// The row of a run, and the lines under it that the long result needs.
fn run_lines(r: &RunRow, selected: bool, w: usize, cli: bool) -> Vec<Line<'static>> {
    let task_w = w.saturating_sub(run_fixed(w, cli));
    let none = || "–".to_owned();
    let tok = r.tokens.map_or_else(none, fmt_tokens);
    let (pu, mut usd, pct) = match r.pu {
        Some(pu) => (fmt_pu(pu), fmt_usd(pu), fmt_pct(pu)),
        None => (none(), none(), none()),
    };
    // A Codex run's own dollars: no pu, no share of the $200 budget.
    if let Some(cost) = r.cost_usd {
        let about = if r.cost_estimated { "~" } else { "" };
        usd = format!("{about}${cost:.2}");
    }
    let wall = r.wall_s.map_or_else(none, fmt_wall);
    let c = RUN_COLS;
    let words = result_words(r);
    let mut spans = vec![
        Span::styled(if selected { "▸" } else { " " }, fg(BLUE)),
        Span::styled(format!("{} ", left(&r.time, c[0])), dim()),
        Span::styled(
            format!("{} ", left(&format!("run {}", r.id), c[1])),
            fg(TEXT),
        ),
        Span::styled(format!("{} ", left(&r.step, c[2])), fg(TEXT)),
    ];
    if cli {
        let name = r.cli.as_deref().unwrap_or_default();
        spans.push(Span::styled(format!("{} ", left(name, CLI_W)), fg(TEXT)));
    }
    spans.extend([
        Span::styled(format!("{} ", left(&r.task, task_w.max(1))), dim()),
        Span::styled(format!("{} ", right(&tok, c[3])), dim()),
        Span::styled(format!("{} ", right(&pu, c[4])), fg(TEXT)),
        Span::styled(format!("{} ", right(&usd, usd_w(cli))), fg(TEXT)),
    ]);
    if w >= COMPACT {
        spans.push(Span::styled(format!("{} ", right(&pct, c[6])), dim()));
        spans.push(Span::styled(format!("{} ", right(&wall, c[7])), dim()));
    }
    let indent: usize = spans.iter().map(|s| s.content.chars().count()).sum();
    let colour = fg(outcome_color(&r.outcome));
    let mut lines = vec![];
    for (i, word) in words.iter().enumerate() {
        if i == 0 {
            spans.push(Span::styled(left(word, c[8]), colour));
            lines.push(Line::from(std::mem::take(&mut spans)));
        } else {
            lines.push(Line::from(vec![
                Span::raw(" ".repeat(indent)),
                Span::styled(left(word, c[8]), colour),
            ]));
        }
    }
    lines
}

/// The window bar: used share in cells, the guard's mark at the limit.
fn bar(v: &CostView, width: usize) -> Line<'static> {
    let share = v.window.claude_pct.map_or(0.0, |pct| pct / 100.0);
    let held = v.window.five_hour_full() || v.window.usage_limit.is_some();
    let colour = if held { RED } else { GREEN };
    let used = (share.clamp(0.0, 1.0) * width as f64).round() as usize;
    let mark = ((v.window.limit * width as f64).round() as usize).min(width.saturating_sub(1));
    Line::from(
        (0..width)
            .map(|i| {
                if i == mark {
                    Span::styled("┃", fg(RED))
                } else if i < used {
                    Span::styled("█", fg(colour))
                } else {
                    Span::styled("█", fg(Color::Rgb(0x24, 0x28, 0x3B)))
                }
            })
            .collect::<Vec<_>>(),
    )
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

        // Totals.
        let totals = totals(v);
        if w >= GRID {
            let cw = w.div_ceil(totals.len());
            let subs: Vec<Vec<String>> = totals
                .iter()
                .map(|t| wrap(&t.2, cw - 1).into_iter().take(SUB_ROWS).collect())
                .collect();
            for part in 0..2 + SUB_ROWS {
                let spans: Vec<Span<'static>> = totals
                    .iter()
                    .zip(&subs)
                    .map(|((label, value, _, colour), sub)| {
                        let (text, st) = match part {
                            0 => (label.clone(), dim()),
                            1 => (value.clone(), bold(*colour)),
                            n => (sub.get(n - 2).cloned().unwrap_or_default(), dim()),
                        };
                        Span::styled(format!("{} ", left(&text, cw - 1)), st)
                    })
                    .collect();
                row(Line::from(spans), None, &mut y);
            }
        } else {
            for (label, value, sub, colour) in &totals {
                row(
                    Line::from(vec![
                        Span::styled(format!("{} ", left(label, 18)), dim()),
                        Span::styled(format!("{value} "), bold(*colour)),
                        Span::styled(clip(sub, w.saturating_sub(23)), dim()),
                    ]),
                    None,
                    &mut y,
                );
            }
        }
        y += 1;

        // The plan window.
        let win = &v.window;
        let known = win.claude_pct.is_some();
        let week = win.week_hold();
        let colour = if win.five_hour_full() || win.usage_limit.is_some() {
            RED
        } else if !known {
            YELLOW
        } else {
            GREEN
        };
        let used = match win.claude_pct {
            Some(pct) => format!(
                "{pct:.0}% used{}",
                win.five_hour_frees_at
                    .as_deref()
                    .map(|t| format!(" · resets {t}"))
                    .unwrap_or_default()
            ),
            None => "not read".to_owned(),
        };
        let title = "plan window · 5 h";
        let gap = w.saturating_sub(title.chars().count() + used.chars().count());
        row(
            Line::from(vec![
                Span::styled(title, fg(TEXT)),
                Span::raw(" ".repeat(gap)),
                Span::styled(used, fg(colour)),
            ]),
            None,
            &mut y,
        );
        row(bar(v, BAR_W.min(w)), None, &mut y);
        if let Some(hold) = &win.usage_limit {
            for l in wrap(&format!("new runs wait (SYS-38): {hold}"), w) {
                row(Line::styled(l, bold(RED)), None, &mut y);
            }
        }
        if let Some(week) = &week {
            let note = format!("new runs wait (SYS-38): {week} · free {}", week.frees_at);
            for l in wrap(&note, w) {
                row(Line::styled(l, bold(RED)), None, &mut y);
            }
        }
        if let (false, Some(why)) = (known, &win.unread) {
            let note = format!("new runs wait (SYS-38) · the usage cannot be read: {why}");
            for l in wrap(&note, w) {
                row(Line::styled(l, bold(RED)), None, &mut y);
            }
        } else if win.usage_limit.is_some() || week.is_some() {
            // Said above: none of the notes below holds while one of these does.
        } else if !known {
            let note = "No current reading of the plan usage; it is read before the next run.";
            for l in wrap(note, w) {
                row(Line::styled(l, dim()), None, &mut y);
            }
        } else if win.held() {
            row(
                Line::from(vec![
                    Span::styled("new runs wait (SYS-38)", bold(RED)),
                    Span::styled(
                        win.frees_at
                            .as_deref()
                            .map(|t| format!(" · the window frees at {t}"))
                            .unwrap_or_default(),
                        dim(),
                    ),
                ]),
                None,
                &mut y,
            );
        } else {
            let note = format!(
                "New runs wait above {:.0} % (red mark) and start again after the reset. \
                 The share is read from Claude Code's rate limits.",
                win.limit * 100.0
            );
            for l in wrap(&note, w) {
                row(Line::styled(l, dim()), None, &mut y);
            }
        }
        if let Some(seven) = &win.seven_day {
            row(
                Line::styled(
                    clip(
                        &format!(
                            "7 days {:.0} % used · frees {} · runs wait at {:.0} %",
                            seven.pct,
                            seven.frees_at,
                            win.limit * 100.0
                        ),
                        w,
                    ),
                    if week.is_some() { fg(RED) } else { dim() },
                ),
                None,
                &mut y,
            );
        }
        if let Some(codex) = &v.codex {
            let st = if codex.full() { bold(RED) } else { fg(TEXT) };
            for l in wrap(&codex.text(), w) {
                row(Line::styled(l, st), None, &mut y);
            }
        }
        y += 1;

        // Today by kind.
        row(Line::styled("today by kind", bold(BLUE)), None, &mut y);
        row(
            Line::styled(
                format!(
                    "{} {} {} {} {} {} {}",
                    left("kind", KIND_W),
                    left("what it is", w.saturating_sub(KIND_FIXED)),
                    right("count", 5),
                    right("tokens / min", USE_W),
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
            let line = match v.extra_kinds.iter().find(|k| k.kind == kind) {
                Some(k) => extra_line(k, w),
                None => unrecorded_line(kind, what, w),
            };
            row(line, None, &mut y);
        }
        y += 1;

        // Containers.
        row(
            Line::styled("containers · newest first", bold(BLUE)),
            None,
            &mut y,
        );
        let c = RUN_COLS;
        let cli = v.runs.iter().any(|r| r.cli.is_some());
        let cli_head = if cli {
            format!("{} ", left("cli", CLI_W))
        } else {
            String::new()
        };
        let extra = if w >= COMPACT {
            format!("{} {} ", right("% budget", c[6]), right("wall", c[7]))
        } else {
            String::new()
        };
        row(
            Line::styled(
                format!(
                    " {} {} {} {}{} {} {} {} {}{}",
                    left("time", c[0]),
                    left("run", c[1]),
                    left("step", c[2]),
                    cli_head,
                    left("task", w.saturating_sub(run_fixed(w, cli)).max(1)),
                    right("tokens", c[3]),
                    right("pu", c[4]),
                    right("$", usd_w(cli)),
                    extra,
                    left("result", c[8])
                ),
                dim(),
            ),
            None,
            &mut y,
        );
        let top_rows = y as usize;
        // The list ends above a blank row and the selected run's detail.
        let list_end = h.saturating_sub(DETAIL + 2);
        let room = list_end.saturating_sub(top_rows).max(1);
        if v.runs.is_empty() {
            row(Line::styled(" no step run yet", dim()), None, &mut y);
        }
        let top = app.selected.saturating_sub(room - 1);
        for (i, r) in v.runs.iter().enumerate().skip(top).take(room) {
            let sel = i == app.selected;
            for (k, line) in run_lines(r, sel, w, cli).into_iter().enumerate() {
                if (y as usize) < list_end.max(top_rows + 1) {
                    row(line, (sel && k == 0).then_some(SELECTED), &mut y);
                }
            }
        }

        // The selected run.
        if let Some(r) = app.current() {
            let at = y + 1;
            put(
                buf,
                area,
                at,
                Line::styled(
                    clip(&format!("run {} · {} · {}", r.id, r.step, r.task), w),
                    bold(TEXT),
                ),
                None,
            );
            let about: Vec<String> = if !r.handoff.trim().is_empty() {
                wrap(r.handoff.trim_end(), w)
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
            let mut shown = 0u16;
            for (k, l) in about.iter().skip(start).take(lines).enumerate() {
                put(
                    buf,
                    area,
                    at + 1 + k as u16,
                    Line::styled(clip(l, w), fg(Color::Rgb(0xA9, 0xB1, 0xD6))),
                    None,
                );
                shown += 1;
            }
            let how = format!(
                "{} · {}",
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
                at + 1 + shown,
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
                Line::styled(clip(&more, w), dim()),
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
    use b42_store::usage::PlanWindow;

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
            "0.95 pu",
            "steps 0.54 · sessions",
            "15 runs · 4 features",
            "27 min",
            "of 2000 free a month",
            "idea to planned, avg",
            "4 · $0.84",
            "$41.20",
            "of $200 · 20.6 % ·",
            "today $3.80 · $4 per",
            "plan window · 5 h",
            "38% used · resets 16:00",
            "New runs wait above 85 % (red mark)",
            "read from Claude Code's rate limits",
            "today by kind",
            "shape             intent, StR, SYS, acceptance demo",
            "0.254    $1.02    0.51 %",
            "rebase            merges main into a design PR",
            "fix · reproduce   bug lane",
            "CI                GitHub Actions minutes, all PRs (sample)",
            "merge queue       daemon code; its CI reruns are in CI",
            "sessions          board chat and orchestrator (sample)",
            "containers · newest first",
            "12:41  run 35  cut      F30 percent discount line: cut",
            "1.4k  0.073   $0.29    0.15 %   2:23 ok",
            "lost",
            "agent",
            "j/k select run · pgup/pgdn handoff · q quit",
        ] {
            assert!(text.contains(want), "{want}\n{text}");
        }
        assert!(!text.contains("(SYS-38)"), "{text}");
    }

    #[test]
    fn sys45_the_selected_run_shows_its_handoff_model_and_transcript() {
        let mut app = CostApp::new(demo::cost());
        let text = frame_text(&app, 120, 44);
        assert!(text.contains("▸12:41  run 35"), "{text}");
        assert!(
            text.contains("run 35 · cut · F30 percent discount line: cut"),
            "{text}"
        );
        assert!(
            text.contains("Cut wrote docs/features/30/stories.toml: 2 stories."),
            "{text}"
        );
        assert!(
            text.contains("Sonnet · medium · transcript runs/35"),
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
        v.window = PlanWindow::read(2.3, 2.5, 92.0, Some("16:00".into()));
        let app = CostApp::new(v);
        let text = frame_text(&app, 120, 44);
        assert!(
            text.contains("new runs wait (SYS-38) · the window frees at 16:00"),
            "{text}"
        );
        assert!(text.contains("92% used · resets 16:00"), "{text}");
        assert!(!text.contains("(red mark)"), "{text}");
        assert_eq!(cell_fg(&app, 120, 44, "new runs wait (SYS-38)"), RED);
        // The mark of the guard stands at 85 % of the bar.
        let bar = text.lines().nth(7).unwrap();
        assert_eq!(bar.chars().position(|c| c == '┃'), Some(34), "{bar}");
    }

    #[test]
    fn sys45_the_kinds_that_did_not_run_today_are_dim_and_the_ones_that_did_are_not() {
        let app = CostApp::new(demo::cost());
        assert_eq!(cell_fg(&app, 120, 44, "rebase"), DIM);
        assert_eq!(cell_fg(&app, 120, 44, "check"), DIM);
        assert_eq!(cell_fg(&app, 120, 44, "CI  "), BLUE);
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
        let mut w = PlanWindow::read(0.95, 2.5, 42.0, Some("16:00".into()));
        w.seven_day = Some(Limit {
            pct: 11.0,
            frees_at: "Mon 09:00".into(),
        });
        v.window = w;
        let text = frame_text(&CostApp::new(v), 120, 44);
        assert!(text.contains("42% used · resets 16:00"), "{text}");
        assert!(
            text.contains("read from Claude Code's rate limits"),
            "{text}"
        );
        assert!(
            text.contains("7 days 11 % used · frees Mon 09:00 · runs wait at 85 %"),
            "{text}"
        );
    }

    #[test]
    fn sys38_the_pane_without_a_reading_shows_no_share_and_says_why() {
        let mut v = demo::cost();
        v.window = PlanWindow::unread(2.3, 2.5);
        v.window.unread = Some("cannot run `claude`".into());
        let text = frame_text(&CostApp::new(v), 120, 44);
        assert!(text.contains("not read"), "{text}");
        assert!(
            text.contains("the usage cannot be read: cannot run `claude`"),
            "{text}"
        );
        assert!(!text.contains("% used"), "{text}");
        assert!(!text.contains("7 days"), "{text}");
    }
}
