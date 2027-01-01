# Handoff: reproduce #419

## State

- Added five tests at the end of `crates/b42-auto/tests/undo.rs`, one per
  lane: bug, feature, story, Accept and decision. Each one does this:
  bureau42 answers, the owner undoes, `carry` ends the undo as `done`, the
  item is raised again and the pass runs.
- All five fail the same way: the pass answers the raised item again
  (`retry`, `approve` or `A`).
- Once fixed, each test also expects an `auto_left` row whose reason contains
  `undo` or `undid`, and that the owner's answer is then taken.
- Ran `cargo nextest run -p b42-auto --profile ci`: 108 tests, 103 passed and
  only the five new ones failed. Clippy on the crate's tests finished without
  errors. No other crate was changed or tested.
- No product code was changed.
- The default cargo cache is not writable here, so the runs used
  `CARGO_HOME=/tmp/cargo-home`.

## Assumptions

- ASSUMPTION: the item stays the owner's in later periods of auto mode too,
  not only in the period of the undone decision.
- ASSUMPTION: the three retry lanes (bug, story, Accept) have to switch auto
  mode off and on to show the bug. Within the same period the once-only retry
  limit already leaves the item, with the reason `it was retried once
  already`, which does not name the undo.
- ASSUMPTION: the items are inserted as the lanes would leave them; the tests
  do not run the lanes, the queue or `b42-wire`.
- ASSUMPTION: a reason that says `undid` names the undo as well as one that
  says `undo`.

## Owner answers

none

## Next

- The tests need the pass (or `classify`) to look at undos of the thing in
  any state, not only the open ones that `undo::open` finds.
- `crates/b42-wire/src/decisions.rs` already writes an `auto_left` row (`the
  owner undid a decision on it`) when it raises a question again on the same
  pull request. That row holds for the current period only.
- Not tested: an undo that ended as `failed`, and another case of the same
  thing (for example a `cut` item after an undone `intent`). The fix step
  should decide both on purpose.
- `crates/b42-auto/**` is a protected path, so the change asks the owner
  before it merges.
