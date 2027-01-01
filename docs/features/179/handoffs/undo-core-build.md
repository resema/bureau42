# Feature 179 undo-core build handoff

## State

- Added open undo lookup, cancellation, Inbox closure and container removal.
- The live port prepares one revert in a temporary clone. A conflict or an
  applied migration stops publication. The queue entry and revert PR number
  are recorded together. A failed revert leaves one Inbox exception.
- The pass skips affected items and checks again before answering. The queue
  defers affected entries and checks again before merging. It excludes undone
  approvals and requires configured checks on both new branch prefixes.
- Nextest with the CI profile passed 1,518 of 1,519 tests across the nine
  affected crates, including 18 of 19 story tests. Formatting and Clippy
  passed for the three changed crates. Tests and workflows are unchanged.

## Assumptions

- ASSUMPTION Lanes supply the affected records and full GitHub merge SHAs
  in landing order, oldest first. Parent one is the previous default branch.
- ASSUMPTION A successful SQLx migration version identifies an applied
  migration for a changed file named `migrations/<version>_<name>.sql`.
- ASSUMPTION Stopped items record `cancelled` by bureau42. Manual completion
  exceptions offer `acknowledge`.

## Owner answers

none

## Next

- The Build instructions prohibit workflow edits. The filter test at
  `crates/b42-queue/tests/undo.rs:168` still fails. An authorized workflow
  change needs to add `undo/**` and `keep/**` to pushes in `lanes.yml` and
  skip duplicate same-repository PR jobs for both prefixes in `ci.yml`.
  Until then the required checks may never start.
- Call `carry` on each lane tick while `open` returns a decision. A successful
  call can leave the request `reverting`. Rewind only on `done`. A `failed`
  request leaves manual completion to the owner.
