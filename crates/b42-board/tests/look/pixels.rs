//! Draw a ratatui `Buffer` as pixels at the reference's scale: the dummy is JetBrains Mono
//! 13 px on an 18 px line, exported at 2x, so a cell is 15.6 x 36 px. No system font and no
//! clock: the font files are in `fonts/`, the result is the same on every machine.
//!
//! Per cell: background fill, then the glyph in the foreground colour. Box-drawing and block
//! characters are drawn as rectangles (the dummy draws its frames as 1 px lines through the
//! middle of the cell, 2 px at 2x), everything else through the font.
//!
//! ASSUMPTION: JetBrains Mono Nerd Font Mono has the same glyphs as the Google-Fonts
//! JetBrains Mono the dummy uses, for the characters we draw.

use crate::raster::{Img, Rgb, blend};
use ab_glyph::{Font, FontRef, PxScale};
use ratatui::{
    buffer::Buffer,
    style::{Color, Modifier},
};

/// The window is 2840 px wide at 2x. Its 1 px border (2 px at 2x) shifts the whole grid to the
/// right: column 0 starts at x = `ORIGIN_X`, and a column is 15.6 px (`ch` of the 13 px font).
pub const WINDOW_W: usize = 2840;
const ORIGIN_X: usize = 2;
const WINDOW_EDGE: Rgb = [47, 51, 73];
pub const CELL_H: usize = 36;
/// Font size at 2x.
const FONT_PX: f32 = 26.0;
/// Baseline of the glyphs below the top of the cell (pixels at 2x). Measured: the offset that
/// minimises the pixel difference to the reference on the text cells of the three tabs (the
/// browser puts a 13 px font in an 18 px line: ascent 1.02 em + half-leading, 2x).
pub const BASELINE: f32 = 27.0;
/// Glyphs sit this many pixels right of the cell's left edge (measured on the reference).
pub const GLYPH_DX: f32 = 0.0;
/// Coverage exponent: macOS font smoothing makes the browser's stems about 0.4 px thicker than
/// the plain outline coverage. Measured: the value that maximises the structure score on the
/// tab bar text (1.0: 0.881, 0.7: 0.902, 0.5: 0.912, 0.35: 0.913).
pub const COVERAGE_GAMMA: f64 = 0.5;
/// Line thickness at 2x.
const LINE: usize = 2;
/// Start of a vertical line from the left edge of its cell (measured on the frames).
const VLINE_OFFSET: usize = 7;

pub const DEFAULT_BG: Rgb = [0x1A, 0x1B, 0x26];
pub const DEFAULT_FG: Rgb = [0xC0, 0xCA, 0xF5];

const REGULAR: &[u8] = include_bytes!("fonts/JetBrainsMonoNerdFontMono-Regular.ttf");
const BOLD: &[u8] = include_bytes!("fonts/JetBrainsMonoNerdFontMono-Bold.ttf");

/// Left edge of column `col` in pixels: origin + col * 15.6, rounded.
pub fn col_x(col: usize) -> usize {
    (ORIGIN_X + (col * 156 + 5) / 10).min(WINDOW_W)
}

/// Exact left edge of column `col` (col * 15.6, not rounded).
fn exact_x(col: usize) -> f32 {
    ORIGIN_X as f32 + col as f32 * 15.6
}

pub fn rgb(c: Color, default: Rgb) -> Rgb {
    match c {
        Color::Rgb(r, g, b) => [r, g, b],
        Color::Black => [0, 0, 0],
        Color::White => [0xFF, 0xFF, 0xFF],
        _ => default,
    }
}

pub struct Painter {
    regular: FontRef<'static>,
    bold: FontRef<'static>,
}

impl Painter {
    pub fn new() -> Painter {
        let font = |b| FontRef::try_from_slice(b).expect("font");
        Painter {
            regular: font(REGULAR),
            bold: font(BOLD),
        }
    }

    /// Draw `ch` into `img` with its pen at `at` = (x, baseline), in pixels with a fraction (the
    /// browser positions glyphs at 15.6 px steps, so the anti-aliasing differs per column).
    /// `px` is the font's em size in pixels. Clipped to the image.
    pub fn draw_glyph(
        &self,
        img: &mut Img,
        ch: char,
        bold: bool,
        px: f32,
        (x, baseline): (f32, f32),
        fg: Rgb,
    ) {
        let font = if bold { &self.bold } else { &self.regular };
        // ab_glyph's scale is the font's height (ascent - descent); we have the em size.
        let scale =
            PxScale::from(px * font.height_unscaled() / font.units_per_em().unwrap_or(1000.0));
        let glyph = font
            .glyph_id(ch)
            .with_scale_and_position(scale, ab_glyph::point(x, baseline));
        let Some(outlined) = font.outline_glyph(glyph) else {
            return;
        };
        let b = outlined.px_bounds();
        let (ox, oy) = (b.min.x as i32, b.min.y as i32);
        outlined.draw(|gx, gy, cov| {
            let (px_x, px_y) = (ox + gx as i32, oy + gy as i32);
            if px_x < 0 || px_y < 0 || px_x >= img.w as i32 || px_y >= img.h as i32 {
                return;
            }
            let i = px_y as usize * img.w + px_x as usize;
            img.px[i] = blend(
                img.px[i],
                fg,
                f64::from(cov.clamp(0.0, 1.0)).powf(COVERAGE_GAMMA),
            );
        });
    }

    /// Whether the font has a glyph for `ch`.
    pub fn has(&self, ch: char) -> bool {
        self.regular.glyph_id(ch).0 != 0
    }
}

fn fill(img: &mut Img, x0: usize, y0: usize, x1: usize, y1: usize, c: Rgb) {
    for y in y0..y1.min(img.h) {
        for x in x0..x1.min(img.w) {
            img.px[y * img.w + x] = c;
        }
    }
}

/// Arms of a box-drawing character: (left, right, up, down). Light, heavy, double and rounded
/// variants all draw as the dummy's one line style.
fn arms(ch: char) -> Option<(bool, bool, bool, bool)> {
    Some(match ch {
        '─' | '━' | '═' => (true, true, false, false),
        '│' | '┃' | '║' => (false, false, true, true),
        '┌' | '╭' | '┏' | '╔' => (false, true, false, true),
        '┐' | '╮' | '┓' | '╗' => (true, false, false, true),
        '└' | '╰' | '┗' | '╚' => (false, true, true, false),
        '┘' | '╯' | '┛' | '╝' => (true, false, true, false),
        '├' | '┣' | '╠' => (false, true, true, true),
        '┤' | '┫' | '╣' => (true, false, true, true),
        '┬' | '┳' | '╦' => (true, true, false, true),
        '┴' | '┻' | '╩' => (true, true, true, false),
        '┼' | '╋' | '╬' => (true, true, true, true),
        _ => return None,
    })
}

/// Block elements as a rectangle in eighths of the cell: (x0, y0, x1, y1).
fn block(ch: char) -> Option<(usize, usize, usize, usize)> {
    Some(match ch {
        '█' => (0, 0, 8, 8),
        '▀' => (0, 0, 8, 4),
        '▄' => (0, 4, 8, 8),
        '▌' => (0, 0, 4, 8),
        '▐' => (4, 0, 8, 8),
        '▁'..='▇' => (0, 8 - (ch as usize - 0x2580), 8, 8),
        '▉'..='▏' => (0, 0, 8 - (ch as usize - 0x2588), 8),
        _ => return None,
    })
}

/// The buffer as an image of `area.width` columns by `area.height` rows of cells.
/// Returns also the characters the font has no glyph for (so the report can name them).
pub fn render(buf: &Buffer, painter: &Painter, missing: &mut Vec<char>) -> Img {
    let a = buf.area;
    let (cols, rows) = (a.width as usize, a.height as usize);
    let mut img = Img::new(WINDOW_W, rows * CELL_H, DEFAULT_BG);
    fill(&mut img, 0, 0, ORIGIN_X, rows * CELL_H, WINDOW_EDGE);
    // Glyphs are drawn after every cell's background and lines, so a glyph that leans into
    // its neighbour is not painted over.
    let mut glyphs = vec![];
    for row in 0..rows {
        for col in 0..cols {
            let cell = &buf[(col as u16, row as u16)];
            let (mut bg, mut fg) = (rgb(cell.bg, DEFAULT_BG), rgb(cell.fg, DEFAULT_FG));
            if cell.modifier.contains(Modifier::REVERSED) {
                std::mem::swap(&mut bg, &mut fg);
            }
            let (x0, x1) = (col_x(col), col_x(col + 1));
            let (y0, y1) = (row * CELL_H, (row + 1) * CELL_H);
            fill(&mut img, x0, y0, x1, y1, bg);
            let Some(ch) = cell.symbol().chars().next() else {
                continue;
            };
            if ch == ' ' {
                continue;
            }
            if let Some((l, r, u, d)) = arms(ch) {
                let vx = x0 + VLINE_OFFSET;
                let hy = y0 + CELL_H / 2 - 1;
                if l {
                    fill(&mut img, x0, hy, vx + LINE, hy + LINE, fg);
                }
                if r {
                    fill(&mut img, vx, hy, x1, hy + LINE, fg);
                }
                if u {
                    fill(&mut img, vx, y0, vx + LINE, hy + LINE, fg);
                }
                if d {
                    fill(&mut img, vx, hy, vx + LINE, y1, fg);
                }
            } else if let Some((bx0, by0, bx1, by1)) = block(ch) {
                let (w, h) = (x1 - x0, y1 - y0);
                fill(
                    &mut img,
                    x0 + w * bx0 / 8,
                    y0 + h * by0 / 8,
                    x0 + w * bx1 / 8,
                    y0 + h * by1 / 8,
                    fg,
                );
            } else {
                if !painter.has(ch) && !missing.contains(&ch) {
                    missing.push(ch);
                }
                glyphs.push((
                    ch,
                    cell.modifier.contains(Modifier::BOLD),
                    exact_x(col),
                    y0,
                    fg,
                ));
            }
        }
    }
    for (ch, bold, x, y0, fg) in glyphs {
        painter.draw_glyph(
            &mut img,
            ch,
            bold,
            FONT_PX,
            (x + GLYPH_DX, y0 as f32 + BASELINE),
            fg,
        );
    }
    img
}
