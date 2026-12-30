# Fix #198: the three tests pass; one cleanup sits in product code

## State

- **The merge conflict with `main` is not resolved.** The merge queue ended
  `Failed: conflict with main`. This clone is shallow and holds only
  `bug/198`; `git fetch origin main` failed for lack of credentials. The
  conflicting files are not known.
- The three `bug198_*` tests pass on this branch. `cargo nextest run
  --workspace --profile ci` after `b42-postgres`: 1101 run, 1101 passed,
  1 skipped.
- `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo fmt --all --check` are clean. No `b42d` process was left after the
  test run.
- This attempt changed only this handoff. No test file changed. The fix has
  two changes in product code, both on protected paths:
  - `supervise.rs`: a `/bin/sh` backstop kills `b42d` 3 s after a supervisor
    that died without stopping it.
  - `deploy.rs`: `Drop for Settings` kills the processes under a
    `home` that is in the temporary folder and no longer exists, and their
    children.
- The `deploy.rs` change exists only for the tests. It works in the deploy test
  because `World` drops its temporary folder before its `Settings`. A live home
  exists and is not in the temporary folder, so it is left alone.
- No test ran the live case (a home that exists or is not temporary).
- There is no Docker here: the older container tests in `deploy.rs` returned
  early, so their PASS proves nothing.
- Not covered:
  - A killed test process runs no `Drop`.
  - A process whose command line does not name the home, once its parent is
    gone, such as the `exec sleep 600` of the `silent` build.
  - Expected 2: the test cleanups do not all check for leftovers.

## Assumptions

- ASSUMPTION: the owner accepts the supervisor change, since `b42d` already
  means to stop when its supervisor is gone.
- ASSUMPTION: the owner accepts test cleanup in product code for now, as the
  only way found to pass without changing a test file.
- ASSUMPTION: 3 s is enough for a real `b42d` to end by itself, and its process
  id is not reused in that time.
- ASSUMPTION: "without changing any test file" covers everything under
  `crates/*/tests/`.
- ASSUMPTION: the observed leftover came from `deploy.rs`, as the reproduce
  handoff argues.
- ASSUMPTION: it was run on Linux only and behaves the same on macOS.

## Owner answers

none

## Next

- Before the next merge attempt, rebase `bug/198` onto `main` in a clone that
  has `main`, resolve the conflict and run the full tests again.
- QUESTION: Keep the `Drop for Settings` in `deploy.rs`, or allow a change to
  the test files and move the cleanup to a `Drop for World`? The second is
  recommended: product code would then not kill processes for a test's sake.
- With test changes allowed, each cleanup could also call
  `common::assert_none_left` (Expected 2), and the two bare `Child` values in
  `supervise.rs` could get a guard.
- The issue's "shift left" check after a local run is not built.
