//! The board tab on the dummy's grid: tab bar, rail, pane frames and the
//! content of our own panes, drawn with `--demo` data into the rectangles
//! herdr's splits give them. Test support, not product code.

use b42_board::{demo, inbox::InboxPane, model::App, render, steps_render, tui::Pane};
use b42_herdr::layout::{KEEP_BOARD_ROW, KEEP_LEFT_COLUMN, KEEP_MIDDLE_COLUMN, KEEP_STEPS_ROW};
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

/// Grid of the dummy's terminal. Measured on board-tab.png (1420×940): the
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

pub struct Region {
    pub name: &'static str,
    pub rect: Rect,
}

fn split_right(r: Rect, keep: f32) -> (Rect, Rect) {
    let k = (f32::from(r.width) * keep).round() as u16;
    (
        Rect::new(r.x, r.y, k, r.height),
        Rect::new(r.x + k, r.y, r.width - k, r.height),
    )
}

fn split_down(r: Rect, keep: f32) -> (Rect, Rect) {
    let k = (f32::from(r.height) * keep).round() as u16;
    (
        Rect::new(r.x, r.y, r.width, k),
        Rect::new(r.x, r.y + k, r.width, r.height - k),
    )
}

/// Pane rectangles, splits in the order of `b42_herdr::layout::build`.
/// ASSUMPTION: herdr rounds the kept share to the nearest cell.
pub fn panes() -> [Region; 5] {
    let seed = Rect::new(RAIL_W, PANES_TOP, COLS - RAIL_W, ROWS - PANES_TOP);
    let (seed, chat) = split_right(seed, KEEP_LEFT_COLUMN);
    let (chat, steps) = split_right(chat, KEEP_MIDDLE_COLUMN);
    let (steps, daemon) = split_down(steps, KEEP_STEPS_ROW);
    let (board, inbox) = split_down(seed, KEEP_BOARD_ROW);
    [
        Region {
            name: "board",
            rect: board,
        },
        Region {
            name: "inbox",
            rect: inbox,
        },
        Region {
            name: "chat",
            rect: chat,
        },
        Region {
            name: "steps",
            rect: steps,
        },
        Region {
            name: "daemon",
            rect: daemon,
        },
    ]
}

/// Tab bar, rail and the panes, as regions for the breakdown.
pub fn regions() -> Vec<Region> {
    let mut v = vec![
        Region {
            name: "tab bar",
            rect: Rect::new(RAIL_W, 0, COLS - RAIL_W, PANES_TOP),
        },
        Region {
            name: "rail",
            rect: Rect::new(0, 0, RAIL_W, ROWS),
        },
    ];
    v.extend(panes());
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

fn tab_bar(buf: &mut Buffer) {
    let dim = Style::default().fg(render::DIM).bg(BG);
    let on = Style::default().fg(BG).bg(TAB_FILL);
    for x in 7..=18 {
        put(buf, x, 0, " ", on);
    }
    put(buf, 9, 0, "1 board", on);
    put(buf, 22, 0, "2 runs", dim);
    put(buf, 34, 0, "3 plan", dim);
    put(buf, 45, 0, "+", dim);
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

/// The whole board tab as a buffer of `COLS`×`ROWS` cells.
pub fn board_tab() -> Buffer {
    let area = Rect::new(0, 0, COLS, ROWS);
    let mut buf = Buffer::empty(area);
    for c in buf.content.iter_mut() {
        c.set_bg(BG).set_fg(render::TEXT);
    }
    tab_bar(&mut buf);
    rail(&mut buf);

    let titles = [
        "bureau42",
        "inbox · demo#21",
        "chat · bureau42",
        "steps",
        "daemon · b42d",
    ];
    let [board, inbox, chat, steps, daemon] = panes();
    for (reg, title) in [&board, &inbox, &chat, &steps, &daemon].iter().zip(titles) {
        frame(&mut buf, reg.rect, title, reg.name == "inbox");
    }

    // Our own panes, with demo data. The chat and the daemon (b42d) belong to
    // claude and the daemon: frame only.
    render::Screen(&App::new(demo::board())).render(inner(board.rect), &mut buf);
    let inbox_pane = InboxPane::new(demo::inbox(), Box::new(|_, _, _| Ok(())));
    inbox_pane.draw(inner(inbox.rect), &mut buf);
    steps_render::Screen(&demo::steps()).render(inner(steps.rect), &mut buf);
    buf
}
