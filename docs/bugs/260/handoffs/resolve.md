# Bug 260: resolve the conflict with main

## State

- Merged `origin/main` (0d1c289) into `bug/260` with a merge commit.
- One file was in conflict: `crates/b42-wire/src/github.rs`. Both sides added
  a test at the same place in `mod tests`. Both tests are kept:
  `bug260_only_the_owners_rename_is_taken_over` and
  `bug210_another_accounts_rename_after_the_label_counts`.
- `docs/requirements/system.md` merged without a conflict.
- No product code was changed by hand, and no test was changed.
- `cargo nextest run --workspace --profile ci`: 1581 passed, 4 skipped.
- `cargo fmt --all --check` passes. `cargo clippy --workspace --all-targets
  -- -D warnings` finishes; Cargo prints unused-dependency warnings for the
  manifests of `b42-auto` and `b42-bug`.

## Assumptions

- ASSUMPTION: the fix's own rename check (`title_by_owner`) stays as it was,
  although main now checks renames too (#210). Changing it is more than a
  conflict resolution.

## Owner answers

none

## Next

- Main's #210 makes `open_features` leave out an issue whose title another
  account renamed after the label was set. The fix's `title_by_owner` overlaps
  with that.
- The two differ in one case, found by reading the code and not covered by a
  test. Another account renames the issue of a recorded feature, then the
  owner removes and sets the label again to accept it. The listing accepts the
  issue and the body is taken over, but `title_by_owner` looks only at the
  latest rename, so the feature keeps the old title until the owner renames
  the issue.
- A possible follow-up is to drop `title_by_owner` and rely on the listing.
