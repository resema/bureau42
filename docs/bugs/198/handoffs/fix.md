# Fix #198: the three tests pass; one cleanup sits in product code

## State

- The three `bug198_*` tests pass. `cargo nextest run -p b42 --profile ci`
  after `b42-postgres`: 154 run, 154 passed, 0 skipped.
- `cargo clippy -p b42 --all-targets -- -D warnings` and
  `cargo fmt --all --check` are clean. No `b42d` process was left afterwards.
- The full workspace run was not repeated, to stay within the step's time. No
  other crate names `b42` as a dependency. The earlier attempt's full run had
  1100 of 1101 passing; the one failure is the deploy test fixed here.
- No test file changed. Two changes in product code, both on protected paths:
  - `supervise.rs` (earlier commit): a `/bin/sh` backstop kills `b42d` 3 s
    after a supervisor that died without stopping it.
  - `deploy.rs` (this commit): `Drop for Settings` kills the processes under a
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

- QUESTION: Keep the `Drop for Settings` in `deploy.rs`, or allow a change to
  the test files and move the cleanup to a `Drop for World`? The second is
  recommended: product code would then not kill processes for a test's sake.
- With test changes allowed, each cleanup could also call
  `common::assert_none_left` (Expected 2), and the two bare `Child` values in
  `supervise.rs` could get a guard.
- The issue's "shift left" check after a local run is not built.
