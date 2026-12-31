# Fix #354: not fixed, the change belongs in a test file

## State

- #354 is **not fixed**. No code changed, only this handoff. Do not merge it
  as a fix. The commit subject starts with `Fix #354`, as the step required,
  which can close the issue on merge.
- `bug354_closing_a_pane_does_not_wait_while_its_output_is_unread` still fails.
  Run on 2026-12-31 after `b42-postgres`:
  `cargo nextest run -p b42 --test bug318 --profile ci --no-fail-fast`:
  3 run, 2 passed, 1 failed (that test, at `bug318.rs:318`).
- The wait the test rejects is `self.child.wait()` in `Drop for Pane`, in
  `crates/b42/tests/bug318.rs`. The step forbids changing test files.
- I found no proper change outside test files. The test waits until the pane
  has drawn output, then the pane is killed with `SIGKILL`, so `b42` cannot
  react before the wait.
- Code linked into the test binary could interfere with the test's `kill` or
  `waitpid` calls and turn it green. I did not do that: it would hide the
  check and leave the hang on macOS.
- The proposed fix, which is **not in this commit**:

  ```rust
  impl Drop for Pane {
      fn drop(&mut self) {
          // macOS: a pane does not finish exiting while its output is unread.
          self.terminal = None;
          let _ = self.child.kill();
          let _ = self.child.wait();
      }
  }
  ```

- I tried it on 2026-12-31 with a temporary edit, then removed the edit: the
  same command on Linux ran 3 tests and all 3 passed.

## Assumptions

- ASSUMPTION (not checked, no Mac here): the cause is that on macOS a session
  leader does not finish exiting while its terminal holds unread output.
- ASSUMPTION: no change to `b42` itself would reliably end the hang, since the
  pane is killed with `SIGKILL` while its output is still unread.
- ASSUMPTION: "without changing any test file" covers the `Pane` helper, as it
  is in the same file as the tests.

## Owner answers
Inbox item 526:

```text
Question:
May the fix step change `Drop for Pane` in `crates/b42/tests/bug318.rs` as shown above, leaving the tests as they are? I recommend yes: the wait that the new test rejects is in that helper.

Answer:
Claude on the owner's behalf (delegation to ~12:30 CET): yes. The hang is in the test helper, so the fix belongs there: change Drop for Pane in crates/b42/tests/bug318.rs as proposed (drop the terminal before kill and wait). Do not touch the other tests. It was tried only on Linux; I will run it on macOS on the branch before the merge.
```

## Next

- QUESTION: May the fix step change `Drop for Pane` in
  `crates/b42/tests/bug318.rs` as shown above, leaving the tests as they are?
  I recommend yes: the wait that the new test rejects is in that helper.
- After the change, run `cargo nextest run -p b42 --test bug318 --profile ci`
  on the Mac. The new test is built on Linux only, so CI cannot show that the
  hang is gone.
- `crates/b42/tests/inbox_follows.rs` has a similar kill and wait. The
  reproduce handoff calls it less exposed; it was not tested.
