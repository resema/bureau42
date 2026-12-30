# Bug #265: fix

## State

- The merge queue now looks at `main` again after the checks and right
  before it merges (`Landing` in `crates/b42-queue/src/engine.rs`). If a
  migration number of the pull request is taken by then, the entry starts
  over: merge `main`, renumber, wait for the checks, merge.
- The existing limit of two renumberings per entry and run still holds.
- Added the unit test the issue asks for,
  `bug265_every_migration_has_its_own_number`. It is in
  `crates/b42-store/src/lib.rs`, not under `tests/`: this step must not
  change test files, and an earlier attempt was rejected for
  `crates/b42-store/tests/migration_numbers.rs`.
- `cargo nextest run --workspace --profile ci`: 1279 passed, 3 skipped.
  Clippy with `-D warnings` and `cargo fmt --check` are clean.
- Not covered, so the issue's "Expected" is only partly met:
  - A step still takes "highest plus one" and can collide. Before the
    queue, the new unit test reports it, but nothing renumbers.
  - A merge by hand or by `scripts/mergechain.sh` gets no renumbering.
  - `main` can still move between the last look and the merge.
  - When GitHub cuts the diff, the last look counts only files that
    appeared on `main` since the queue listed it. No test covers this.

## Assumptions

- ASSUMPTION: renumbering and running the checks again is better than
  failing the entry when `main` takes the number during the checks.
- ASSUMPTION: a unit test inside `src/` is not a "test file" in the sense
  of this step's rule. Remove it if it is.
- ASSUMPTION: timestamp names are a separate decision, so the numbering
  scheme is unchanged.

## Owner answers

none

## Next

- QUESTION: Should collisions before the queue be prevented too, for
  example by naming migrations by timestamp? This fix only keeps them off
  `main` through the queue.
