# Reproduce #448: a merged fix ends 'dropped' on an unrelated red main

## State

- Reproduced. Added `crates/b42-bug/tests/bug448.rs` with two tests. In both,
  the fix is merged and main's CI is red only on `tests.test_other::test_c`,
  which the fix did not add or change.
- `bug448_red_main_on_an_untouched_test_offers_a_rerun_and_ends_done_when_green`
  fails: the Inbox item offers only `["drop"]`.
- `bug448_dropping_after_a_red_main_does_not_hide_that_the_fix_is_merged`
  fails: the bug stays `exception` with detail `dropped`, though `merge_sha`
  is set.
- Ran `cargo nextest run` with `--profile ci --no-fail-fast` for `b42-bug`,
  `b42`, `b42-board`, `b42-acceptance`, `b42-feature`, `b42-wire`, `b42d` and
  `b42-queue`, after `cargo build --workspace`: 1528 run, 1526 passed, 2
  failed (the new ones).
- `/home/claude/.cargo` was not writable, so the cargo commands ran with
  `CARGO_HOME=/tmp/cargo-home`.
- The product code is unchanged.

## Assumptions

- ASSUMPTION: the new option is named `rerun` or `retry`. The first test
  accepts either.
- ASSUMPTION: "live" needs no check of its own in the lane. The tests treat
  green CI on main after the rerun as enough for `done`.
- ASSUMPTION: a dropped bug carries "fix merged; dropped after a red main" in
  its `detail`. The second test also passes if the bug ends `done` instead.
- ASSUMPTION: the `drop` on Inbox 697 that the issue describes, given on the
  owner's behalf, is not an owner answer and decides nothing here.

## Owner answers

none

## Next

- The existing test `sys8_red_main_after_the_merge_offers_only_drop`
  (`crates/b42-bug/tests/lane.rs`) is red on `tests.x::test_y`, which its fix
  did not touch, and asserts that `drop` is the only option. It contradicts
  this bug, so the fix has to change it. A red main on the fix's own test
  (`test_zero_discount`) would keep its meaning.
- The rerun should call `CodeHost::restart_ci` for the merge commit. No test
  checks that call: the fake does not record it. The fix step should cover
  it, and also that the old red result is not read again as the rerun's.
- `Bug::dropped()` (`store.rs`) and the query in `b42-board/src/db.rs` match
  the detail `dropped` or `dropped: ...`. A new detail text must still count
  as dropped in both.
- No test covers what the board shows, or bug #403, which is already stuck.
- The flaky test itself is #440.
