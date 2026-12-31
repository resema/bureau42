# Bug #380: handoff of the fix step

## State

- `b42 supervise` that works for a cargo test now stops as on a signal when
  that test binary is gone, also after SIGKILL. It ends `b42d` with SIGTERM,
  then kills it after the usual 10 s grace. It looks once a second.
- How it finds the test: the new `crates/b42-herdr/src/test_parent.rs` takes
  `B42_TEST_PARENT`, else the parent process if that is a test binary.
- `b42 up` puts `B42_TEST_PARENT` into the environment of the herdr server
  it starts, so the daemon pane knows the test too (the `f141` case, where
  the test binary is not the supervisor's parent).
- Outside a cargo test neither applies and nothing changes.
- The three `bug380_*` tests pass. All 1696 tests of the changed crate and
  its dependents passed (3 skipped) with `cargo nextest run --profile ci`.
  Clippy on `b42` and `b42-herdr` is clean. After that run I only ran
  `cargo fmt`, which re-wrapped one expression.
- No test file in `crates/*/tests/` was changed. I added one unit test in
  `test_parent.rs`.

## Assumptions

- ASSUMPTION: a test binary is a file `<name>-<16 hex digits>` in a folder
  `deps` or `out`. Cargo 1.100.1 here builds into `build/<pkg>/<hash>/out/`;
  older versions use `deps/`. If cargo changes this again, the `bug380_*`
  tests turn red.
- ASSUMPTION: without `/proc` (macOS), `ps -o comm=` gives the full path of
  the test binary. This was not run on macOS.
- ASSUMPTION: putting this test-only rule into product code is acceptable,
  because the tests may not change and `b42 up` in `f141` leaves no other
  link to the test.

## Owner answers

none

## Next

- The fake herdr server script of `f141` still loops after a killed test
  binary, until its `herdr.sock` is removed. It holds no database
  connection. The test removes the socket itself; stopping it otherwise
  needs a change to the test file.
- Other things a killed test leaves (temporary homes, test schemas) are not
  touched by this fix.
- The handoff 2026-12-31c problem (too many connections from parallel
  workers without any leak) is not solved by this fix.
- On a machine that still has old leaked processes, stop them once by hand;
  they run the old binary.
