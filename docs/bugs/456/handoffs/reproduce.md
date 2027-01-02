# Bug #456: reproduce

## State

- Added `bug456_bug_start_puts_a_dropped_bug_back_into_the_lane` to
  `crates/b42/tests/bug_start.rs`. It drops bug #1 (`exception`, detail
  `dropped`, with a branch and a red commit) and runs `b42 bug start 1`.
- It fails: `b42: bug #1 is dropped (exception)`.
- It expects the command to succeed, the state to be neither `exception` nor
  `done`, and `branch` and `red_sha` to be kept.
- Ran only this test binary: 8 tests pass, the new one fails. The rest of the
  crate and its dependants were not run; only this test file changed.
- The refusal is in `crates/b42-store/src/first.rs` (`choose`). The test
  `f188_a_bug_in_exception_is_refused_also_a_dropped_one` in
  `crates/b42-store/tests/first.rs` expects `choose` to refuse a dropped bug,
  and the Plan tab's `s` key uses `choose` too (SYS-117).
- `cargo` could not write to its default cache, so I ran it with
  `CARGO_HOME=/tmp/cargo-home`.

## Assumptions

- ASSUMPTION: `b42 bug start` on a dropped bug is the way back. The issue gives
  it as one example; reopening the Inbox decision is the other.
- ASSUMPTION: one run of the command is enough, with no prompt, flag or Inbox
  answer in between.
- ASSUMPTION: the branch and red commit still apply in this case, so they stay
  in the row. The test does not say which state the bug returns to, and does
  not check `green_sha`.

## Owner answers

Inbox item 730:

```text
Question:
Should `b42 bug start` on a dropped bug put it back at once (what the test expects), or should the way back be another one, such as reopening its Inbox decision?

Answer:
Claude on the owner's behalf: yes, b42 bug start on a dropped bug puts it back at once, as your test expects. Re-record it in the command before it calls choose, so f188_a_bug_in_exception_is_refused_also_a_dropped_one and the Plan tab (SYS-116/117) stay as they are. Keep branch, red_sha and green_sha. Amend SYS-111 to say bug start also takes a dropped bug whose issue is open. A dropped bug whose issue is closed: refuse with 'reopen issue #N first' (one test for it). Leave b42 adopt and the check over every exception detail out of this fix; note them in the PR as follow-ups.
```

## Next

- QUESTION: Should `b42 bug start` on a dropped bug put it back at once (what
  the test expects), or should the way back be another one, such as reopening
  its Inbox decision?
- The fix can keep the f188 store test as it is by re-recording the bug in the
  command before it calls `choose`. The Plan tab lists no dropped bugs
  (SYS-116), so `s` cannot reach one.
- SYS-110 and SYS-111 speak of bugs with an agent step ahead; the fix may need
  to say that `bug start` also takes a dropped bug.
- A bug dropped because its issue was closed (`dropped: ...`) is not covered by
  the test. If the issue stays closed, the next tick would drop it again.
- The shift-left check from the issue (every `exception` detail has an owner
  action that leaves it) is not written; the one test covers detail `dropped`.
- `b42 adopt` answering "adopted" without a change is not covered by a test.
