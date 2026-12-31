# Handoff: reproduce #380

## State

- Reproduced. Three new tests fail, one for each way a test starts
  `b42 supervise`. Each runs the test binary again as a helper, kills the
  helper with SIGKILL, and finds supervisor and `b42d` alive 10 s later:
  - `bug380_a_killed_supervise_test_leaves_nothing_running` in
    `crates/b42/tests/supervise.rs`
  - `bug380_a_killed_observer_test_leaves_nothing_running` in
    `crates/b42/tests/observer_supervise.rs`
  - `bug380_a_killed_test_binary_leaves_no_supervise_and_no_b42d` in
    `crates/b42-acceptance/tests/f141.rs` (real `b42 up` and real `b42d`)
- Each red test kills what it found. A `ps` after the run showed none left.
- Shared helper code for the first two is in `crates/b42/tests/common/mod.rs`.
  In `f141.rs`, `Owner::new` now calls a new `Owner::on`, so that the outer
  test can own the helper's database schema.
- `cargo nextest run -p b42 -p b42-acceptance --profile ci --no-fail-fast`:
  323 tests, 320 passed, only the three new tests failed. No other crate
  depends on these two.
- `cargo clippy -p b42 -p b42-acceptance --tests` is clean, and `cargo fmt`
  was applied. After formatting, only the three new tests were run again.
- The bug is not fixed.

## Assumptions

- ASSUMPTION: the leaked processes of 13:49 came from `f141.rs`. The `b42`
  tests named in the report start a fake shell `b42d`, which opens no database
  connection; `f141.rs` starts the real one. I did not see the leaked
  processes.
- ASSUMPTION: 10 s is what "a few seconds" means.
- ASSUMPTION: the helper starts `supervise` through each file's own harness,
  so a fix in the harness or in the product can turn the tests green.

## Owner answers

none

## Next

- A parent-death check in `b42 supervise` alone does not fix `f141.rs`. There
  the parent is the shell of the fake herdr server, which outlives the test
  binary. That server loops while `herdr.sock` exists, so it has to notice
  that the test is gone, or `supervise` has to watch the test itself.
- A stdin-close fix needs the harnesses to pipe stdin: `supervise.rs` inherits
  it (null in the helper), `observer_supervise.rs` sets it to null.
- `supervise` runs in the owner's daemon pane in production. A new reason to
  stop should apply only when a test asks for it, or be safe there.
- Not covered: `f149.rs` starts a real `b42d` without `supervise` and stops it
  in `Drop`, so from reading the code a killed test binary leaks it too.
  `f199.rs` and `deploy.rs` start stand-in daemons and were not checked for
  this.
