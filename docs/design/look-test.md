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
  dummy draws its cost strip above the panes; the owner put it in the bottom
  strip, and the panes start on row 4 in the test (`ASSUMPTION`, measured on
  the dummy).
- The tab bar lists the layout's tabs. A tab that the dummy has and the layout
  does not is reported as `missing tab` at 100 % and is not part of the
  ratchet; it never fails the build (today every tab of the dummy is in the
  layout). The same for a pane that the
  dummy has and the layout does not: geometry alone cannot tell, so it is not
  looked for.
- A tab in the layout without a reference image is reported and skipped.

Both sides become one colour per terminal cell (182 x 51 cells of 7.8 x 18
px; the reference is cropped below its 30 px title bar). No font is
rendered, so the result is the same on every machine. A cell is a mismatch
when a colour channel differs by more than 10.

## Run

```sh
cargo test -p b42-board --test look -- --nocapture
```

The test prints, per tab, the mismatch percentage, a breakdown per region
(tab bar, rail, each pane) and the image paths. On every run, pass or fail,
it writes to `target/look/` (`$CARGO_TARGET_DIR/look/` when set), per tab:

- `<tab>.ref.png`: the reference, cell-averaged
- `<tab>.impl.png`: the real tab, same scale
- `<tab>.diff.png`: the real tab with mismatched cells tinted red

Change the layout or colours, run again, and minimise the red. CI uploads
all of them as the `look` artifact.

## Ratchet

`MAX_MISMATCH_PERCENT` in `tests/look/main.rs` has one entry per tab that
exists in code, set just above the measured value, rounded up to a whole
percent. It may only go down: lower it in the same change that brings the
measure down. A tab in the layout that has a reference but no entry fails the
test with its measured value: measure it, add it.

Reset of 2026-12-24 (visible on purpose): the reference was exported again
(new 2x export of the dummy with the PRs pane, the `runs`, `plan` and `data`
artboards) and the test now compares every tab, so the numbers are not
comparable with the old ones.

| Tab | Before | Now (max) | Regions now (percent) |
| --- | --- | --- | --- |
| board | 20.66 % (max 21) | 25.22 % (max 26) | tab bar 16.8, rail 2.3, board 13.7, inbox 49.6, chat 18.7, steps 32.5, prs 44.3 |
| runs | not compared | 23.48 % (max 24) | tab bar 22.0, rail 2.3, daemon 25.4, run panes 24.1 |
| plan | not compared | 25.30 % (max 26) | tab bar 20.7, rail 2.3, plan 32.9, plan-chat 16.2 |
| data | missing tab, 100 % | 36.88 % (max 37) | tab bar 14.2, rail 2.3, cost 46.7, db 25.0 |

The board tab got worse because the reference changed, not the code: the
dummy changed (the PRs pane replaced the daemon pane, other text and rows),
and the PRs pane is now drawn with its real render function instead of a
frame. The next step is to bring it back down.

Second export the same day (15:16): the canvas got the merge-queue strip in
the PRs pane and a full-width `queue` pane on the runs tab (approved, not
built yet). The runs tab went from 17.16 % to 23.48 % and the board from
24.96 % to 25.22 % because the reference changed, not the code. The maxima
were raised to 24 and 26. Building the queue pane should bring runs back
down.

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
the 1840 x 1180 frame at 2x, 3680 x 2360), scales it to 1420 x 940 and writes
`docs/design/prototypes/board/<tab>-tab.png` for each tab. Look at the images
and check that the window sits at the same place in all of them. If the window
size or title bar changed, update the grid constants at the top of
`tests/look/compose.rs`. Re-measure, and lower or reset the ratchet openly
(a table like the one above).
