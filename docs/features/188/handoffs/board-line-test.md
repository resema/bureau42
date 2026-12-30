# Test board-line of #188: handoff

## State

- `crates/b42-board/tests/first_line.rs` has 6 tests: the line with the plan
  window, with CI and with nothing to wait for, no line once the choice is
  deleted, control characters lost, and the line cut to the pane.
- They load with `db::load_board` and draw with `render::frame_text`. No stub
  and no new API was needed.
- All 6 fail: the screen has no line that starts with `first:`.
- The demo "the board names it until it starts" has no test here; the story
  leaves it to `start-key`. The `--demo` data get no new test, as they stay as
  they are.

## Assumptions

- ASSUMPTION: the plan window line is exactly the spec's example,
  `first: demo#2, waits for the plan window (frees HH:MM)`. This is not the
  `Display` text of `Wait::PlanWindow`, so the board words this wait itself.
- ASSUMPTION: the CI line is `first: demo#2, waits for CI of the bug's test`,
  that is `waits for` and the words of `Wait::Ci`.
- ASSUMPTION: with nothing to wait for the line starts with `first: demo#2`
  and names no wait. The rest of its words are free.
- ASSUMPTION: for an unreadable usage the line starts with `first: demo#2` and
  ends with `cannot be read: <why>`. What stands between is free.
- ASSUMPTION: "loses control characters" means they are removed, not replaced
  by a space: `no\x07 cl\x1bau\r\nde\t` reads `no claude`.
- ASSUMPTION: "cut to the pane" is the cut of `render::clip`: one line that
  ends in `…`, with no wrapping.
- ASSUMPTION: "under its tabs" is any row below the tabs and above the heading
  of the view. Leading spaces are free.

## Owner answers

none

## Next

- `load_board` needs the choice (`first::read`) and `first::waits_for` with
  `usage::window_pu_from_env()`, and `BoardView` needs a field for the line.
  `demo.rs` then sets that field to none.
- `ratatui` may already drop control characters when it draws. Clean the text
  anyway, as the spec asks.
