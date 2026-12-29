//! Look test: every tab rendered from our own panes against the click dummy
//! (docs/design/prototypes/board/<tab>-tab.png), cell by cell, in real pixels.
//!
//! The tabs and panes (and their rectangles) come from `b42_herdr::layout`, the tree
//! `b42 up` builds. The composed ratatui buffer is drawn with JetBrains Mono at the
//! reference's 2x scale (`pixels`); each of the 182 x 51 cells is scored against the same
//! cell of the reference (`score`): structure, background colour, ink colour. Every run
//! writes `<tab>.{ref,impl,diff,worst}.png` to `target/look/`.
//!
//! A tab that the dummy has and the layout does not is reported as `missing tab`
//! (100 %) and is not part of the ratchet.

mod compose;
mod pixels;
mod raster;
mod score;

use raster::Img;
use score::Patch;
use std::path::{Path, PathBuf};

/// Ratchet: per tab, the share of mismatched cells (percent) the test allows. Each was set just
/// above the measured value, rounded up to a whole percent, and may only go down. Lower it
/// whenever a change brings the measure down. A tab of the layout that has a reference but no
/// entry here fails the test: measure it and add it.
const MAX_MISMATCH_PERCENT: &[(&str, f64)] = &[
    ("board", 6.0),
    ("runs", 15.0),
    // ASSUMPTION (F149): reset openly for the roadmap, see look-test.md.
    ("plan", 40.0),
    ("data", 12.0),
    ("feature", 14.0),
];

/// The worst cells shown side by side in `<tab>.worst.png`.
const WORST: usize = 20;
/// Enlargement of the cells in `<tab>.worst.png`.
const ZOOM: usize = 4;

fn out_dir() -> PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"));
    target.join("look")
}

fn ref_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/prototypes/board")
}

fn pct(n: usize, of: usize) -> f64 {
    100.0 * n as f64 / of as f64
}

/// The tabs that have a reference image: `<tab>-tab.png`, sorted.
fn reference_tabs() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(ref_dir())
        .expect("reference folder")
        .filter_map(|e| {
            let name = e.ok()?.file_name().into_string().ok()?;
            name.strip_suffix("-tab.png").map(str::to_owned)
        })
        .collect();
    v.sort();
    v
}

/// The pixels of cell (`col`, `row`) of the grid, `top` rows of pixels down, at most `h` pixel
/// rows of the image (the last grid row is cut off by the reference).
fn patch(img: &Img, top: usize, h: usize, col: usize, row: usize) -> Patch {
    let (x0, x1) = (pixels::col_x(col), pixels::col_x(col + 1).min(img.w));
    let y0 = row * pixels::CELL_H;
    let y1 = (y0 + pixels::CELL_H).min(h);
    let mut px = Vec::with_capacity((x1 - x0) * (y1 - y0));
    for y in y0..y1 {
        for x in x0..x1 {
            px.push(img.get(x, y + top));
        }
    }
    Patch {
        w: x1 - x0,
        h: y1 - y0,
        px,
    }
}

/// `img` below its first `top` pixel rows (the window title bar), `h` rows high.
fn crop_top(img: &Img, top: usize, h: usize) -> Img {
    Img {
        w: img.w,
        h,
        px: img.px[top * img.w..(top + h) * img.w].to_vec(),
    }
}

fn tint(img: &mut Img, cols: usize, bad: &[bool]) {
    for i in (0..bad.len()).filter(|i| bad[*i]) {
        let (col, row) = (i % cols, i / cols);
        for y in row * pixels::CELL_H..((row + 1) * pixels::CELL_H).min(img.h) {
            for x in pixels::col_x(col)..pixels::col_x(col + 1).min(img.w) {
                let p = &mut img.px[y * img.w + x];
                *p = raster::blend(*p, [0xFF, 0x20, 0x20], 0.45);
            }
        }
    }
}

/// `<tab>.worst.png`: the `WORST` worst mismatched cells as ref | impl, enlarged, labelled
/// with their row and column.
fn worst_png(painter: &pixels::Painter, path: &Path, cells: &[(usize, usize, Patch, Patch)]) {
    let (cw, ch) = (16 * ZOOM, pixels::CELL_H * ZOOM);
    let (gap, label_h) = (6, 22);
    let (tile_w, tile_h) = (2 * cw + gap + 12, ch + label_h + 12);
    let per_row = 5;
    let rows = cells.len().div_ceil(per_row).max(1);
    let mut img = Img::new(per_row * tile_w, rows * tile_h, [0x10, 0x10, 0x14]);
    for (n, (row, col, want, got)) in cells.iter().enumerate() {
        let (tx, ty) = ((n % per_row) * tile_w + 6, (n / per_row) * tile_h + 6);
        for (k, p) in [want, got].into_iter().enumerate() {
            let ox = tx + k * (cw + gap);
            for y in 0..p.h * ZOOM {
                for x in 0..p.w * ZOOM {
                    img.px[(ty + y) * img.w + ox + x] = p.px[(y / ZOOM) * p.w + x / ZOOM];
                }
            }
        }
        let label = format!("r{row} c{col}");
        for (i, c) in label.chars().enumerate() {
            painter.draw_glyph(
                &mut img,
                c,
                false,
                16.0,
                ((tx + i * 10) as f32, (ty + ch + 17) as f32),
                [0xC0, 0xCA, 0xF5],
            );
        }
    }
    raster::write_png(path, &img);
}

/// Compare one tab; returns its mismatch percentage.
fn compare(
    painter: &pixels::Painter,
    layout: &b42_herdr::layout::TabLayout,
    names: &[&str],
) -> f64 {
    let tab = layout.tab;
    let top = compose::TOP_PX as usize;
    let full = raster::read_png(&ref_dir().join(format!("{tab}-tab.png")));
    assert_eq!(
        full.w,
        pixels::WINDOW_W,
        "the reference must be 2x ({} px wide); run scripts/look-refresh.py",
        pixels::WINDOW_W
    );
    let h = full.h - top;
    let want = crop_top(&full, top, h);

    let (buf, no_renderer) = compose::tab(layout, names);
    let mut missing_glyphs = vec![];
    let mut got = pixels::render(&buf, painter, &mut missing_glyphs);
    got.h = got.h.min(h);
    got.px.truncate(got.w * got.h);

    let (cols, rows) = (compose::COLS as usize, compose::ROWS as usize);
    let mut scores = Vec::with_capacity(cols * rows);
    for row in 0..rows {
        for col in 0..cols {
            scores.push(score::score(
                &patch(&want, 0, h, col, row),
                &patch(&got, 0, h, col, row),
            ));
        }
    }
    let bad: Vec<bool> = scores.iter().map(score::Score::mismatch).collect();
    let total = pct(bad.iter().filter(|b| **b).count(), bad.len());

    let dir = out_dir();
    let mut diff = Img {
        w: got.w,
        h: got.h,
        px: got.px.clone(),
    };
    tint(&mut diff, cols, &bad);
    raster::write_png(&dir.join(format!("{tab}.ref.png")), &want);
    raster::write_png(&dir.join(format!("{tab}.impl.png")), &got);
    raster::write_png(&dir.join(format!("{tab}.diff.png")), &diff);

    let mut order: Vec<usize> = (0..bad.len()).filter(|i| bad[*i]).collect();
    order.sort_by(|a, b| scores[*b].badness().total_cmp(&scores[*a].badness()));
    let worst: Vec<_> = order
        .iter()
        .take(WORST)
        .map(|i| {
            let (col, row) = (i % cols, i / cols);
            (
                row,
                col,
                patch(&want, 0, h, col, row),
                patch(&got, 0, h, col, row),
            )
        })
        .collect();
    worst_png(painter, &dir.join(format!("{tab}.worst.png")), &worst);

    println!("{tab}: mismatch {total:.2}%");
    for reg in compose::regions(layout) {
        let r = reg.rect;
        let (mut n, mut m) = (0, 0);
        for y in r.y..r.y + r.height {
            for x in r.x..r.x + r.width {
                n += 1;
                m += usize::from(bad[y as usize * cols + x as usize]);
            }
        }
        println!("  {:10} {:5.1}%  ({m}/{n} cells)", reg.name, pct(m, n));
    }
    for label in no_renderer {
        println!(
            "  note: pane `{label}` has a --demo path but no renderer in compose.rs: frame only"
        );
    }
    if !missing_glyphs.is_empty() {
        let s: String = missing_glyphs.iter().collect();
        println!("  note: the font has no glyph for: {s}");
    }
    for f in ["ref", "impl", "diff", "worst"] {
        println!("  {}", dir.join(format!("{tab}.{f}.png")).display());
    }
    total
}

#[test]
fn every_tab_looks_like_the_dummy() {
    let layouts = b42_herdr::layout::tabs();
    let names: Vec<&str> = layouts.iter().map(|l| l.tab).collect();
    let plan = layouts.iter().find(|l| l.tab == "plan").expect("plan tab");
    let panes: Vec<&str> = plan.root.leaves().iter().map(|l| l.label()).collect();
    assert_eq!(panes, ["roadmap", "plan-selected", "plan-chat"]);
    let refs = reference_tabs();
    println!(
        "grid {}x{} cells of 15.6 x 36 px; structure >= {}, bg tolerance {}, ink tolerance {}",
        compose::COLS,
        compose::ROWS,
        score::MIN_STRUCTURE,
        score::BG_TOLERANCE,
        score::FG_TOLERANCE
    );
    let painter = pixels::Painter::new();

    // The feature workspace is a tab of another workspace: its own tab bar (`demo F28`), not in
    // `tabs()` and not in the bureau tab bar.
    let feature = b42_herdr::layout::feature_layout();
    let mut failures = vec![];
    for layout in layouts.iter().chain(std::iter::once(&feature)) {
        if !refs.iter().any(|t| t == layout.tab) {
            println!(
                "{}: no reference image (run scripts/look-refresh.py)",
                layout.tab
            );
            continue;
        }
        let bar: &[&str] = if layout.tab == feature.tab {
            &["demo F28"]
        } else {
            &names
        };
        let total = compare(&painter, layout, bar);
        match MAX_MISMATCH_PERCENT.iter().find(|(t, _)| *t == layout.tab) {
            Some((_, max)) if total <= *max => println!("  ratchet {max}%: ok"),
            Some((_, max)) => failures.push(format!(
                "the {} tab differs from the dummy in {total:.2}% of cells (max {max}%); see {}",
                layout.tab,
                out_dir().join(format!("{}.diff.png", layout.tab)).display()
            )),
            None => failures.push(format!(
                "the {} tab has no entry in MAX_MISMATCH_PERCENT; measured {total:.2}%",
                layout.tab
            )),
        }
    }
    for tab in refs
        .iter()
        .filter(|t| !names.contains(&t.as_str()) && *t != feature.tab)
    {
        println!(
            "{tab}: missing tab 100.00% (in the dummy, not in the layout; not in the ratchet)"
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
