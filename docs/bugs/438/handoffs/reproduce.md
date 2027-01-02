# Bug #438: reproduce

## State

- Added one failing test to `crates/b42-feature/tests/undo.rs`:
  `bug438_undo_that_takes_a_feature_out_of_accepted_reopens_its_issue`.
- It takes an `accepted` feature with a merged Accept pull request (#63) and
  a closed issue, undoes its `cut` decision and merges the revert.
- The revert holds #63 and the feature goes back to `cut`. The test then fails
  at its last assertion: `closed_as` is `Some(Completed)`, expected `None`.
- The issue asks to undo a story. `main` has no story undo: `story.rs` and
  `accept.rs` carry out none, and F179.15 undo-story is not merged here. The
  test uses the feature lane's `cut` undo, which takes a feature out of
  `accepted` today.
- Ran the tests of `b42-feature`, `b42`, `b42-board`, `b42-acceptance`,
  `b42-wire` and `b42d`: 1263 run, 1262 passed, 1 failed (the new test).
- `cargo fmt --all --check` is clean.
- The bug is not fixed.

## Assumptions

- ASSUMPTION: the `cut` undo is a fair stand-in for the story undo the issue
  names, since both take a feature out of `accepted`.
- ASSUMPTION: the fix reopens the issue through `IssueForge`, and the test's
  fake forge (`b42_bug::fakes::Fake`) implements that call so that
  `closed_as` then returns `None`. The test does not name the new call.
- ASSUMPTION: "Claude on the owner's behalf" signs the issue text; it is not
  read here as an owner answer.

## Owner answers

none

## Next

- `b42_bug::ports::Undo::reopen_issue` exists already and the fake and the bug
  lane use it. The missing call is on `IssueForge`, or the feature lane needs
  a way to reach the existing one (`UndoHost` has none).
- `IssueForge` has implementors in `b42-wire` (`github.rs`), the fakes and
  several tests. A new method without a default body must be added to each.
- The test covers a revert that merged. It does not cover an undo of an
  accepted feature where nothing was merged.
- The story undo of F179.15 needs the same call once it is on `main`.
- To run Cargo in this container, `CARGO_HOME` had to point to a writable
  directory (`/tmp/cargo`); `/home/claude/.cargo` is not writable.
