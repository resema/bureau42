# Handoff: story board-limits, Test step

## State

- New file `crates/b42-board/tests/limits.rs` with 8 tests. No stubs and no
  other change.
- All 8 fail because `b42 board` draws no limits. The other 223 tests of
  `b42-board` pass. Clippy on `b42-board` passes.
- The tests use only `db::load_board`, `model::App` and `render::frame_text`,
  so Build is free in how the data are held and laid out.
- They cover: both limits on screen (the acceptance demo scenario, board part),
  a narrow pane (40 columns), no daily budget, a used-up day and month, a full
  5 h window (also with `usage_limit_percent`), a full 7-day window and a hit
  Claude usage limit.
- The `--demo` board drawing nothing is true today, so no test was added for
  it; the look test holds it.

## Assumptions

What the tests require of the drawing (they read the frame at 30 rows, in the
default "needs you" view, with spaces and line breaks collapsed):

- ASSUMPTION: a full limit is marked with the words `runs wait`, as in the cost
  pane. The mark is drawn after its limit's figure and before the next limit's
  figure. A limit with room has no such words.
- ASSUMPTION: the words `claude` and `codex` (any case) are on the board.
- ASSUMPTION: Claude's share is written `23%` or `23 %`.
- ASSUMPTION: a budgeted spend is written `$1.25 of $10.00`, with `month` or
  `today` before it (after any other limit's figure). Without a daily budget
  the day is written `today $1.25`.
- ASSUMPTION: the spend is counted as in the cost pane: a run in flight and a
  run of last month are not in it.
- ASSUMPTION: at 40 columns no figure and no mark is cut.
- ASSUMPTION: the limits need to show only in the default view. Whether the
  `running` and `shipped` views show them is not tested.
- ASSUMPTION: the reset time of Claude's window is not required on the board.
- ASSUMPTION: what the board says without a usage reading, or after a failed
  read, is not tested; the spec does not say.

## Owner answers

none

## Next

- Run `cargo nextest run -p b42-board --profile ci --test limits`.
- `db::load_cost` already reads the window with `usage::plan_window` and the
  Codex figures with the private `codex` function in `db.rs`.
- `BoardView` derives `Default`; the demo board must carry no limits.
