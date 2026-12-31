# Look test: every tab against the click dummy

`crates/b42-board/tests/look/` compares the click dummy of each tab
(`docs/design/prototypes/board/<tab>-tab.png`: `board`, `runs`, `plan`,
`data`, `feature`) with the real tab, cell by cell. The real tab is composed
in a ratatui buffer: tab bar, rail, pane frames, and our own panes drawn by their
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
  and `cli` panes, the run panes) are frames only.
- The `runs` tab (SYS-46) has the `runs` pane (a hint) on top, one
  `run panes` area below it, and a strip of 20 % along the bottom with the
  `daemon` and `cli` columns (50 / 50 %, `panes::STRIP`).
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

- the grid starts 2 px from the window's left edge (the dummy's 1 px border at
  2x); glyphs sit at the exact column position (column x 15.6, not rounded),
  baseline 27 px below the cell top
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
colour per cell to real pixels, and the references are the new "grid-cells"
export, in which every split of the dummy sits on the cell row and column that
`layout::place()` gives for the code's layout (explicit tracks in whole cells).
The numbers are not comparable with the old ones. The old metric could not see
a wrong word, a shifted text or a text colour; the new one can.

| Tab | Old (cell average, max) | Pixels, first export (max) | Pixels, aligned dummy (max) |
| --- | --- | --- | --- |
| board | 25.16 % (26) | 33.81 % (34) | 20.97 % (22) |
| runs | 24.88 % (25) | 34.62 % (35, then 36) | 17.55 % (18) |
| plan | 25.23 % (26) | 30.34 % (31) | 22.73 % (24) |
| data | 36.88 % (37) | 43.18 % (44) | 38.69 % (39) |

Regions of the aligned dummy (percent of cells that mismatch):

| Tab | Regions |
| --- | --- |
| board | tab bar 0.6, rail 4.4, board 16.2, inbox 45.8, chat 8.6, steps 0.6, prs 62.7 (export of 2026-12-24 b) |
| runs | tab bar 0.6, rail 4.4, runs 3.5, run panes 17.8, daemon 24.2, cli 13.7 (export of 2026-12-24 b, no cost line) |
| plan | tab bar 5.6, rail 4.4, plan 33.6, plan-chat 8.3 |
| data | tab bar 0.6, rail 4.4, cost 46.9, db 27.8 |

The "first export" column used the first grid-true export,
whose lower panes sat half a row off the code's rows; aligning the dummy took
board from 33.8 to 19.7 % and runs from 34.6 to 17.6 %.

What the worst cells show (see `<tab>.worst.png`): content and layout
differences, not drawing noise. The tab bar is at 0.6 %. On the board tab the
inbox and PRs panes (45.9 and 63.1 %) mostly hold the same text one row off: our
`inbox` pane starts with a `inbox · ... · 3 open` header line that the dummy
does not draw, and our PRs pane has a different brief. On the data tab the
dummy draws spend as bars (full-block rows) where our cost pane has other rows,
so the cost pane (46.7 %) is one row off from the bars on. On the plan tab the
dummy has filled buttons and a selection that our pane does not draw. The run
panes, chats, `daemon`, `cost-line` and `cli` are frames only, so the text of
the dummy in them counts as mismatch. The 9 mismatches of the rail are the `●`,
`◆`, `○` and `»` glyphs, which the browser takes from a fallback font.

The dummy's 1 px window border (2 px at 2x) shifts its whole grid right, so the
renderer starts column 0 at x = 2 (`ORIGIN_X` in `pixels.rs`), and a cell is cut
from the reference at the same place. The rail is 4 cells wide and the active
tab fill is `3 + label + 3` cells, both on cell boundaries of that grid. The
`queue` pane of the dummy is hidden (it gets its own tab `5 queue` when built).

Measured against main at PR #72 (after #67 to #71). Since the first measure
on PR #66, board went from 19.72 to 20.97 % (the `steps` pane from 11.9 to
23.4 %) and data from 38.58 to 38.69 % (#71 changed the cost pane text); runs
and plan did not move. Ratchets of this change: board 20 to 22 and plan 23 to
24 (measured within 0.3 of the bound, +1 for a different CPU on CI), runs 18
and data 39 unchanged. Whichever change lands after this one re-measures and
sets its ratchet in a table like the one above.

Re-export of 2026-12-24 (b), after the owner removed the cost line from the
runs strip (`daemon` 50 %, `cli` 50 %) and redrew the `steps` pane (building
and built rows, legend, demo#19). Only the board and runs references changed;
plan and data are the same pixels. Measured, with the code of this change
(the strip with no `cost-line` pane, 50 / 50, and the steps label
column of #79):

| Tab | Before (max) | Now | Ratchet |
| --- | --- | --- | --- |
| board | 20.97 % (22) | 18.38 % | 19 (lowered from 21, the value on main) |
| runs | 17.55 % (18) | 16.27 % | 17 (lowered from 18) |
| plan | 22.73 % (24) | 22.73 % | 24 unchanged (0.27 above) |
| data | 38.69 % (39) | 38.69 % | 39 unchanged |

Regions now. board: tab bar 0.6, rail 4.4, board 16.2, inbox 45.8, chat 8.6,
steps 0.6 (was 23.4; 18.8 on main before this export), prs 62.7. runs: tab
bar 0.6, rail 4.4, runs 3.5, run panes 17.8, daemon 24.2, cli 13.7 (was 27.7
beside a cost-line column). The runs diff shows the strip aligned with the
dummy's; what is left is text that the frames-only panes do not draw, and the
dummy's three run columns against the layout's one `run panes` area.

## The data tab aligned with the drawing

The owner asked for the `data` tab (cost pane left, db pane right) to follow
the drawing in `data-tab.png`. The layout already matched; what changed is
where the text stands and what the sample data says:

- The cost and db panes start at column 0 of their frame (no leading space)
  and lose their own title row: the frame title is `cost · b42 cost` and
  `db · postgres`, as in the drawing.
- The totals are five columns of 23 cells with three wrapped lines under each
  value (the `CI today` column shows only when the data has CI minutes), the
  plan window bar is 40 cells wide, its headline reads
  `38% used · resets 16:00` with the share read from Claude Code, which is
  never estimated (owner, 2026-12-26, #145), the
  kinds table has a `tokens / min` column and one `fix · reproduce` row, and the
  containers table has the drawing's column positions (a long result such as
  `agent error` wraps).
- The db pane's first lines read `b42 @ host:port · migration N · size`, the
  watch count ends one cell before the edge, and the tables' columns start
  where the drawing's do.
- The `--demo` data takes the drawing's sample values (15 runs, 4 features,
  today by kind, the CI, merge queue and sessions rows marked `(sample)`, the
  eight containers of the drawing). The harness leaves both panes of the data
  tab unfocused, as the drawing does.

Measured with the code of this change; the other tabs did not move:

| Tab | Before (max) | Now | Ratchet |
| --- | --- | --- | --- |
| board | 18.38 % (19) | 18.39 % | 19 unchanged |
| runs | 16.27 % (17) | 16.27 % | 17 unchanged |
| plan | 22.73 % (24) | 22.73 % | 24 unchanged |
| data | 38.69 % (39) | 11.38 % | 12 (lowered from 39) |
| feature | 13.19 % (14) | 13.19 % | 14 unchanged |

Regions of data now: tab bar 0.6, rail 4.4, cost 7.6 (was 46.9), db 19.5 (was
27.8). What is left, and kept on purpose because the code cannot back the
drawing's words:

- db pane: the drawing has a seventh watch line, `runs over 80 % of their
  budget`, and the pane has none (no step run stores a budget, see
  `dbpane.rs`), so everything under the watch list is one row higher than in
  the drawing. The labels `runs running`, `queue entries failed today` and
  `reserved ID blocks` (12) say what the queries measure, not the drawing's
  `runs marked running without a container`, `queue entries failed` and
  `reserved ID blocks left` (ok). `pass every 5 s` is the daemon's real
  period (the drawing says 30 s).
- cost pane: the third line of the run detail lacks the drawing's `container
  b42-run-35` (the container name is not stored per run); the bottom hint
  line stays; the plan window note says where the share is read from, or why
  new runs wait, instead of the drawing's one sentence.

## The board and runs tabs aligned with the drawing

Same method as the data tab: the render code follows the drawing's columns and
rows, the `--demo` data takes the drawing's sample values, and a label that the
code cannot back stays ours. Measured with the code of this change; plan, data
and feature did not move:

| Tab | Before | Now | Ratchet |
| --- | --- | --- | --- |
| board | 18.39 % (19) | 5.90 % | 6 (lowered from 19) |
| runs | 16.27 % (17) | 14.23 % | 15 (lowered from 17) |

Regions, before then now (percent of cells that mismatch): board: board 16.2
then 0.2, inbox 45.8 then 2.0, prs 62.7 then 19.0, chat 8.6 (unchanged), steps
0.6, tab bar 0.6, rail 4.4. runs: runs 3.5 then 0.0, run panes 17.8 then 15.2,
daemon 24.2 and cli 13.7 (unchanged), tab bar 0.6, rail 4.4.

What changed:

- `board` pane: the tabs have one cell between them, the rows start one cell in
  with icon, reference and title one cell apart, the second line says what you
  are asked (`approve the intent? · 4m`, `retry or drop · 12m`, `design decision
  · 1 of 3 open`, from the item's options, in dim), a decision's icon is purple,
  and the footer is the hint then the daemon line with no rule between them. The
  demo decision reads `1 of 3 open`.
- `inbox` pane: no header line and no list (the board pane lists the items;
  `j/k` picks), the first line is `T1 intent 4m · #21 · demo#21` (item number
  and reference; just `#21` when the item has no reference, owner decision of
  2026-12-25), the body is text colour, there is no rule above the note line,
  which starts one cell in, the keys have two cells between them (first answer
  yellow, `drop` bold, the others dim) and the hint is right-aligned and always
  has the scroll keys. The demo body takes the drawing's words.
- `prs` pane: a `queue` line, a blank line, rows of mark, `#number`, step, what
  it waits for and the age (from `updated_at`, new `age` in `load_prs`), the
  yours-first order (then the pipeline: step, CI, next step, queue), then the
  selected item as `#22 gift wrapping` (new `title`) and its handoff as `state`,
  `assumed`, `answers`, `next`. The CI column and the `brief · ... · from fix`
  line are gone (the drawing has neither). The demo has five pull requests, like
  the drawing.
- `runs` tab harness (`tests/look/compose.rs`): the `run panes` area is drawn as
  the runs' columns (three even ones, as `panes::KEEP_FIRST_RUN_COLUMN` makes
  them) with the drawing's titles, and the `runs` pane has the hint that
  `panes::hint_command` echoes.

What stays different from the drawing, and why:

- Run panes, `daemon`, `cli` and the `chat` pane are text of other programs (the
  follower, `b42d`, the shell, Claude); the test frames them only, so their text
  counts as mismatch (run panes 15.2, daemon 24.2, cli 13.7, chat 8.6). The
  follower's first line also says `session started (<model>)` where the drawing
  says `(container b42-run-35)`.
- `inbox`: the first line ends with the item's number and reference (`#21 ·
  demo#21`, owner decision of 2026-12-25), the
  drawing's `PR #22` (the pull request is not stored on the item).
- `prs`: the step of a pull request at the owner's gate is `T1` (the steps
  panel's name), the drawing says `design`; an exception waits for `you ·
  exception`, the drawing says `you · CI red`; the queue row says `queue`, the
  drawing `queue 1 of 1 ...` (no position is stored); the queue line lists the
  pull requests waiting for the queue (`queue #19`), the drawing's `queue #44 CI
  3m → #45 → #46 today ...` is the repo's merge queue, which the pane does not
  read; the decision pull request #29 of the drawing (`you · question`) is a
  plain `next step` row (the pane does not read inbox items); the `next` label
  is yellow only when it waits for you.
- `board`: a running or shipped view keeps its own second line (kind and note),
  the drawing draws only the needs-you view.

## The feature workspace (G3 B4, SYS-42)

`feature-tab.png` is the workspace of a building feature (design Q6), not a
tab of `bureau`. Its layout is `b42_herdr::layout::feature_layout()` (not in `tabs()`):
`rail` (30 %) | two run panes side by side | `spec` (30 %), the shares of
`feature_ws`. The look test draws it with its own tab bar (`1 demo#28`), the
`rail` and `spec` panes by their real render functions with `b42 feature
<n> --demo` data (`feature::demo()`, aligned with the drawing: demo#28, slices
fee-type, fee-totals, fee-render), and the run panes as frames.

Measured against the export of 2026-12-24 (c), with the other four tabs
re-measured: board 18.38 %, runs 16.27 %, plan 22.73 %, data 38.69 % (all as
before; their references are unchanged). feature 14.37 %: tab bar 0.6, rail
4.4, rail pane 4.6, run-51 22.9, run-50 14.5, spec 17.9. Ratchet 15 (set
openly: the first measure).

Re-export of 2026-12-25 (grid-cells-2026-12-25), after the owner had the
canvas follow the code: the run panes drawn 67 | 33 (the Runs-tab rule) and
"1 running" in the rail line and the sidebar row. Only `feature-tab.png`
changed; the other four tabs measure as before. feature 13.19 % (was 14.37):
tab bar 0.6, rail 4.4, rail pane 4.6, run-51 17.0 (was 22.9), run-50 17.4
(was 14.5), spec 17.9. The pane borders now line up; what is left in the run
panes is the text the frames-only panes do not draw. Ratchet lowered openly
from 15 to 14 (rounded up, 0.81 above).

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

Steps label column 10 wide (owner decision of 24 Dec, as the canvas draws it;
code had 9). Measured against the 2026-12-24 export, which is stale: the canvas
was updated after it (steps rows `building` and `built`, footer legend, `demo#19`,
runs strip without the cost-line column) and the export is not refreshed yet
(needs the owner's Chrome). board 20.97 to 20.44 % (steps 23.4 to 18.8 %); runs,
plan and data unchanged. Ratchet board 22 to 21.

G4 B6 (2026-12-25): the plan tab shows goals, epics and stories (goal rows
`◎ goal N`, epics indented one step, a `no goal` group), not the drawn epics and
roadmap. The demo plan has 2 goals and 5 epics. Plan 22.73 to 23.96 % (plan
pane 33.6 to 35.7 %), so the ratchet stays at 24, now 0.04 below it: the next
plan change that adds a row must raise it or bring the drawing up to date. The
drawing of the plan tab is not changed (needs the owner's canvas).

G4 B6, owner decisions of 2026-12-25: the group `no goal` stays (last, hidden
when empty); the Plan tab is keyboard only, with a short footer (48 columns:
`j/k · enter fold · space mark · m move · n goal`); `space` marks features, `n`
makes a goal with them (a `✓` on the row, `1 marked` in the status line). Plan
re-measured with this: 23.93 % (plan pane 35.6 %, was 23.96 / 35.7 %), ratchet
stays 24. The redraw of 2026-12-25 (next section) replaced
that drawing and lowered the ratchet.

## The plan tab redrawn

The owner asked for the redraw. The drawing is now what the layout builds: the
plan pane (60 %) with the tree milestone, feature, story (`no milestone` last,
the short footer, the `--demo` data) and the plan chat (40 %). The roadmap is
not built, so it left the tab; it is kept as its own artboard
(`Roadmap.dc.html`, page "Not built yet"). The canvas-only `chat hide` button
left the tab bar. Words on the data and feature tabs follow ADR-0020 (stories),
so those two references were exported again; board and runs did not change.

One deliberate difference from the pane: each story row has its level in the
build order (design Q9 A, "the slice DAG as levels, as `b42 feature` draws
it"). The pane does not print it.

These three PNGs are not the canvas's own export. The artboards were rendered
from the canvas's `Herdr.dc.html` by a local script (its `sc-for`, `sc-if` and
`{{ }}` only) in headless Chrome at 2x, and the herdr window cropped as
`scripts/look-refresh.py` does. Checked first on the unchanged canvas: it
differed from the plan, data, board and feature exports in at most 0.03 % of
pixels.

| Tab | Before (max) | Now | Ratchet |
| --- | --- | --- | --- |
| plan | 24.06 % (24.1) | 3.06 % | 4 (lowered; 24 on main) |
| data | 11.72 % (12) | 11.28 % | 12 unchanged |
| feature | 13.29 % (14) | 13.19 % | 14 unchanged |

Regions of plan: tab bar 0.6, rail 4.4, plan 0.3, plan-chat 7.2 (the chat's
text is Claude's, framed only).

ADR-0020 numbers (2026-12-25): the plan and feature drawings got the names `M1`,
`demo F20`, `F20.1 S1` (`demo F28`, `F28.1 fee-type`), and the pane now prints
each story's level, so the one deliberate difference above is gone. Exported the
same way. Plan 3.06 to 3.03 % (ratchet 4), feature 13.19 to 13.33 % (ratchet 14);
board, runs and data did not change.

Feature names in the reference column (2026-12-25): the board, runs and data
drawings say `demo F21` (`F30` in the containers list) where they said
`demo#21`; bugs and pull requests keep `#n`. The board and data references were
rendered as in "The plan tab redrawn". The runs reference was not: the canvas's
daemon log was redrawn after the last runs export, so only the pixels of the
renamed words were patched into the committed image. Measured: board 5.90 to
5.93 % (ratchet 6), runs 14.23 % (15), data 11.28 % (12), plan 3.03 % (4),
feature 13.25 % (14). No ratchet changed.

## The plan tab is the roadmap (F149)

The tab is now the drawing `PlanRoadmap.dc.html`: `roadmap` above,
`plan-selected` and `plan-chat` below.

`ASSUMPTION`: the reference `plan-tab.png` is not rendered from the drawing,
because the agent image has no browser. It is `plan-roadmap.png` (1422 x 942)
scaled 2x (nearest neighbour) and cropped to 2840 x 1880 from its top left
corner. Its text runs a little narrower than in the other references, so the
cells drift apart from left to right.

`ASSUMPTION`: the plan bound is reset openly from 4 to 40. Measured: 35.43 %
(tab bar 40.4, rail 7.4, roadmap 31.4, plan-selected 49.9, plan-chat 44.6).
What the drawing shows and the panes do not have yet:

- the requirements and the key buttons of `selected`, and the words on clicks
  in its hint line;
- the edges of the cards and the spacing by half rows.

Render the reference from the drawing and lower the bound when a browser is at
hand.

## The list `bugs` in the plan reference (F188)

The approved drawing `PlanRoadmap.dc.html` has no list `bugs`. The pane
`roadmap` now shows one below the milestone rows (arc42 05 "Plan tab"), and the
`--demo` data have three sample bugs.

`ASSUMPTION`: `plan-tab.png` gained the list from our own render, not from a
drawing. Grid rows 18 to 22 inside the frame of `roadmap` were copied from
`plan.impl.png`; every other pixel is as before. So the look test says nothing
about the design of these rows. It only notices when they change. A new export
of the drawing drops them until the drawing has the list.

Measured: plan 35.43 to 35.65 % (roadmap 31.4 %, plan-selected 51.2 %), bound
40 unchanged.
