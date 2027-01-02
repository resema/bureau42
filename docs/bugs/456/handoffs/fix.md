# Bug #456: fix

## State

- `b42 bug start` on a dropped bug now records it again and puts it first. The
  code is `crates/b42/src/restart.rs`, called before `choose`. `choose` and the
  Plan tab are unchanged.
- It keeps `branch`, `red_sha` and `green_sha`. The bug goes to `red` when the
  red commit was proven or a fix was pushed, to `reproducing` when there is an
  unproven red commit, and to `recorded` without one.
- A dropped bug whose issue is closed is refused with
  `reopen issue #N first`, and nothing changes.
- It also clears what would stop the restarted bug: the old Inbox item, queue
  entry, merge commit, retries, a closed or merged pull request, and the
  questions that the drop closed unanswered.
- SYS-111 in `docs/requirements/system.md` is amended.
- `cargo nextest run -p b42 --profile ci` passed, with the named failing test.
  No other crate depends on `b42`. Clippy and `fmt --check` are clean.
- The closed-issue refusal, the closed pull request and the closed question
  were checked once with a temporary test and a fake `gh`. It is not committed,
  so no committed test covers them yet.

## Assumptions

- ASSUMPTION: an issue or pull request whose state `gh` cannot read counts as
  open, and the command says so. The named test has no fake `gh`, so refusing
  would fail it. The lane reads the issue again before it does any work.
- ASSUMPTION: the choice of `red`, `reproducing` or `recorded` above. A bug with
  a green commit runs Fix again, because `choose` refuses `fixing` and `green`.
- ASSUMPTION: questions that the drop closed unanswered are forgotten and not
  asked again. Their Inbox items stay.
- ASSUMPTION: the restarted step gets a new input with the time of the restart,
  so that it is not refused as the same input (SYS-9).

## Owner answers

Inbox item 730, answered by "Claude on the owner's behalf":

```text
Question:
Should `b42 bug start` on a dropped bug put it back at once (what the test expects), or should the way back be another one, such as reopening its Inbox decision?

Answer:
Claude on the owner's behalf: yes, b42 bug start on a dropped bug puts it back at once, as your test expects. Re-record it in the command before it calls choose, so f188_a_bug_in_exception_is_refused_also_a_dropped_one and the Plan tab (SYS-116/117) stay as they are. Keep branch, red_sha and green_sha. Amend SYS-111 to say bug start also takes a dropped bug whose issue is open. A dropped bug whose issue is closed: refuse with 'reopen issue #N first' (one test for it). Leave b42 adopt and the check over every exception detail out of this fix; note them in the PR as follow-ups.
```

Inbox item 735:

```text
Question:
TEST CHANGE: crates/b42/tests/bug_start.rs:244: add one test, with a fake `gh`, that `bug start` on a dropped bug with a closed issue is refused with `reopen issue #1 first` and changes nothing (asked for in item 730).

Answer:
yes: Claude on the owner's behalf: add the test; it adds a check and weakens none (asked for in 730).
```

## Next

- QUESTION: TEST CHANGE: crates/b42/tests/bug_start.rs:244: add one test, with a
  fake `gh`, that `bug start` on a dropped bug with a closed issue is refused
  with `reopen issue #1 first` and changes nothing (asked for in item 730).
- PR follow-up: `b42 adopt` answers "adopted" for a dropped bug and changes
  nothing.
- PR follow-up: no test checks that every `exception` detail has an owner
  action that leaves it.
- Not tried on a real bug such as #221. If its branch already holds a finished
  fix, the new Fix run may add no commit and raise an exception.
- The named test runs the real `gh` on `o/demo` where one is logged in.
