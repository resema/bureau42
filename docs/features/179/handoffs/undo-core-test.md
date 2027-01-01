# Feature 179 undo-core test handoff

## State

- Added failing integration tests in `crates/b42-auto/tests/undo.rs`,
  `crates/b42-wire/tests/revert.rs` and `crates/b42-queue/tests/undo.rs`.
  The tests cover stopping the work, open-undo guards, one protected revert
  pull request for multiple merges, and each terminal failure. They also
  cover required checks on `undo/` and `keep/`, their CI triggers, and a fresh
  owner prompt for an unchanged diff after undoing bureau42's approval.
- Added compile-only stubs in `crates/b42-auto/src/undo.rs` and
  `crates/b42-wire/src/revert.rs`. Exported the stub module in
  `crates/b42-wire/src/lib.rs`.
- With `b42-postgres` and the Nextest `ci` profile, all 19 new tests
  compiled and failed at a stub or at a missing behavior assertion.
  The broader affected-crate run passed all 1,500 existing tests.
- The supplied checkout was on local `main` at `967a234`, with no story
  branch. The requested commit is local on the current branch.

## Assumptions

- ASSUMPTION The lane supplies the affected queue entry, Inbox items, running
  container name and recorded merges to the shared undo code. The merges are
  passed in landing order, oldest first. Their recorded merge SHAs are the
  Git input, including for a merge commit with two parents.
- ASSUMPTION The live revert port can use the lane's GitHub adapter,
  repository reference and Postgres pool. Successful entries in
  `_sqlx_migrations` identify migrations that already ran.
- ASSUMPTION An undo request invalidates approval independently of the review
  marker. The queue regression creates an undo through review, then varies
  the request's state and clears the review marker to exercise that lookup.
- ASSUMPTION Undo can be requested while the queue waits for CI or while the
  pass runs the deciding agent. Both must check again before acting.

## Owner answers

none

## Next

- Implement the shared port and persist the revert PR before watching the
  queue. The same request is ticked repeatedly in the protected revert test.
- The failure tests supply the queue's existing failed state and diagnostics.
  They expect the undo to end, preserve the original merge, and raise one
  open Inbox exception that identifies the reason.
- The preparation failure tests check that cancellation, Inbox closure and
  container removal have taken effect when the revert port is called.
- Extend both workflow filters together. The queue must pass configured
  check names for the new branches and require owner approval on protected
  paths. Earlier approval lookup must use the existence of the undo row.
- The local Git tests check the published branch and pull request. The queue
  uses a fake forge to exercise the owner's approval and simulate merging.
  The lane-specific rewind and re-asking are covered by the later stories.
