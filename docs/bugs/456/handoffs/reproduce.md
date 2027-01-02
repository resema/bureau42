# Bug #456: reproduce

## State

- Added the test approved in items 730 and 735 to
  `crates/b42/tests/bug_start.rs`:
  `bug456_bug_start_refuses_a_dropped_bug_whose_issue_is_closed`. It drops
  bug #1, puts a fake `gh` first on `PATH` that reports issue #1 as closed,
  and expects `b42 bug start 1` to fail with `reopen issue #1 first` and to
  leave the choice and the bugs unchanged.
- No other test and no product code changed in this step.
- The fix is already in this branch (`crates/b42/src/restart.rs`), so the new
  test passes. All 10 tests of this test binary pass. The rest of the
  workspace was not run.
- The earlier test `bug456_bug_start_puts_a_dropped_bug_back_into_the_lane`
  is unchanged.
- `cargo` was run with `CARGO_HOME=/tmp/cargo-home`.

## Assumptions

- ASSUMPTION: the fake `gh` only needs to answer the issue call for `o/demo`
  issue #1. The test has no pull request, so no other call matters.
- ASSUMPTION: the test builds its own command instead of using `Db::refused`,
  which cannot set `PATH`. This keeps the change to one added test.

## Owner answers

Inbox item 730, answered by "Claude on the owner's behalf":

```text
yes, b42 bug start on a dropped bug puts it back at once, as your test
expects. Re-record it in the command before it calls choose, so
f188_a_bug_in_exception_is_refused_also_a_dropped_one and the Plan tab
(SYS-116/117) stay as they are. Keep branch, red_sha and green_sha. Amend
SYS-111 to say bug start also takes a dropped bug whose issue is open. A
dropped bug whose issue is closed: refuse with 'reopen issue #N first' (one
test for it). Leave b42 adopt and the check over every exception detail out
of this fix; note them in the PR as follow-ups.
```

Inbox item 735, answered by "Claude on the owner's behalf":

```text
yes: Claude on the owner's behalf: add the test; it adds a check and weakens
none (asked for in 730).
```

## Next

- The test change that the Fix step asked for is done; nothing more is open
  from items 730 and 735.
- PR follow-up: `b42 adopt` answers "adopted" for a dropped bug and changes
  nothing.
- PR follow-up: no test checks that every `exception` detail has an owner
  action that leaves it.
- The older test `bug456_bug_start_puts_a_dropped_bug_back_into_the_lane` has
  no fake `gh`, so it runs the real `gh` on `o/demo` where one is installed.
