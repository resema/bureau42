# Handoff: story board-limits, Build step

## State

- `b42 board` draws Claude's plan window and the Codex spend of this month and
  of today above the footer, in all three views. A limit that makes runs wait
  ends in `(runs wait)`, in bold red. Narrow panes wrap these lines.
- `BoardView.limits` is `None` in the `--demo` data, so nothing is drawn there.
- `db::load_board` uses the same `usage::plan_window` and Codex read as the cost
  pane. `tests/db.rs` and all other tests are unchanged.
- The tests of `b42-board`, `b42` and `b42-acceptance` passed (465 of 465) in
  two full runs in a row, after `cargo build --workspace`. An earlier run
  stopped on a failure that was cut from the output, so which test failed is
  not known. Clippy and `cargo fmt --check` passed.

## Assumptions

- ASSUMPTION: the 7-day share is shown whenever the reading has one.
- ASSUMPTION: Claude's line is also marked when the usage could not be read,
  as in the cost pane. With no reading and no failed read it says `not read`
  without a mark.
- ASSUMPTION: reset times are left out; the spec asks only which limit holds.
- ASSUMPTION: a budget is marked when the spend alone reaches it, as in the
  cost pane. Runs in flight are not counted.
- ASSUMPTION: a low pane keeps one row of the list and cuts the limit lines
  from the bottom.
- ASSUMPTION: a settings file or usage read that fails makes the whole board
  load fail, as it does the cost pane.

## Owner answers

none

## Next

- The limit lines take 3 rows (more when they wrap) from the list.
