# Look test: every tab against the click dummy

`crates/b42-board/tests/look/` compares the click dummy of each tab
(`docs/design/prototypes/board/<tab>-tab.png`: `board`, `runs`, `plan`,
`data`) with the real tab, cell by cell. The real tab is composed in a
ratatui buffer: tab bar, rail, pane frames, and our own panes drawn by their
real render functions with `--demo` data.

## Panes come from the layout

The tabs, their panes and the rectangles are not listed in the test. They
come from `b42_herdr::layout` (`tabs()`, a split tree per tab, and `place()`
that turns a tree into rectangles), the same tree `b42 up` builds. Add a pane
or a tab to the layout and the look test frames it with no test edit.

- A pane with a `b42 <cmd> --demo` path (`board`, `inbox`, `steps`, `prs`,
  `plan`, `cost`, `db`) is drawn by its real render function. When a new such
  pane has no renderer in `draw_demo` (`tests/look/compose.rs`) the test prints
  a `note` and frames it only; add the one match arm there.
- Panes whose content is not ours (the chats, the `runs`, `daemon`,
  `cost-line` and `cli` panes, the run panes) are frames only.
- The `runs` tab (SYS-46) has the `runs` pane (a hint) on top, one
  `run panes` area below it, and a strip of 20 % along the bottom with the
  `daemon`, `cost-line` and `cli` columns (50 / 25 / 25 %, `panes::STRIP`).
  The run panes are made while runs exist, and they stand side by side (up to
  three columns, then a grid), so the layout reserves one `run panes` area for
  them. A column added to `STRIP` joins the look test with no edit here. The
  dummy is being aligned to this layout.
- The tab bar lists the layout's tabs. A tab that the dummy has and the layout
  does not is reported as `missing tab` at 100 % and is not part of the
  ratchet; it never fails the build (today every tab of the dummy is in the
  layout). The same for a pane that the
  dummy has and the layout does not: geometry alone cannot tell, so it is not
  looked for.
- A tab in the layout without a reference image is reported and skipped.

## How it compares: pixels

The reference is the 2x export of the dummy (2840 x 1880 px, the window below
its 60 px title bar). The dummy is grid-true: JetBrains Mono 13 px on an 18 px
line, so a terminal cell is 7.8 x 18 px, 15.6 x 36 px at 2x, and the window is
182 x 51 cells (the last row cut off by the image). The composed ratatui
`Buffer` is drawn to pixels at the same scale (`tests/look/pixels.rs`), then
each cell is scored against the same cell of the reference
(`tests/look/score.rs`). No system font and no clock: the result is the same on
every machine.

Drawing, per cell: background fill, then the glyph in the foreground colour
(bold from the cell style, `Reset` colours as the dummy's defaults). The font is
JetBrains Mono Nerd Font Mono (Regular and Bold) in `tests/look/fonts/` with its
licence (`OFL.txt`), rasterised by `ab_glyph` (a dev-dependency, pure Rust). The
measured placement, hard-coded with comments in `pixels.rs`:

- glyphs start 2 px right of the cell's left edge, baseline 27 px below its top,
  at the exact column position (column x 15.6, not rounded)
- coverage ^ 0.5, because the browser's font smoothing makes stems about 0.4 px
  thicker than the plain outline coverage (the structure score on the tab bar
  text: 0.881 at 1.0, 0.902 at 0.7, 0.912 at 0.5, 0.913 at 0.35)
- box-drawing characters (`─ │ ┌ ┐ └ ┘ ├ ┤ ┬ ┴ ┼` and the rounded, heavy and
  double forms) are drawn as 2 px lines through the middle of the cell, not
  through the font, as the dummy draws its frames; block characters (`█ ▀ ▄ ▌ ▐
  ▏` and the eighths) as rectangles
- bold uses the Bold file. The dummy's weight is 600; Bold looked the same on
  the bold text we compared (`needs you · 3`), so SemiBold was not added

ASSUMPTION: the Nerd Font Mono build has the same glyphs as the Google-Fonts
JetBrains Mono the dummy uses, for the characters we draw. The test names any
character the font lacks.

### The cell score

A cell mismatches when any of three checks fails (thresholds in `score.rs`):

| Check | How | Fails when |
| --- | --- | --- |
| structure | ink coverage (distance from the cell's background, relative to its farthest pixel) of both cells; the share of ink that differs, best of the shifts up to 1 px at 2x | score under 0.85 (ink against no ink scores 0, two empty cells 1) |
| background | the dominant colour of the cell (mode of the colours at 5 bits, averaged) | any channel differs by more than 24 |
| ink colour | the mean of the pixels at least 80 % as far from the background as the farthest, when both cells have ink | any channel differs by more than 48 |

How the thresholds were set: the same text in the reference and in our render
scores 0.83 to 0.99 on the tab bar (mostly 0.92 to 0.95: the browser's
anti-aliasing is not ours); the same glyph shifted by 1 px scores 0.94 to 1.0 in
the unit tests; a different letter scores 0.60 to 0.85 for the pairs tried
(`a/e`, `i/l`, `3/8`, `r/n`, `b/d`, `t/f`, `k/x`). Letter pairs that share most
of their ink (`n/h` 0.94, `o/c` 0.89) are within the anti-aliasing noise and are
not told apart; a few percent of correct cells (0.83 to 0.85) fail. The unit
tests in `score.rs` pin this: a shifted glyph passes, another letter fails, the
same letter in another colour fails, another background fails, ink against
nothing fails, a small colour drift passes.

## Run

```sh
cargo test -p b42-board --test look -- --nocapture
```

The test prints, per tab, the mismatch percentage, a breakdown per region
(tab bar, rail, each pane) and the image paths. On every run, pass or fail,
it writes to `target/look/` (`$CARGO_TARGET_DIR/look/` when set), per tab:

- `<tab>.ref.png`: the reference below the title bar, 2840 x 1820 px
- `<tab>.impl.png`: the real tab drawn to pixels, same size
- `<tab>.diff.png`: the real tab with mismatched cells tinted red
- `<tab>.worst.png`: the 20 worst mismatched cells, reference on the left and
  ours on the right, 4x, each labelled with its row and column (`r28 c7`)

Change the layout or colours, run again, and minimise the red. CI uploads all of
them as the `look` artifact. In debug the test takes about 10 to 25 s on a
laptop, most of it scoring and writing the PNGs; the 9 unit tests of the scorer
run with it.

## Ratchet

`MAX_MISMATCH_PERCENT` in `tests/look/main.rs` has one entry per tab that
exists in code, set just above the measured value, rounded up to a whole
percent. It may only go down: lower it in the same change that brings the
measure down. A tab in the layout that has a reference but no entry fails the
test with its measured value: measure it, add it.

Reset of 2026-12-24 (visible on purpose): the compare changed from one average
colour per cell to real pixels, and the references are the new grid-true export.
The numbers are not comparable with the old ones. The old metric could not see a
wrong word, a shifted text or a text colour; the new one can, so the same layout
scores worse.

| Tab | Old (cell average) | New (pixels, max) | Regions new (percent) |
| --- | --- | --- | --- |
| board | 25.22 % (max 26) | 33.81 % (max 34) | tab bar 6.7, rail 4.4, board 25.5, inbox 64.8, chat 21.0, steps 39.1, prs 73.6 |
| runs | 23.48 % (max 24) | 34.62 % (max 35) | tab bar 6.7, rail 4.4, daemon 38.3, run panes 35.3 |
| plan | 25.30 % (max 26) | 30.34 % (max 31) | tab bar 11.8, rail 4.4, plan 38.0, plan-chat 21.3 |
| data | 36.88 % (max 37) | not yet measured | not yet measured |

Old regions: board tab bar 16.8, rail 2.3, board 13.7, inbox 49.6, chat 18.7,
steps 32.5, prs 44.3; runs tab bar 22.0, rail 2.3, daemon 25.4, run panes 24.1;
plan tab bar 20.7, rail 2.3, plan 32.9, plan-chat 16.2.

What the worst cells show (see `<tab>.worst.png`): mostly real differences of
content and layout, not drawing noise. The dummy's lower panes of the board tab
sit about half a row higher than the cell grid (the inbox and PRs panes, 64.8
and 73.6 %): the same text is there but shifted by 14 px, which no cell grid can
match. On the plan tab the dummy has filled buttons and a selection that our
pane does not draw. The chat panes are frames only, so their text in the dummy
counts as mismatch.

The grid-true export also moved the geometry: the rail is 4 cells wide (was 6),
the panes start on row 1 (was 2), the tab labels are at columns 7, 20, 32, 44,
and the panes have no padding column inside the frame. `compose.rs` follows.
Frames and the window's left edge are drawn as in the dummy.

PRs #65 (adds the `data` tab: `cost` and `db` panes; ratchet `data` 37 under the
old metric) and #66 (the bottom strip of the runs tab; ratchet `runs` 25) change
the layout. Whichever merges after this one re-measures, with this metric, and
sets its own ratchet.

Third step (SYS-45, 2026-12-24): the `data` tab is in the layout (cost pane
left, DB pane right) and drawn by the real `cost` and `db` render functions, so
it is measured now: 36.88 %, ratchet 37. It is the worst tab because its
panes were drawn from the code, not tuned to the dummy yet. The other tabs
did not get a ratchet change; their measures moved down a little because the
tab bar now lists `data` too: board 25.16 % (tab bar 15.1), runs 23.41 %
(tab bar 21.2), plan 25.23 % (tab bar 19.0); the maxima stay 26, 24 and 26.
Runs strip (2026-12-24, SYS-46): the layout of the `runs` tab changed (the
`runs` pane on top, the `daemon` and `cli` strip along the bottom) before the
reference was exported again, which still shows the old drawing. The runs tab
measures 24.84 % (regions: tab bar 22.0, rail 2.3, runs 23.4, run panes 30.3,
daemon 17.1, cli 0.5), up from 23.48 %, because the reference differs, not the
code. The ratchet goes from 24 to 25 for this reason only, openly. When the
reference is re-exported from the updated canvas (the pixel look test), the
number is measured again and the ratchet set from it (a table, as above).

Cost column (SYS-46, same day): the strip is now `daemon` 50 %, `cost-line`
25 %, `cli` 25 %. The runs tab measures 24.88 % (tab bar 21.2, rail 2.3, runs
23.4, run panes 30.3, daemon 20.6, cost-line 2.3, cli 0.8); ratchet 25,
unchanged. The other tabs: board 25.16 %, plan 25.23 %, data 36.88 %
(ratchets 26, 26, 37). The run panes stand side by side in herdr, but the
layout keeps one `run panes` area for them, so that number does not move. The
references are still the old cell-average ones; a separate change replaces
this test by a pixel comparison.

## Refresh the reference

The orchestrator exports through the owner's Chrome after each canvas edit:
Claude Design canvas, Share, Export, PNG, 2x, all artboards. That gives one
zip; its file names are the artboard titles:

- `<name> tab (look-test reference).png` for every tab (`board`, `runs`,
  `plan`, `data`); a new artboard with that title pattern becomes the tab
  `<name>` automatically
- any other artboard (the board page that fills the window, the full-window
  view) is skipped

Then:

```sh
uv run scripts/look-refresh.py <export.zip>
```

The script crops the herdr window at (60,60), size 2840 x 1880 (the export is
the 1840 x 1180 frame at 2x, 3680 x 2360) and writes it at that 2x size to
`docs/design/prototypes/board/<tab>-tab.png` for each tab (no scaling: the test
compares pixels; the test fails when a reference is not 2840 px wide). Look at
the images and check that the window sits at the same place in all of them. If
the window size or title bar changed, update the grid constants at the top of
`tests/look/compose.rs`. Re-measure, and lower or reset the ratchet openly (a
table like the one above).
