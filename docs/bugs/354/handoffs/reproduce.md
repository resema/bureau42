# Reproduce #354: the bug318 layout test hangs on macOS

## State

- Added one failing test to `crates/b42/tests/bug318.rs`:
  `bug354_closing_a_pane_does_not_wait_while_its_output_is_unread`. Nothing
  else changed besides this handoff.
- The suspected cause is in the test harness, not in `b42` itself.
  `Drop for Pane` calls `child.kill()` and then the blocking `child.wait()`
  while the test still holds the other end of the pane's terminal, and nobody
  reads it any more.
- The test closes a `board` pane that has drawn output. In its own test binary
  it stands a `waitpid` in front of libc's. That one notes a blocking wait for
  the pane made while its terminal holds unread output, then passes the call
  on. It fails on Linux today and does not hang.
- As a check, `self.terminal = None;` before the kill made all three tests of
  the file pass. That line was removed again.
- On 2026-12-31: `b42-postgres`, then `cargo nextest run -p b42 --profile ci
  --no-fail-fast`: 261 run, 260 passed, 1 failed (the new test). No crate
  depends on `b42`. After a later change of form only (two `if`s joined, for
  clippy), `--test bug318` was run again: 2 passed, the new test failed.
  `cargo clippy -p b42 --test bug318 -- -D warnings` and
  `cargo fmt --all --check` pass.
- The first attempt at this step was rejected because its tests passed on CI.

## Assumptions

- ASSUMPTION (not checked, no Mac here): on macOS a session leader that exits
  waits until the output of its controlling terminal is read or the other end
  is closed. So `wait()` never returns, and this is the hang of the issue.
- ASSUMPTION: the other bug318 test passes on macOS because it closes the
  terminals before its panes are dropped. This fits the cause above.
- ASSUMPTION: a test that models the macOS rule on Linux is accepted as proof,
  since CI runs Linux only. It does not show the hang itself.

## Owner answers

none

## Next

- Fix step: in `Drop for Pane`, close the terminal (or read it empty while
  polling with `try_wait`) before any blocking wait. The fix is in
  `crates/b42/tests/bug318.rs`, the file that also holds the new test.
- The new test watches `waitpid` only. If a fix waits another way, such as
  `waitid` or tokio's process, the test no longer sees the wait.
- `crates/b42/tests/inbox_follows.rs` has a `Pane` with the same kill and
  wait. A thread reads its terminal all the time, so it is less exposed. It was
  not tested.
- The owner's Mac is the only real proof: run
  `cargo nextest run -p b42 --test bug318 --profile ci` there after the fix.
  The new test is built on Linux only.
