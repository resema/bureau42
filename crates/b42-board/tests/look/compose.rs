//! A tab on the dummy's grid: tab bar, rail, pane frames and the content of our own panes,
//! drawn with `--demo` data into the rectangles herdr's splits give them. The panes and
//! rectangles come from `b42_herdr::layout` (the tree `b42 up` builds), so a pane added there
//! is framed here without an edit. Test support, not product code.

use b42_board::selected_render;
use b42_board::{
    cost::CostApp,
    cost_render,
    dbpane::DbApp,
    dbpane_render, demo,
    feature::{FeatureApp, Mode},
    feature_render,
    inbox::InboxPane,
    model::App,
    plan::PlanApp,
    plan_render,
    prs::PrsApp,
    prs_render, render, steps_render,
    tui::Pane,
};
use b42_herdr::layout::{Area, Leaf, TabLayout, place};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    widgets::Widget,
};

const BG: Color = Color::Rgb(0x1A, 0x1B, 0x26);
const RAIL_BG: Color = Color::Rgb(0x16, 0x16, 0x1E);
const BORDER: Color = Color::Rgb(55, 62, 91);
const BORDER_FOCUS: Color = Color::Rgb(0x7A, 0xA2, 0xF7);
const TAB_FILL: Color = Color::Rgb(0x7A, 0xA2, 0xF7);

/// Grid of the dummy's terminal. Measured on <tab>-tab.png (2840x1880, the 2x export): the
/// window title bar is 60 px; JetBrains Mono 13px advances 7.8 px (15.6 at 2x), so
/// 2840/15.6 = 182 columns; the line height is 18 px (36 at 2x), (1880-60)/36 = 50.6 rows,
/// the last one cut off by the image. ASSUMPTION: the dummy is HTML, so its panes sit a few px
/// off an exact grid (the lower panes of the board tab sit about half a row higher); the grid
/// is the best fit, not exact.
pub const COLS: u16 = 182;
pub const ROWS: u16 = 51;
pub const TOP_PX: u32 = 60;

/// The rail is 4 cells wide in the grid-true dummy (62 px at 2x).
pub const RAIL_W: u16 = 4;
/// The dummy has the tab bar on row 0; the panes start on row 1. (Real herdr's tab bar is one row.)
pub const PANES_TOP: u16 = 1;
pub struct Region {
    pub name: String,
    pub rect: Rect,
}

/// The panes of `layout` with their rectangles, from the same tree `b42 up` builds.
pub fn panes(layout: &TabLayout) -> Vec<(Leaf, Region)> {
    let top = PANES_TOP;
    let area = Area {
        x: RAIL_W,
        y: top,
        w: COLS - RAIL_W,
        h: ROWS - top,
    };
    place(&layout.root, area)
        .into_iter()
        .map(|(leaf, a)| {
            let region = Region {
                name: leaf.label().to_owned(),
                rect: Rect::new(a.x, a.y, a.w, a.h),
            };
            (leaf, region)
        })
        .collect()
}

/// Tab bar, rail and the panes, as regions for the breakdown.
pub fn regions(layout: &TabLayout) -> Vec<Region> {
    let mut v = vec![
        Region {
            name: "tab bar".into(),
            rect: Rect::new(RAIL_W, 0, COLS - RAIL_W, PANES_TOP),
        },
        Region {
            name: "rail".into(),
            rect: Rect::new(0, 0, RAIL_W, ROWS),
        },
    ];
    v.extend(panes(layout).into_iter().map(|(_, r)| r));
    v
}

fn put(buf: &mut Buffer, x: u16, y: u16, s: &str, style: Style) {
    buf.set_string(x, y, s, style);
}

/// A thin border with the title in the top line.
fn frame(buf: &mut Buffer, r: Rect, title: &str, focus: bool) {
    let st = Style::default()
        .fg(if focus { BORDER_FOCUS } else { BORDER })
        .bg(BG);
    let (x1, y1) = (r.x + r.width - 1, r.y + r.height - 1);
    for x in r.x + 1..x1 {
        put(buf, x, r.y, "─", st);
        put(buf, x, y1, "─", st);
    }
    for y in r.y + 1..y1 {
        put(buf, r.x, y, "│", st);
        put(buf, x1, y, "│", st);
    }
    put(buf, r.x, r.y, "┌", st);
    put(buf, x1, r.y, "┐", st);
    put(buf, r.x, y1, "└", st);
    put(buf, x1, y1, "┘", st);
    let t = Style::default()
        .fg(if focus { BORDER_FOCUS } else { render::DIM })
        .bg(BG);
    // A title longer than its pane is cut at the frame, as the dummy cuts it.
    let room = usize::from(r.width).saturating_sub(5);
    put(
        buf,
        r.x + 2,
        r.y,
        &format!(" {} ", render::clip(title, room)),
        t,
    );
}

/// Inside the border, as in the grid-true dummy (no padding column).
fn inner(r: Rect) -> Rect {
    Rect::new(
        r.x + 1,
        r.y + 1,
        r.width.saturating_sub(2),
        r.height.saturating_sub(2),
    )
}

/// Column of the label of tab `i` (measured on the grid-true dummy: 7, 20, 32, 44).
const TAB_X: [u16; 4] = [7, 20, 32, 44];

fn tab_bar(buf: &mut Buffer, tabs: &[&str], active: usize) {
    let dim = Style::default().fg(render::DIM).bg(BG);
    let on = Style::default().fg(BG).bg(TAB_FILL);
    for (i, name) in tabs.iter().enumerate() {
        let x = TAB_X
            .get(i)
            .copied()
            .unwrap_or_else(|| 44 + 12 * (i as u16 - 3));
        let text = format!("{} {name}", i + 1);
        if i == active {
            for fx in x - 3..x + text.chars().count() as u16 + 3 {
                put(buf, fx, 0, " ", on);
            }
        }
        put(buf, x, 0, &text, if i == active { on } else { dim });
    }
    let last = TAB_X
        .get(tabs.len().saturating_sub(1))
        .copied()
        .unwrap_or(44);
    let last_len = format!("{} {}", tabs.len(), tabs.last().copied().unwrap_or("")).len() as u16;
    put(buf, last + last_len + 4, 0, "+", dim);
    // ASSUMPTION: a fixed status text; the real one comes from tokens/heartbeat.
    let mut x = 135;
    for (s, c) in [
        ("daemon ", render::DIM),
        ("●", render::GREEN),
        (" 18:29 ", render::DIM),
        ("· ", render::DIM),
        ("3 need you", render::YELLOW),
        (" · 3 shipped 0.22 pu", render::DIM),
    ] {
        put(buf, x, 0, s, Style::default().fg(c).bg(BG));
        x += s.chars().count() as u16;
    }
}

fn rail(buf: &mut Buffer) {
    let st = |c| Style::default().fg(c).bg(RAIL_BG);
    for y in 0..ROWS {
        for x in 0..RAIL_W {
            put(buf, x, y, " ", st(render::DIM));
        }
    }
    put(buf, 1, 0, "»", st(render::DIM));
    for (y, s, c) in [
        (2, "◆", render::YELLOW),
        (3, "●", render::YELLOW),
        (5, "—", render::DIM),
        (6, "●", render::YELLOW),
        (7, "●", render::YELLOW),
        (8, "○", render::DIM),
        (9, "○", render::DIM),
    ] {
        put(buf, 1, y, s, st(c));
    }
}

/// What the dummy titles a pane; a label without an entry titles itself.
fn title(label: &str) -> &str {
    match label {
        "board" => "bureau42",
        "inbox" => "inbox · demo F21",
        "chat" => "chat · demo#16",
        "steps" => "steps",
        "prs" => "open PRs · 5",
        "daemon" => "daemon · b42d",
        "run panes" => "run-35 · shape demo F23",
        "plan-chat" => "chat · plan",
        "plan-selected" => "selected",
        "rail" => "rail · b42 feature 28",
        "spec" => "spec · fee-type",
        "cost" => "cost · b42 cost",
        "db" => "db · postgres",
        "run-51" => "run-51 · build fee-type",
        "run-50" => "run-50 · build fee-totals · done, ended ok",
        other => other,
    }
}

/// The run panes of the drawing: the runs of the demo board that have a run id, then the run that
/// ended 4 minutes ago (its pane closes 10 minutes after the end, `panes::RUN_PANE_KEEP_MIN`).
/// The titles are the drawing's; the text inside is the follower's (not ours): frames only.
fn run_titles() -> Vec<String> {
    let mut v: Vec<String> = demo::board()
        .running
        .iter()
        .filter_map(|r| Some(format!("run-{} · {} {}", r.run_id?, r.step, r.reference)))
        .collect();
    v.push("run-33 · fix demo#14 · done, closes in 4m".into());
    v
}

/// The room of the `run panes` leaf, split into one column per run (up to three, which
/// `panes::KEEP_FIRST_RUN_COLUMN` makes even), the first one focused.
fn run_columns(buf: &mut Buffer, r: Rect, focus: bool) {
    let titles = run_titles();
    let n = titles.len().min(3) as u16;
    let each = r.width / n;
    for (i, t) in titles.iter().take(n as usize).enumerate() {
        let i = i as u16;
        let w = if i + 1 == n { r.width - each * i } else { each };
        frame(
            buf,
            Rect::new(r.x + each * i, r.y, w, r.height),
            t,
            focus && i == 0,
        );
    }
}

/// The pane the dummy draws focused.
fn focus(layout: &TabLayout) -> &'static str {
    match layout.tab {
        "board" => "inbox",
        "runs" => "run panes",
        "feature" => "run-51",
        // The drawing of the data tab focuses neither of its two panes.
        "data" => "",
        _ => layout.root.first_leaf().label(),
    }
}

/// Draw the real render function of a pane whose content is ours, with its `--demo` data.
/// `sub` is the `b42` subcommand (`Leaf::demo_sub`). Returns false for a subcommand this
/// function does not know: that pane stays a frame, and the test says so.
fn draw_demo(sub: &str, area: Rect, buf: &mut Buffer) -> bool {
    match sub {
        "board" => render::Screen(&App::new(demo::board())).render(area, buf),
        "inbox" => InboxPane::new(demo::inbox(), Box::new(|_, _, _| Ok(()))).draw(area, buf),
        "steps" => steps_render::Screen(&demo::steps()).render(area, buf),
        "prs" => prs_render::Screen(&PrsApp::new(demo::prs())).render(area, buf),
        "plan" => plan_render::Screen(&PlanApp::new(demo::plan())).render(area, buf),
        "plan-selected" => selected_render::Screen(&PlanApp::new(demo::plan())).render(area, buf),
        "cost" => cost_render::Screen(&CostApp::new(demo::cost())).render(area, buf),
        "db" => dbpane_render::Screen(&DbApp::new(demo::db())).render(area, buf),
        "feature" | "feature-spec" => {
            let mode = if sub == "feature" {
                Mode::Rail
            } else {
                Mode::Spec
            };
            let app = FeatureApp::new(b42_board::feature::demo(), mode);
            feature_render::Screen(&app).render(area, buf);
        }
        _ => return false,
    }
    true
}

/// The whole tab as a buffer of `COLS`×`ROWS` cells. `tabs` are the tab names of the bar.
/// Returns the buffer and the panes that have content of ours but no renderer here.
pub fn tab(layout: &TabLayout, tabs: &[&str]) -> (Buffer, Vec<&'static str>) {
    let area = Rect::new(0, 0, COLS, ROWS);
    let mut buf = Buffer::empty(area);
    for c in buf.content.iter_mut() {
        c.set_bg(BG).set_fg(render::TEXT);
    }
    let active = tabs.iter().position(|t| *t == layout.tab).unwrap_or(0);
    tab_bar(&mut buf, tabs, active);
    rail(&mut buf);

    let focused = focus(layout);
    let panes = panes(layout);
    for (leaf, reg) in &panes {
        if leaf.label() == "run panes" {
            run_columns(&mut buf, reg.rect, focused == "run panes");
            continue;
        }
        frame(
            &mut buf,
            reg.rect,
            title(leaf.label()),
            leaf.label() == focused,
        );
    }
    // The `runs` pane prints what `panes::hint_command` echoes.
    for (leaf, reg) in &panes {
        if leaf.label() == b42_herdr::panes::RUNS_PANE_LABEL {
            let r = inner(reg.rect);
            put(
                &mut buf,
                r.x,
                r.y,
                "step runs open below this line",
                Style::default().fg(render::DIM).bg(BG),
            );
        }
    }
    // Our own panes, with demo data. Chats, the daemon and the run panes belong to claude and
    // the daemon: frame only.
    let mut missing = vec![];
    for (leaf, reg) in &panes {
        if let Some(sub) = leaf.demo_sub()
            && !draw_demo(sub, inner(reg.rect), &mut buf)
        {
            missing.push(leaf.label());
        }
    }
    (buf, missing)
}
