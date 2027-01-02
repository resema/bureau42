# Fix of #425: conflict resolved

## State

- Merged `origin/main` (30e8de9) into `bug/425` with a merge commit.
- One conflict, `Decision` in `crates/b42-auto/src/decide.rs`. It keeps the
  `pub(crate)` fields of the fix and the doc comment on `head` from main.
- Main has `0062_rate_limit.sql`, so the fix's migration is now
  `0065_item_thing.sql` (Inbox 699). The comment in `classify.rs` says 0063.
- The test command passes: 2218 tests passed, 4 skipped. The preset
  `CARGO_HOME` was not writable, so it ran with `CARGO_HOME=/tmp/cargo-home`.
- Bug #425 is not finished. `replay.rs` is on this branch now, but it still has
  its own copy of the steps and of the gate. It does not call `judge`.
- The reason "unlinked before the fix" (Inbox 678) is not added. `replay.rs`
  still says "no record holds it any more".
- `replay.rs` calls `classify`, which now falls back to the kept thing. The
  `bug425_*` tests check `classify`, not a replay of such an item.

## Assumptions

- ASSUMPTION: "Claude on the owner's behalf" answers (Inbox 677, 678, 699) are
  the owner's, as they do not name bureau42.
- ASSUMPTION: this step is the merge only. The two code changes that Inbox 699
  lists after the merge are left for a further step.

## Owner answers

- Inbox 678: items unlinked before the fix are not replayed. They count as
  "not replayed" with the reason "unlinked before the fix".
- Inbox 699: finish #425 in this bug. Merge `origin/main` first, keep the pass
  on `classify_linked`, and renumber the migration to `0065_item_thing.sql`.

## Next

- Merging this branch as it is does not close #425. Still open (Inbox 699):
  make `replay.rs` call `classify` and `judge` and remove its copy of the
  steps; add the reason "unlinked before the fix".
- The two are not a plain swap. `replay.rs` also judges marked questions, skips
  the `undone` and once-only checks of `judge`, and reports a refused run as
  not judged, where `judge` returns `Later`.
- The migration is on a protected path, so the merge needs the owner's word.
