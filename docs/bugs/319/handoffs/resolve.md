# Bug 319: resolve the conflict with main

## State

- Merged `origin/main` (52a4a05) into `bug/319` with a merge commit.
- One file was in conflict: `crates/b42-bug/src/ports.rs`. Both sides had
  added a method at the end of `IssueForge`: `close_once` (this fix) and
  `issue_closed` (main). Both are kept, each unchanged.
- `sched.rs` and `github.rs` merged without conflict. No test was changed.
- `b42-postgres` then `cargo nextest run --workspace --profile ci`:
  1607 passed, 4 skipped.

## Assumptions

- ASSUMPTION: `issue_closed` (main) and `closed_as` (used by this fix) stay
  separate, although they overlap; unifying them is not part of this merge.

## Owner answers

none

## Next

- Main's question withdrawal pass clears open questions of work whose issue
  is closed. This fix closes the issue only of an `accepted` feature, and the
  pass already counts that work as over. From reading the code; no test
  covers the two together.
