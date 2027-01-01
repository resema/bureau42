# Fix of #425: handoff

## State

- Part 2 is fixed for `intent`, `cut` and `retry` items. Migration
  `0062_item_thing.sql` adds `thing_kind`, `thing_id` and `thing_story` to
  `inbox_items`. Triggers on `bugs`, `features`, `stories` and `accepts` fill
  them when a record unlinks an item. The lanes are unchanged.
- `classify` falls back to the kept thing when no record holds the item.
- The pass uses `classify_linked`, which has no fallback. It behaves as before
  and does not answer an open item that no record holds.
- The three `bug425_*` tests pass. No test file changed.
- The whole workspace passes: 2176 tests passed, 4 skipped.
- Part 1 is not finished. `crates/b42-auto/src/replay.rs` is not in this
  checkout, so no replay calls the shared judging. `judge`, `Verdict` and
  `Decision` in `decide.rs` are now `pub(crate)` so that it can.
- The count of items "unlinked before the fix" (Inbox 678) is not done, as it
  belongs in `replay.rs`. Those items have no kept thing, and `classify` leaves
  them with "no record makes this ... item a case".
- The preset `CARGO_HOME` was not writable, so tests ran with
  `CARGO_HOME=/tmp/cargo-home`.

## Assumptions

- ASSUMPTION: "Claude on the owner's behalf" answers (Inbox 677, 678) are the
  owner's, as they do not name bureau42.
- ASSUMPTION: an open item that no record holds must stay with the owner.
- ASSUMPTION: the replay classifies with `classify` and then calls `judge`.
  Its real needs (for example the once-only limits of a period) are unknown
  here.

## Owner answers

- Inbox 677: `story/179/replay` (PR #427) merges first, the fix is built on
  `main` after that, and `replay.rs` is not copied into this branch.
- Inbox 678: items unlinked before the fix are not replayed. They count as
  "not replayed" with the reason "unlinked before the fix".

Inbox item 699:

```text
Question:
PR #427 (`replay.rs`) is not in this checkout, against Inbox 677. Should the rest of #425 (the replay calls `judge`, and the count of items "unlinked before the fix") be done in a further step once it is on `main`?

Answer:
Claude on the owner's behalf: yes, finish #425 in the next step of this bug, not in a new bug. PR #427 is already on main: merged 20:58 UTC as de6ac66 (also the live build), and crates/b42-auto/src/replay.rs is on origin/main. This branch (bug/425) was cut before that, so first merge origin/main into it. Then: (1) make replay.rs call classify and judge from decide.rs and remove its copy of the steps; (2) add the reason 'unlinked before the fix' and count those items as the answer to Inbox 678 said (they count, they are not replayed). Keep the pass on classify_linked. Migration: main already has 0062_rate_limit.sql (#428), so renumber yours to the next free number (0063_item_thing.sql). It is a protected path; the merge goes to the owner.
```

## Next

- The migration is on a protected path, so the merge needs the owner's word.
- After PR #427 is on `main`: make `replay.rs` call `classify` and `judge`,
  remove its copy of the steps, and add the reason "unlinked before the fix".
- QUESTION: PR #427 (`replay.rs`) is not in this checkout, against Inbox 677.
  Should the rest of #425 (the replay calls `judge`, and the count of items
  "unlinked before the fix") be done in a further step once it is on `main`?
