# Fix #198: two of three tests pass, the deploy test still fails

## State

- **#198 is only partly fixed.** `b42 supervise` no longer leaves `b42d`
  behind when it is killed. The deploy test still fails.
- `crates/b42/src/supervise.rs` now starts a small `/bin/sh` backstop beside
  `b42d`. If the supervisor dies without stopping `b42d`, also by SIGKILL, the
  backstop waits 3 s and kills it. No test file changed.
- This changes production behaviour on a protected path
  (`crates/b42/src/supervise*`). `b42d` already stops itself when its
  supervisor is gone; the backstop covers a `b42d` that does not.
- Full test command: 1101 tests run, 1100 passed, 1 failed, 1 skipped. The
  failure is
  `b42::deploy::bug198_a_deploy_test_that_ends_early_leaves_no_daemon`.
- The other two `bug198_*` tests and the `sys65_*` tests in `supervise.rs`
  passed 5 times out of 5 in a repeat run.
- `cargo clippy -p b42 --all-targets -- -D warnings` and
  `cargo fmt --all --check` are clean.
- Run on Linux only. The backstop uses nothing specific to Linux, but it was
  not run on macOS.
- The earlier handoff said macOS had no way to do this. That was wrong.
- Why the deploy test cannot pass from product code: its daemon is started with
  `nohup` by a fake `b42` script in `deploy.rs`, and no supervisor runs. What
  is left is a `Drop` on `deploy::Settings` that kills processes. `b42 deploy`
  uses that type, so it could stop the live daemon. Not done.
- Not covered by this change:
  - Processes that `b42d` itself started. The backstop kills `b42d` only.
  - Expected 2: the test cleanups do not all check for leftovers.

## Assumptions

- ASSUMPTION: the owner accepts a production change in the supervisor, since it
  enforces what `b42d` already intends.
- ASSUMPTION: 3 s is enough for a real `b42d` to end by itself; it looks for
  its supervisor once a second.
- ASSUMPTION: the process id of `b42d` is not reused within those 3 s.
- ASSUMPTION: "without changing any test file" covers everything under
  `crates/*/tests/`.
- ASSUMPTION: the leftover that was observed came from `deploy.rs`, as the
  reproduce handoff argues. If so, this change would not have prevented it.

## Owner answers

none

## Next

- The step stays red until the deploy test's cleanup may change.
- QUESTION: May the fix change the test cleanup in `deploy.rs`? Suggested, not
  tried: `Drop for World` that kills `common::under(home)`. It is the likely
  source of the observed leftover.
- The same permission would allow `common::assert_none_left` in each cleanup
  (Expected 2) and a guard for the two bare `Child` values in `supervise.rs`.
- A killed test process runs no `Drop`. The issue's "shift left" check after a
  local run would cover that; it is not built.
