//! Look test: every tab rendered from our own panes against the click dummy
//! (docs/design/prototypes/board/<tab>-tab.png), cell by cell.
//!
//! The tabs and panes (and their rectangles) come from `b42_herdr::layout`, the tree
//! `b42 up` builds. Both sides become one colour per terminal cell (see `raster`); a cell
//! whose colour differs by more than `TOLERANCE` is a mismatch. Every run writes
//! `<tab>.{ref,impl,diff}.png` to `target/look/`: the diff is the implementation with
//! mismatched cells tinted red. Minimise the red.
//!
//! A tab that the dummy has and the layout does not is reported as `missing tab`
//! (100 %) and is not part of the ratchet.

mod compose;
mod raster;

use std::path::{Path, PathBuf};

/// Ratchet: per tab, the share of mismatched cells (percent) the test allows. Each was set just
/// above the measured value, rounded up to a whole percent, and may only go down. Lower it
/// whenever a change brings the measure down. A tab of the layout that has a reference but no
/// entry here fails the test: measure it and add it.
const MAX_MISMATCH_PERCENT: &[(&str, f64)] = &[
    ("board", 26.0),
    ("runs", 24.0),
    ("plan", 26.0),
    ("data", 37.0),
];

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

fn ref_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/prototypes/board")
}

fn differs(a: raster::Rgb, b: raster::Rgb) -> bool {
    a.iter().zip(b).any(|(x, y)| x.abs_diff(y) > TOLERANCE)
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

/// Compare one tab; returns its mismatch percentage, or an error text.
fn compare(layout: &b42_herdr::layout::TabLayout, names: &[&str], ink: f64) -> f64 {
    let tab = layout.tab;
    let reference = ref_dir().join(format!("{tab}-tab.png"));
    let want = raster::from_png(
        &reference,
        compose::TOP_PX,
        compose::COLS,
        compose::ROWS,
        compose::CELL_H,
    );
    let (buf, no_renderer) = compose::tab(layout, names);
    let got = raster::from_buffer(&buf, ink);

    let bad: Vec<bool> = want
        .px
        .iter()
        .zip(&got.px)
        .map(|(a, b)| differs(*a, *b))
        .collect();
    let total = pct(bad.iter().filter(|b| **b).count(), bad.len());

    let dir = out_dir();
    let png = |f: &str, cells: &raster::Cells, tint: Option<&[bool]>| {
        raster::write_png(
            &dir.join(format!("{tab}.{f}.png")),
            cells,
            CELL_W_OUT,
            CELL_H_OUT,
            tint,
        );
    };
    png("ref", &want, None);
    png("impl", &got, None);
    png("diff", &got, Some(&bad));

    println!("{tab}: mismatch {total:.2}%");
    for reg in compose::regions(layout) {
        let r = reg.rect;
        let (mut n, mut m) = (0, 0);
        for y in r.y..r.y + r.height {
            for x in r.x..r.x + r.width {
                n += 1;
                m += usize::from(bad[y as usize * compose::COLS as usize + x as usize]);
            }
        }
        println!("  {:10} {:5.1}%  ({m}/{n} cells)", reg.name, pct(m, n));
    }
    for label in no_renderer {
        println!(
            "  note: pane `{label}` has a --demo path but no renderer in compose.rs: frame only"
        );
    }
    for f in ["ref", "impl", "diff"] {
        println!("  {}", dir.join(format!("{tab}.{f}.png")).display());
    }
    total
}

#[test]
fn every_tab_looks_like_the_dummy() {
    let ink = std::env::var("B42_LOOK_INK")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(raster::INK);
    let layouts = b42_herdr::layout::tabs();
    let names: Vec<&str> = layouts.iter().map(|l| l.tab).collect();
    let refs = reference_tabs();
    println!(
        "grid {}x{} cells, tolerance {TOLERANCE}, ink {ink}",
        compose::COLS,
        compose::ROWS
    );

    let mut failures = vec![];
    for layout in &layouts {
        if !refs.iter().any(|t| t == layout.tab) {
            println!(
                "{}: no reference image (run scripts/look-refresh.py)",
                layout.tab
            );
            continue;
        }
        let total = compare(layout, &names, ink);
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
    for tab in refs.iter().filter(|t| !names.contains(&t.as_str())) {
        println!(
            "{tab}: missing tab 100.00% (in the dummy, not in the layout; not in the ratchet)"
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
