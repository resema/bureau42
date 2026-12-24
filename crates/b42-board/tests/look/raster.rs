//! Cell-average rasters: the reference PNG and a ratatui `Buffer` both become
//! one RGB colour per terminal cell. No font is rendered, so the result is
//! the same on every machine.

use ratatui::{buffer::Buffer, style::Color};
use std::path::Path;

pub type Rgb = [u8; 3];

/// One colour per cell, row-major.
pub struct Cells {
    pub cols: u16,
    pub rows: u16,
    pub px: Vec<Rgb>,
}

pub const DEFAULT_BG: Rgb = [0x1A, 0x1B, 0x26];
pub const DEFAULT_FG: Rgb = [0xC0, 0xCA, 0xF5];

pub fn rgb(c: Color, default: Rgb) -> Rgb {
    match c {
        Color::Rgb(r, g, b) => [r, g, b],
        Color::Black => [0, 0, 0],
        Color::White => [0xFF, 0xFF, 0xFF],
        _ => default,
    }
}

/// Share of a cell's pixels that a glyph covers, as the average over a font
/// like JetBrains Mono 13px. Measured on the chat text of the reference:
/// 0.10 mean over non-blank cells. ASSUMPTION: one number for every letter.
pub const INK: f64 = 0.10;
/// Thin border lines cover about one pixel in eight.
pub const INK_LINE: f64 = 0.1;

fn blend(bg: Rgb, fg: Rgb, share: f64) -> Rgb {
    let mix = |b: u8, f: u8| (f64::from(b) * (1.0 - share) + f64::from(f) * share).round() as u8;
    [mix(bg[0], fg[0]), mix(bg[1], fg[1]), mix(bg[2], fg[2])]
}

/// The implementation: each cell is its background, blended with its
/// foreground by a fixed ink share where it holds a glyph.
pub fn from_buffer(buf: &Buffer, ink: f64) -> Cells {
    let a = buf.area;
    let mut px = Vec::new();
    for y in 0..a.height {
        for x in 0..a.width {
            let cell = &buf[(x, y)];
            let bg = rgb(cell.bg, DEFAULT_BG);
            let fg = rgb(cell.fg, DEFAULT_FG);
            let ch = cell.symbol().chars().next().unwrap_or(' ');
            let share = match ch {
                ' ' => 0.0,
                '\u{2500}'..='\u{257F}' => INK_LINE,
                _ => ink,
            };
            px.push(blend(bg, fg, share));
        }
    }
    Cells {
        cols: a.width,
        rows: a.height,
        px,
    }
}

/// The reference: crop `top` pixel rows (the window title bar), then average
/// the pixels of each `cols`×`rows` cell. Cells the image cuts off are
/// averaged over the pixels that exist.
pub fn from_png(path: &Path, top: u32, cols: u16, rows: u16, cell_h: u32) -> Cells {
    let mut r = png::Decoder::new(std::fs::File::open(path).expect("reference png"))
        .read_info()
        .expect("png header");
    let mut data = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut data).expect("png frame");
    let ch = info.color_type.samples();
    let (w, h) = (info.width, info.height);
    let mut px = Vec::new();
    for row in 0..u32::from(rows) {
        let y0 = top + row * cell_h;
        let y1 = (y0 + cell_h).min(h);
        for col in 0..u32::from(cols) {
            let x0 = col * w / u32::from(cols);
            let x1 = ((col + 1) * w / u32::from(cols)).max(x0 + 1).min(w);
            let (mut sum, mut n) = ([0u64; 3], 0u64);
            for y in y0..y1 {
                for x in x0..x1 {
                    let o = (y * w + x) as usize * ch;
                    for k in 0..3 {
                        sum[k] += u64::from(data[o + k]);
                    }
                    n += 1;
                }
            }
            let n = n.max(1);
            px.push([0, 1, 2].map(|k| (sum[k] / n) as u8));
        }
    }
    Cells { cols, rows, px }
}

/// Write `cells` as a PNG, each cell a `cw`×`ch` block; `tint` marks cells to
/// overlay with 60% red.
pub fn write_png(path: &Path, cells: &Cells, cw: u32, ch: u32, tint: Option<&[bool]>) {
    let (w, h) = (u32::from(cells.cols) * cw, u32::from(cells.rows) * ch);
    let mut out = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            let (c, r) = ((x / cw) as usize, (y / ch) as usize);
            let i = r * cells.cols as usize + c;
            let mut p = cells.px[i];
            if tint.is_some_and(|t| t[i]) {
                p = blend(p, [0xFF, 0x20, 0x20], 0.6);
            }
            out.extend_from_slice(&p);
        }
    }
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut enc = png::Encoder::new(std::fs::File::create(path).unwrap(), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&out).unwrap();
}
