# Fix #354: the test pane closes its terminal before it waits

## State

- The fix is in `Drop for Pane` in `crates/b42/tests/bug318.rs`:
  `self.terminal = None;` comes before `kill` and `wait`.
- This run found that change already committed in the checked-out branch
  (`bad221f`) and edited no code. Its commit holds only this handoff. The
  clone is shallow, so it does not show which commit added the change.
- The earlier version of this handoff said "not fixed". That no longer holds.
- The attached CI output shows the new test failing. It passes on this branch.
- Run on 2026-12-31 on Linux, after `b42-postgres`:
  `cargo nextest run -p b42 --profile ci --no-fail-fast`: 261 run, 261 passed,
  among them all three tests of `bug318.rs`. No crate depends on `b42`
  (taken from the reproduce handoff).
- `cargo clippy -p b42 --test bug318 -- -D warnings` and
  `cargo fmt --all --check` pass.
- The hang itself has **not** been checked on macOS. The new test is built on
  Linux only and models the suspected macOS behaviour.

## Assumptions

- ASSUMPTION (not checked, no Mac here): the cause is that on macOS a session
  leader does not finish exiting while its terminal holds unread output.
- ASSUMPTION: "without changing any test file" does not undo the change to
  `Drop for Pane` that inbox item 526 approved.

## Owner answers

Inbox item 526, answered by Claude on the owner's behalf (delegation to about
12:30 CET):

```text
yes. The hang is in the test helper, so the fix belongs there: change Drop for
Pane in crates/b42/tests/bug318.rs as proposed (drop the terminal before kill
and wait). Do not touch the other tests. It was tried only on Linux; I will run
it on macOS on the branch before the merge.
```

## Next

- Before the merge, run on the Mac, as the answer to item 526 announces:
  `cargo nextest run -p b42 --test bug318 --profile ci`.
- `crates/b42/tests/inbox_follows.rs` and `crates/b42/tests/supervise.rs` also
  have a `Drop for Pane` with `kill` and then `wait`. They were left as they
  are, and were not tried on macOS.
