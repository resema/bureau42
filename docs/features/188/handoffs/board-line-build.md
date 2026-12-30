# Build board-line of #188: handoff

## State

- `b42 board` shows the chosen bug on the free row under the tabs, in yellow,
  cut to the pane. Without a choice that row stays empty.
- `db::load_board` fills the new field `BoardView::first`; `demo::board` sets
  it to `None`. Control characters are removed from the whole line.
- The words of the line:
  - `first: demo#2` with nothing to wait for
  - `…, waits for the plan window (frees HH:MM)`
  - `…, waits for CI of the bug's test` (the same form for another bug's step)
  - `…, pu cannot be read: <why>`
  - every other wait: `…,`, a space and the words of `first.rs`
- `cargo nextest run --workspace --profile ci`: 1283 passed, 3 skipped.
  `cargo fmt --all --check` and clippy on `b42-board` are clean.
- No test was changed.
- The demo "the board names it until it starts" is not proven here; the story
  leaves it to `start-key`.

## Assumptions

- ASSUMPTION: for an unreadable usage the board says `pu cannot be read`, not
  the words of `first.rs` (`the plan usage cannot be read`). The test
  `f188_the_board_line_is_cut_to_the_pane` needs the first word of the reason
  to show at 40 columns, which the longer words push out of the pane.
- ASSUMPTION: a plan window without a reset time keeps the words of `first.rs`
  (`the plan window has no room beside the runs in flight`).
- ASSUMPTION: with nothing to wait for the line is only the bug's name.
- ASSUMPTION: an error while reading the choice or its wait, a bad plan window
  setting too, fails the board load like the other reads. It can only come
  from the wait when there is a choice.

## Owner answers

none

## Next

- QUESTION: is `pu cannot be read: <why>` good enough? The other way is to keep
  `the plan usage cannot be read` and change the 40 column case of the test,
  which now rules those words out.
- While there is a choice, each board load calls `first::waits_for`, which
  takes the plan window's lock for a moment.
