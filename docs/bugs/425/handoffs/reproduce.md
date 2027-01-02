# Reproduce #425: replay copy and unlinked items

## State

- Three tests fail, each because `classify` answers `Waits("no record makes
  this ... item a case")` once the lane has read the item's answer:
  - `b42-feature`, `shape.rs`:
    `bug425_an_answered_intent_item_keeps_its_case`
  - `b42-feature`, `cut.rs`:
    `bug425_an_answered_cut_item_keeps_its_case`
  - `b42-bug`, `lane.rs`:
    `bug425_an_answered_retry_item_keeps_its_case`
- `cargo nextest run -p b42-bug -p b42-feature --profile ci`: 582 tests, 579
  passed, these 3 failed. `cargo fmt --all --check` is clean.
- The run used `CARGO_HOME=/tmp/cargo-home`, because the default Cargo cache
  was not writable here.
- Part 1 of the bug (one judging for the pass and the replay) has no test.
  `crates/b42-auto/src/replay.rs` is not on the base of this branch, and a
  shared function changes no behaviour of the pass.
- The previous attempt failed CI without a test report. The new tests use only
  code that is on this branch.

## Assumptions

- ASSUMPTION: the replay learns what an answered item was about through
  `b42_auto::classify::classify`. A fix that keeps the thing on the item, or
  that keeps the record linked, then makes `classify` name the same case.
- ASSUMPTION: a fix that keeps the thing on the item writes it in the lane,
  when it raises the item or before it unlinks it. The tests use fake inboxes,
  so a write only inside the real inbox adapter would not make them pass.
- ASSUMPTION: a bug's retry stands for `retry` items. The retries of a feature,
  a story and an Accept step have no test of their own; the fix should cover
  them too.

## Owner answers

- Inbox 677 (Claude on the owner's behalf): `story/179/replay` (PR #427) merges
  first, the fix is built on `main` after that merge, and `replay.rs` is not
  copied into this branch.
- Inbox 678 (Claude on the owner's behalf): items unlinked before the fix are
  not replayed. They count as `not replayed` with the reason "unlinked before
  the fix". No test for the old rows beyond that count.

## Next

- Before the fix step: PR #427 must be on `main` and under this branch. The
  clone used here has no `replay.rs`.
- The fix has two parts that no test here covers: the shared judging function
  in `decide.rs`, called by the pass and `replay.rs`, and the replay's count of
  old items with the reason "unlinked before the fix" (Inbox 678).
