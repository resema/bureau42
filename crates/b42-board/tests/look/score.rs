//! Score one terminal cell of the reference against the same cell of our render.
//!
//! Anti-aliasing and a one-pixel shift must pass; a wrong glyph, a missing glyph or a wrong
//! colour must not. Three checks, a cell mismatches when any fails:
//!
//! - structure: both cells go to luminance and a 3x3 box blur, then the normalised
//!   cross-correlation of the two. Blank cells (no ink) match each other; ink against no ink
//!   scores 0.
//! - background: the dominant colour of the cell, per channel.
//! - ink colour: the colour of the strongest ink pixels, per channel, when both have ink.

use crate::raster::Rgb;

/// A cell cut out of an image: `w` x `h` pixels, row-major.
pub struct Patch {
    pub w: usize,
    pub h: usize,
    pub px: Vec<Rgb>,
}

/// Structure score below this is a mismatch. Calibrated (see look-test.md): the same text in
/// the reference and in our render scores 0.83-0.99, mostly 0.92-0.95 (the browser's
/// anti-aliasing is not ours); a different letter scores 0.60-0.85 for most pairs. Pairs that
/// share most of their ink (n/h, o/c) score 0.89-0.94 and are not told apart.
pub const MIN_STRUCTURE: f64 = 0.85;
/// Largest per-channel difference of the two background colours (0-255).
pub const BG_TOLERANCE: u8 = 24;
/// Largest per-channel difference of the two ink colours (0-255). Wider than the background:
/// anti-aliasing and the browser's font smoothing change the strongest ink pixels.
pub const FG_TOLERANCE: u8 = 48;
/// Largest shift (pixels at 2x) between two cells that still counts as the same glyph.
const SHIFT: i32 = 1;
/// A structure score above this needs no search for a better shift.
const GOOD_ENOUGH: f64 = 0.97;
/// A pixel is ink when it is this far (sum of channels) from the background.
const INK_DISTANCE: i32 = 60;
/// A cell has ink when at least this share of its pixels is ink.
const INK_SHARE: f64 = 0.01;

pub struct Score {
    pub structure: f64,
    pub bg_diff: u8,
    /// None when one of the two cells has no ink (structure judges that case).
    pub fg_diff: Option<u8>,
}

impl Score {
    pub fn mismatch(&self) -> bool {
        self.structure < MIN_STRUCTURE
            || self.bg_diff > BG_TOLERANCE
            || self.fg_diff.is_some_and(|d| d > FG_TOLERANCE)
    }

    /// How bad: bigger is worse. Used to rank the worst cells.
    pub fn badness(&self) -> f64 {
        (1.0 - self.structure)
            + f64::from(self.bg_diff) / f64::from(BG_TOLERANCE)
            + f64::from(self.fg_diff.unwrap_or(0)) / f64::from(FG_TOLERANCE)
    }
}

fn dist(a: Rgb, b: Rgb) -> i32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (i32::from(*x) - i32::from(y)).abs())
        .sum()
}

fn chan_diff(a: Rgb, b: Rgb) -> u8 {
    a.iter()
        .zip(b)
        .map(|(x, y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

/// Dominant colour: the mode of the colours quantised to 5 bits, averaged over its members.
fn background(p: &Patch) -> Rgb {
    // (key, count, channel sums); a cell has few distinct colours, so a list beats a map.
    let mut bins: Vec<([u8; 3], usize, [u32; 3])> = Vec::new();
    for c in &p.px {
        let key = c.map(|v| v >> 3);
        let e = match bins.iter_mut().find(|b| b.0 == key) {
            Some(e) => e,
            None => {
                bins.push((key, 0, [0; 3]));
                bins.last_mut().expect("just pushed")
            }
        };
        e.1 += 1;
        for k in 0..3 {
            e.2[k] += u32::from(c[k]);
        }
    }
    // Ties broken by the key so the result does not depend on the pixel order.
    let (_, n, sum) = bins
        .into_iter()
        .max_by_key(|(k, n, _)| (*n, *k))
        .expect("non-empty patch");
    sum.map(|s| (s / n as u32) as u8)
}

/// What the scorer needs of one cell: its background, its ink coverage (0..1, the distance from
/// the background relative to the farthest pixel; all zero without ink) and its ink colour
/// (the mean of the pixels at least 80 % as far from the background as the farthest one).
struct Analysis {
    bg: Rgb,
    coverage: Vec<f64>,
    ink: Option<Rgb>,
}

fn analyse(p: &Patch) -> Analysis {
    let bg = background(p);
    let d: Vec<i32> = p.px.iter().map(|c| dist(*c, bg)).collect();
    let max = d.iter().copied().max().unwrap_or(0);
    let n_ink = d.iter().filter(|v| **v > INK_DISTANCE).count();
    if (n_ink as f64) < INK_SHARE * d.len() as f64 {
        return Analysis {
            bg,
            coverage: vec![0.0; d.len()],
            ink: None,
        };
    }
    let (mut sum, mut n) = ([0u32; 3], 0u32);
    for (c, dv) in p.px.iter().zip(&d) {
        if *dv * 5 >= max * 4 {
            for k in 0..3 {
                sum[k] += u32::from(c[k]);
            }
            n += 1;
        }
    }
    Analysis {
        bg,
        coverage: d.iter().map(|v| f64::from(*v) / f64::from(max)).collect(),
        ink: Some(sum.map(|s| (s / n) as u8)),
    }
}

/// How well the ink of the two cells agrees: 1 minus the share of the ink (coverage) that
/// differs, for the best shift of up to `SHIFT` pixels (a glyph a pixel off is the same
/// glyph). A glyph with other anti-aliasing scores high; another letter, or ink against no
/// ink, much less. Two cells without ink score 1.
fn structure(want: &Patch, a: &[f64], b: &[f64]) -> f64 {
    let (w, h) = (want.w as i32, want.h as i32);
    let (ta, tb) = (a.iter().sum::<f64>(), b.iter().sum::<f64>());
    if ta + tb == 0.0 {
        return 1.0;
    }
    let mut best: f64 = 0.0;
    // No shift first: most cells are good enough without searching.
    let mut shifts = vec![(0, 0)];
    for sy in -SHIFT..=SHIFT {
        for sx in -SHIFT..=SHIFT {
            if (sx, sy) != (0, 0) {
                shifts.push((sx, sy));
            }
        }
    }
    for (sx, sy) in shifts {
        {
            // Compare `a` at (x, y) with `b` at (x + sx, y + sy) where both exist. Ink of
            // either cell outside that window has no counterpart and counts as differing.
            let (x0, x1) = (0.max(-sx), w.min(w - sx));
            let (y0, y1) = (0.max(-sy), h.min(h - sy));
            let (mut diff, mut oa, mut ob) = (0.0, 0.0, 0.0);
            for y in y0..y1 {
                let ra = (y * w) as usize;
                let rb = ((y + sy) * w + sx) as usize;
                for x in x0..x1 {
                    let (va, vb) = (a[ra + x as usize], b[(rb as i32 + x) as usize]);
                    diff += (va - vb).abs();
                    oa += va;
                    ob += vb;
                }
            }
            diff += (ta - oa) + (tb - ob);
            best = best.max(1.0 - diff / (ta + tb));
        }
        if best > GOOD_ENOUGH {
            break;
        }
    }
    best
}

fn one_colour(p: &Patch) -> Option<Rgb> {
    let first = *p.px.first()?;
    p.px.iter().all(|c| *c == first).then_some(first)
}

pub fn score(want: &Patch, got: &Patch) -> Score {
    assert_eq!((want.w, want.h), (got.w, got.h), "patches differ in size");
    // Fast path for the many empty cells: one colour each.
    if let (Some(a), Some(b)) = (one_colour(want), one_colour(got)) {
        return Score {
            structure: 1.0,
            bg_diff: chan_diff(a, b),
            fg_diff: None,
        };
    }
    let (a, b) = (analyse(want), analyse(got));
    let fg_diff = match (a.ink, b.ink) {
        (Some(x), Some(y)) => Some(chan_diff(x, y)),
        _ => None,
    };
    Score {
        structure: structure(want, &a.coverage, &b.coverage),
        bg_diff: chan_diff(a.bg, b.bg),
        fg_diff,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixels::{BASELINE, GLYPH_DX, Painter};
    use crate::raster::Img;

    const BG: Rgb = [0x1A, 0x1B, 0x26];
    const TEXT: Rgb = [0xC0, 0xCA, 0xF5];
    const W: usize = 16;
    const H: usize = 36;

    /// One cell with `ch` drawn `dx`/`dy` pixels (2x) off its usual place.
    fn cell(p: &Painter, ch: char, fg: Rgb, bg: Rgb, dx: i32, dy: i32) -> Patch {
        let mut img = Img::new(W, H, bg);
        p.draw_glyph(
            &mut img,
            ch,
            false,
            26.0,
            (GLYPH_DX + dx as f32, BASELINE + dy as f32),
            fg,
        );
        Patch {
            w: W,
            h: H,
            px: img.px,
        }
    }

    fn s(p: &Painter, a: (char, i32, i32), b: (char, i32, i32)) -> Score {
        score(
            &cell(p, a.0, TEXT, BG, a.1, a.2),
            &cell(p, b.0, TEXT, BG, b.1, b.2),
        )
    }

    #[test]
    fn same_glyph_passes() {
        let p = Painter::new();
        let sc = s(&p, ('a', 0, 0), ('a', 0, 0));
        assert!(!sc.mismatch(), "{:.3}", sc.structure);
    }

    #[test]
    fn shifted_one_pixel_passes() {
        let p = Painter::new();
        for ch in ['a', 'e', 'n', 'm', 'g', '1', '#'] {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let sc = s(&p, (ch, 0, 0), (ch, dx, dy));
                println!("shift {ch} {dx},{dy}: {:.3}", sc.structure);
                assert!(
                    !sc.mismatch(),
                    "{ch} shifted {dx},{dy}: {:.3}",
                    sc.structure
                );
            }
        }
    }

    #[test]
    fn different_letter_fails() {
        let p = Painter::new();
        let mut passed = vec![];
        for (a, b) in [
            ('a', 'e'),
            ('i', 'l'),
            ('3', '8'),
            ('r', 'n'),
            ('b', 'd'),
            ('t', 'f'),
            ('k', 'x'),
        ] {
            let sc = s(&p, (a, 0, 0), (b, 0, 0));
            println!("letter {a}/{b}: {:.3}", sc.structure);
            if !sc.mismatch() {
                passed.push(format!("{a}/{b} {:.3}", sc.structure));
            }
        }
        assert!(passed.is_empty(), "different letters passed: {passed:?}");
    }

    #[test]
    fn missing_glyph_fails() {
        let p = Painter::new();
        let sc = s(&p, ('a', 0, 0), (' ', 0, 0));
        assert!(sc.mismatch());
        assert_eq!(sc.structure, 0.0);
    }

    #[test]
    fn same_letter_wrong_colour_fails() {
        let p = Painter::new();
        let want = cell(&p, 'a', TEXT, BG, 0, 0);
        for wrong in [[0xE0, 0xAF, 0x68], [0x9E, 0xCE, 0x6A], [0x56, 0x5F, 0x89]] {
            let sc = score(&want, &cell(&p, 'a', wrong, BG, 0, 0));
            assert!(sc.mismatch(), "colour {wrong:?} passed");
            assert!(sc.fg_diff.is_some_and(|d| d > FG_TOLERANCE));
        }
    }

    #[test]
    fn same_letter_wrong_background_fails() {
        let p = Painter::new();
        let want = cell(&p, 'a', TEXT, BG, 0, 0);
        let got = cell(&p, 'a', TEXT, [0x2A, 0x2F, 0x4A], 0, 0);
        let sc = score(&want, &got);
        assert!(sc.bg_diff > BG_TOLERANCE && sc.mismatch());
    }

    #[test]
    fn blank_cells_match_and_ink_against_blank_fails() {
        let p = Painter::new();
        let blank = cell(&p, ' ', TEXT, BG, 0, 0);
        assert!(!score(&blank, &cell(&p, ' ', TEXT, BG, 0, 0)).mismatch());
        assert!(score(&blank, &cell(&p, '─', TEXT, BG, 0, 0)).mismatch());
    }

    #[test]
    fn small_colour_drift_passes() {
        // The browser's smoothing makes ink a little stronger; that is not a mismatch.
        let p = Painter::new();
        let want = cell(&p, 'a', TEXT, BG, 0, 0);
        let got = cell(&p, 'a', [0xB8, 0xC2, 0xEE], [0x1B, 0x1C, 0x28], 0, 0);
        assert!(!score(&want, &got).mismatch());
    }
}
