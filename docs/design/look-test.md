# Look test: the board tab against the click dummy

`crates/b42-board/tests/look/` compares the click dummy of the board tab
(`docs/design/prototypes/board/board-tab.png`) with the real board tab,
cell by cell. The real tab is composed in a ratatui buffer: tab bar, rail,
pane frames, and our own panes (bureau42, inbox, steps) drawn by their real
render functions with `--demo` data into the rectangles that the herdr split
ratios in `b42-herdr/src/layout.rs` give them. The chat and the bottom
right pane (the click dummy still calls it `daemon · b42d`; since SYS-33 it
is the PRs pane) are frames only.

Both sides become one colour per terminal cell (182 x 51 cells of 7.8 x 18
px; the reference is cropped below its 30 px title bar). No font is
rendered, so the result is the same on every machine. A cell is a mismatch
when a colour channel differs by more than 10.

## Run

```sh
cargo test -p b42-board --test look -- --nocapture
```

The test prints the mismatch percentage, a breakdown per region (tab bar,
rail, each pane) and the image paths. On every run, pass or fail, it writes
to `target/look/` (`$CARGO_TARGET_DIR/look/` when set):

- `board-tab.ref.png`: the reference, cell-averaged
- `board-tab.impl.png`: the real tab, same scale
- `board-tab.diff.png`: the real tab with mismatched cells tinted red

Change the layout or colours, run again, and minimise the red. CI uploads
the three images as the `look` artifact.

## Ratchet

`MAX_MISMATCH_PERCENT` in `tests/look/main.rs` is set just above the
measured value, rounded up to a whole percent. It may only go down: lower
it in the same change that brings the measure down.

## Refresh the reference

Export the dummy from the Claude Design canvas (Share, Export, PNG, 2x).
Crop the herdr window at (60,60), size 2840 x 1880, scale it to 1420 x 940
and save it over `docs/design/prototypes/board/board-tab.png`. If the
window size or title bar changed, update the grid constants at the top of
`tests/look/compose.rs`, then re-measure and lower or reset the ratchet
openly.
