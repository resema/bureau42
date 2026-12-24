//! A tab on the dummy's grid: tab bar, rail, pane frames and the content of our own panes,
//! drawn with `--demo` data into the rectangles herdr's splits give them. The panes and
//! rectangles come from `b42_herdr::layout` (the tree `b42 up` builds), so a pane added there
//! is framed here without an edit. Test support, not product code.

use b42_board::{
    cost::CostApp, cost_render, dbpane::DbApp, dbpane_render, demo, inbox::InboxPane, model::App,
    plan::PlanApp, plan_render, prs::PrsApp, prs_render, render, steps_render, tui::Pane,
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

/// Grid of the dummy's terminal. Measured on <tab>-tab.png (1420×940): the
/// window title bar is 30 px (its bottom edge at y=29); JetBrains Mono 13px
/// advances 7.8 px, so 1420/7.8 = 182 columns; (940-30)/18 = 50.6 rows, the
/// last one cut off by the image. ASSUMPTION: the dummy is HTML, so its
/// panes sit a few px off an exact grid; the grid is the best fit, not exact.
pub const COLS: u16 = 182;
pub const ROWS: u16 = 51;
pub const TOP_PX: u32 = 30;
pub const CELL_H: u32 = 18;

/// The rail is 46 px = 6 cells wide in the dummy (not 2).
pub const RAIL_W: u16 = 6;
/// The dummy has the tab bar on row 0 and a spacer row; the panes start on
/// row 2. (Real herdr's tab bar is one row.)
pub const PANES_TOP: u16 = 2;
/// The `runs` tab has a one-line cost strip (not a pane of the layout, not built yet) above
/// its panes: they start on row 4. ASSUMPTION: measured on the dummy.
const RUNS_PANES_TOP: u16 = 4;

fn panes_top(tab: &str) -> u16 {
    if tab == "runs" {
        RUNS_PANES_TOP
    } else {
        PANES_TOP
    }
}

pub struct Region {
    pub name: String,
    pub rect: Rect,
}

/// The panes of `layout` with their rectangles, from the same tree `b42 up` builds.
pub fn panes(layout: &TabLayout) -> Vec<(Leaf, Region)> {
    let top = panes_top(layout.tab);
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
            rect: Rect::new(RAIL_W, 0, COLS - RAIL_W, panes_top(layout.tab)),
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
    put(buf, r.x, r.y, "╭", st);
    put(buf, x1, r.y, "╮", st);
    put(buf, r.x, y1, "╰", st);
    put(buf, x1, y1, "╯", st);
    let t = Style::default()
        .fg(if focus { BORDER_FOCUS } else { render::DIM })
        .bg(BG);
    put(buf, r.x + 2, r.y, &format!(" {title} "), t);
}

/// Border plus one column of padding left and right, as in the dummy.
fn inner(r: Rect) -> Rect {
    Rect::new(
        r.x + 2,
        r.y + 1,
        r.width.saturating_sub(4),
        r.height.saturating_sub(2),
    )
}

/// Column of the label of tab `i` (measured on the dummy: 9, 22, 34, 46).
const TAB_X: [u16; 4] = [9, 22, 34, 46];

fn tab_bar(buf: &mut Buffer, tabs: &[&str], active: usize) {
    let dim = Style::default().fg(render::DIM).bg(BG);
    let on = Style::default().fg(BG).bg(TAB_FILL);
    for (i, name) in tabs.iter().enumerate() {
        let x = TAB_X
            .get(i)
            .copied()
            .unwrap_or_else(|| 46 + 12 * (i as u16 - 3));
        let text = format!("{} {name}", i + 1);
        if i == active {
            for fx in x - 2..x + 9 {
                put(buf, fx, 0, " ", on);
            }
        }
        put(buf, x, 0, &text, if i == active { on } else { dim });
    }
    let last = TAB_X
        .get(tabs.len().saturating_sub(1))
        .copied()
        .unwrap_or(46);
    put(buf, last + 11, 0, "+", dim);
    // ASSUMPTION: a fixed status text; the real one comes from tokens/heartbeat.
    let mut x = 134;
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
        "inbox" => "inbox · demo#21",
        "chat" => "chat · demo#16",
        "steps" => "steps",
        "prs" => "open PRs · 5",
        "daemon" => "daemon · b42d",
        "run panes" => "run-35 · shape demo#23",
        "plan" => "ideas → epics",
        "plan-chat" => "chat · plan",
        other => other,
    }
}

/// The pane the dummy draws focused.
fn focus(layout: &TabLayout) -> &'static str {
    match layout.tab {
        "board" => "inbox",
        "runs" => "run panes",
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
        "cost" => cost_render::Screen(&CostApp::new(demo::cost())).render(area, buf),
        "db" => dbpane_render::Screen(&DbApp::new(demo::db())).render(area, buf),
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
        frame(
            &mut buf,
            reg.rect,
            title(leaf.label()),
            leaf.label() == focused,
        );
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
