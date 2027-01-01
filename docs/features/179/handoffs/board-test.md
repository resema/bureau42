# Handoff: Test 179/board

## State

- `crates/b42-board/tests/auto.rs` holds 14 tests: the two banners, the `a`
  key with its time prompt, and the critical list with `k`, `u` and Esc.
- All 14 fail. The banner tests miss their text; those that press keys stop at
  the `todo!()` of `App::with_auto_writer`.
- Stubs: `crates/b42-board/src/auto.rs` (new: trait `AutoWriter` and
  `App::with_auto_writer`) and `crates/b42-board/src/lib.rs` (`pub mod auto;`).
- Ran `b42-board`, `b42` and `b42-acceptance`. Apart from the 14 new tests, all
  pass. `f141`, `f149` and `f209` passed only once `b42d` was built
  (`cargo build --workspace`).
- The demo's "`b42 auto on` without `--for` is refused" is built and tested in
  `crates/b42/tests/auto_cli.rs`; no board test repeats it.
- No test reaches the real writer in `crates/b42/src/main.rs`.

## Assumptions

- ASSUMPTION: `a` is free and is the key; `k` keeps, `u` undoes, Esc leaves the
  list without quitting. Up and down (`j`) still move the selection.
- ASSUMPTION: `<time>` is `YYYY-MM-DD HH:MM` in the host's time zone, as the
  pause shows it.
- ASSUMPTION: the count reads `2 decisions wait` or `1 decision waits`, and
  counts the critical decisions neither kept nor undone.
- ASSUMPTION: "until the list was opened" means opened after this period ended
  (`list_opened_at`, set by `review::list_opened`). Only an opening from an
  earlier period is tested as not counting.
- ASSUMPTION: the prompt takes a time as `--for` does (a number above 0 and
  `s`, `m`, `h` or `d`). Anything else, or nothing, calls no writer. Whether
  the line stays open then, and what the board says, is not tested.
- ASSUMPTION: the list is oldest first with the first entry selected, as the
  command prints it. It shows at least the question and the answer; `why` and
  `undo` are not tested.
- ASSUMPTION: `u` on a deploy changes nothing; whether the board refuses it or
  the writer's error does is open.

## Owner answers

none

## Next

- `App::with_auto_writer` takes an `AutoWriter` (`on(Duration)`, `off`,
  `keep`, `undo`), apart from the pause `Writer`, so existing writers stay.
- The board parses the typed time itself; `parse_time` of `b42` is private.
- In `main.rs` give the board a writer that calls `b42_auto::switch::on`, `off`
  and `review::keep`, `undo`. After `off`, call `review::list_opened` as
  `b42 auto off` does; the fake writer of the tests does so.
- `load_board` must bring the state of auto mode and the critical list; the
  tests name no field for them. Compare with the database's clock
  (`switch::is_on`). No test can tell that clock from the host's.
- `Pane::letters` must offer `a`, and in the list also `k` and `u`.
- After a write the next refresh shows the result; the tests refresh by hand.
- With auto mode never used the screen must stay as it is (look test).
- Tests set `TZ=Asia/Tokyo` and rely on nextest's process per test.
- The tool's Cargo home was not writable here; `CARGO_HOME=/tmp/cargo-home`
  worked.
