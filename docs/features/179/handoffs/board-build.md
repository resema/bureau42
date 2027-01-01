# Handoff: Build 179/board

## State

- `b42 board` shows the two auto mode banners, `a` switches off or asks for a
  time and switches on, and after switching off it shows the critical list
  with `k`, `u` and Esc. `b42-board/src/auto.rs` holds the logic.
- `crates/b42/src/main.rs` gives the board its real writer, which calls the
  functions of `b42 auto`.
- `cargo nextest run -p b42-board --profile ci`: 281 passed, 0 skipped. The 14
  tests of `tests/auto.rs` are among them.
- `cargo clippy -p b42-board -p b42 --all-targets -- -D warnings` and
  `cargo fmt --check` for both are clean.
- Not run: the tests of `b42` and `b42-acceptance`, on the note below. CI runs
  them. No test reaches the real writer in `main.rs`.
- No test file changed. Nothing was pushed.

## Assumptions

- ASSUMPTION: the assumptions in `board-test.md` hold.
- ASSUMPTION: the note on the failed runs, "Claude on the owner's behalf:
  retry", asks to keep to the story's paths and to run only `b42-board` tests
  before CI. Its "push" was not followed, as this step must not push.
- ASSUMPTION: the ended banner also shows with `0 decisions wait`, until the
  list was opened.
- ASSUMPTION: a refused time closes the prompt and the footer says what a time
  is.
- ASSUMPTION: in the list only `k`, `u`, the arrows, `j`, Esc and `q` act.
  `k` is keep there, so up is the arrow key.
- ASSUMPTION: every entry shows its question and answer in full, and whether
  it offers undo. The selected one also shows `why` and `undo`.
- ASSUMPTION: `u` on a deploy is refused by the writer (`review::undo`), and
  the board shows that error.
- ASSUMPTION: a kept or undone decision leaves the list at once.
- ASSUMPTION: `b42 board --demo` shows no auto mode, and `a` only opens the
  prompt there. Nothing is stored.

## Owner answers

none

## Next

- The time parser exists twice: `parse_time` in `b42/src/auto.rs` is private
  and outside this story's paths, so `b42-board/src/auto.rs` has its own. A
  later change could move one into `b42-auto`.
- The board opens the list only after switching off. After the time ran out,
  the owner reads it with `b42 auto review`, which ends the banner.
- If `list_opened` fails right after `off` in `main.rs`, auto mode is off, the
  board says `switch off failed` and shows no list. `b42 auto review` shows it.
