# Fix of #425: handoff

## State

- Both parts of #425 are done on this branch.
- `replay.rs` classifies with `classify` and judges with `judge` of
  `decide.rs`. Its copy of the steps and of the gate is removed.
- `judge` takes a `Purpose`. `Pass` does what it did before. `Replay` leaves
  out the undone and once-only checks and the two reads of the head, and judges
  a marked question without a rule over files.
- `Verdict::Later` now says why. The pass ignores the reason. The replay reports
  a refused run as not judged, as before.
- The pass still uses `classify_linked`.
- The one gate asks for a note with the answer `answer`, as the replay's copy
  did. It also cleans and cuts the replay's texts, as it does for the pass.
- An `intent`, `cut` or `retry` item with no record and no kept thing is not
  replayed, with the reason "unlinked before the fix".
- The report counts the items not replayed per case, for example
  `not replayed: 4 (cut 1, intent 1, retry 2)` (Inbox 665, 678).
- `0065_item_thing.sql` is unchanged.
- New tests in `crates/b42-auto/tests/replay.rs`, added lines only: an old
  unlinked item, an item unlinked after the fix, and a refused run.
- `cargo nextest run --profile ci` with `-p` for `b42-auto`, `b42`,
  `b42-acceptance`, `b42-board`, `b42-bug`, `b42-feature`, `b42-wire`, `b42d`
  and `b42-queue`: 1655 tests passed, none skipped. This includes the three
  `bug425_*` tests named as failing.
- Clippy (`-D warnings`) on `b42-auto` and `cargo fmt --all --check` pass.
- The preset `CARGO_HOME` was not writable, so Cargo ran with
  `CARGO_HOME=/tmp/cargo-home`.

## Assumptions

- ASSUMPTION: "Claude on the owner's behalf" notes and answers are the owner's,
  as they do not name bureau42.
- ASSUMPTION: every `intent`, `cut` or `retry` item with no record and no kept
  thing was unlinked before the fix. The database cannot tell it from an item
  that no record ever held.
- ASSUMPTION: an open item that no record holds must stay with the owner.

## Owner answers

- Send-back of the pull request: make `replay.rs` use `classify` and `judge`
  with no second gate, add the reason "unlinked before the fix" with a test,
  and keep `0065_item_thing.sql` as it is.
- Inbox 665: print the count of items not replayed per case.
- Inbox 677: `story/179/replay` (PR #427) merges first, and `replay.rs` is not
  copied into this branch.
- Inbox 678: items unlinked before the fix are not replayed. They count as
  "not replayed" with the reason "unlinked before the fix".
- Inbox 699: finish #425 in this bug and keep the pass on `classify_linked`.

## Next

- The change touches protected paths (`crates/b42-auto/**` and the migration),
  so the owner approves them on the new head.
