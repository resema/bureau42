# Handoff: story board-shown of feature #234, Test step

## State

- Added 10 failing tests in `crates/b42-board/tests/pause.rs`: five for the
  board, five for the inbox pane.
- They cover the board and Inbox parts of the demo scenarios "nothing new
  starts" and "resume". "From the board" belongs to story `board-key`, the
  deploy scenario to story `deploy`.
- Added stubs, bodies `todo!()`:
  - `crates/b42-board/src/db.rs`: `load_pause`.
  - `crates/b42-board/src/inbox.rs`: `InboxPane::set_pause`.
- `cargo nextest run -p b42-board -p b42 --profile ci`: 479 tests, 469
  passed, 10 failed (the new ones). The five inbox tests stop at `load_pause`,
  the five board tests find no pause line. After that run one assertion was
  narrowed (the long note on the board leaves out the `first:` line);
  `-p b42-board --test pause` was run again.
- Clippy was not run.

## Assumptions

- ASSUMPTION: both lines read as `Pause::text()`, `bureau42 is paused since
  <time>: <note>` (`no note` without one), with only spaces around it.
- ASSUMPTION: on the board the line is the second row, directly under the
  tabs; the `first:` line and the heading come after it.
- ASSUMPTION: a long note is cut to the pane's width with `…` and does not
  wrap, in both panes (arc42 08 "How it is shown").
- ASSUMPTION: the inbox pane also shows the line when it has no item.
- ASSUMPTION: in the inbox pane the line is above the selected item's header;
  its exact row is free.
- ASSUMPTION: after resume both screens are exactly as before the pause.
- ASSUMPTION: the interface is `db::load_pause(pool)`, giving
  `Option<b42_store::pause::Pause>`, and `InboxPane::set_pause` taking it.
  `load_board`, `load_inbox` and `set_data` keep their signatures.

## Owner answers

none

## Next

- The board tests go through `load_board`, `App::new` or `set_data`, and
  `render::frame_text`; how the pause travels in `BoardView` is free.
- No test reaches `main.rs`. Build must make `b42 inbox` read the pause at
  start and on every 2 s refresh, and hand it to `set_pause`. The refresh
  loop's load closure returns only items today, so `tui.rs` or `main.rs` needs
  a way to carry the pause too.
- `--demo` screens and the look test stay as they are.
