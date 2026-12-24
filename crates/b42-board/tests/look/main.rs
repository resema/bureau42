//! Look test: the board tab rendered from our own panes against the click
//! dummy (docs/design/prototypes/board/board-tab.png), cell by cell.
//!
//! Both sides become one colour per terminal cell (see `raster`); a cell
//! whose colour differs by more than `TOLERANCE` is a mismatch. Every run
//! writes `board-tab.{ref,impl,diff}.png` to `target/look/`: the diff is the
//! implementation with mismatched cells tinted red. Minimise the red.

mod compose;
mod raster;

use std::path::{Path, PathBuf};

/// Ratchet: the share of mismatched cells (percent) the test allows. It was
/// set just above the measured value, rounded up to a whole percent, and may
/// only go down. Lower it whenever a change brings the measure down.
const MAX_MISMATCH_PERCENT: f64 = 21.0;

/// Largest per-channel difference (0-255) between two cells that still counts
/// as the same colour.
const TOLERANCE: u8 = 10;

/// Output pixels per cell.
const CELL_W_OUT: u32 = 8;
const CELL_H_OUT: u32 = 16;

fn out_dir() -> PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"));
    target.join("look")
}

fn differs(a: raster::Rgb, b: raster::Rgb) -> bool {
    a.iter().zip(b).any(|(x, y)| x.abs_diff(y) > TOLERANCE)
}

#[test]
fn board_tab_looks_like_the_dummy() {
    let reference = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/design/prototypes/board/board-tab.png");
    let ink = std::env::var("B42_LOOK_INK")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(raster::INK);
    let want = raster::from_png(
        &reference,
        compose::TOP_PX,
        compose::COLS,
        compose::ROWS,
        compose::CELL_H,
    );
    let got = raster::from_buffer(&compose::board_tab(), ink);

    let bad: Vec<bool> = want
        .px
        .iter()
        .zip(&got.px)
        .map(|(a, b)| differs(*a, *b))
        .collect();
    let pct = |n: usize, of: usize| 100.0 * n as f64 / of as f64;
    let total = pct(bad.iter().filter(|b| **b).count(), bad.len());

    let dir = out_dir();
    raster::write_png(
        &dir.join("board-tab.ref.png"),
        &want,
        CELL_W_OUT,
        CELL_H_OUT,
        None,
    );
    raster::write_png(
        &dir.join("board-tab.impl.png"),
        &got,
        CELL_W_OUT,
        CELL_H_OUT,
        None,
    );
    raster::write_png(
        &dir.join("board-tab.diff.png"),
        &got,
        CELL_W_OUT,
        CELL_H_OUT,
        Some(&bad),
    );

    println!(
        "grid {}x{} cells, tolerance {TOLERANCE}, ink {ink}",
        compose::COLS,
        compose::ROWS
    );
    println!("mismatch {total:.2}% (max {MAX_MISMATCH_PERCENT}%)");
    for reg in compose::regions() {
        let r = reg.rect;
        let (mut n, mut m) = (0, 0);
        for y in r.y..r.y + r.height {
            for x in r.x..r.x + r.width {
                n += 1;
                m += usize::from(bad[y as usize * compose::COLS as usize + x as usize]);
            }
        }
        println!("  {:8} {:5.1}%  ({m}/{n} cells)", reg.name, pct(m, n));
    }
    for f in ["ref", "impl", "diff"] {
        println!("  {}", dir.join(format!("board-tab.{f}.png")).display());
    }

    assert!(
        total <= MAX_MISMATCH_PERCENT,
        "the board tab differs from the dummy in {total:.2}% of cells (max {MAX_MISMATCH_PERCENT}%); see {}",
        dir.join("board-tab.diff.png").display()
    );
}
