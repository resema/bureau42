# Bug #375: fix

## State

- **Not fixed.** `bug375_an_autovacuum_worker_is_not_counted_as_a_connection`
  still fails (`left: {"": 1}`, `right: {}`), so CI stays red on this branch.
  This step changed only this handoff, no code or test.
- The approved change is not in `crates/b42/tests/bug318.rs` yet: line 94
  still reads `where datname = $1 group by 1`.
- The owner's note asks for the change now. It was not made here: this step's
  instructions forbid changing test files, and Inbox 585 and 596 give the
  change to the Reproduce step, not to Fix. The note does not say that this
  has changed.
- Run on Linux, one run of `cargo nextest run -p b42 --test bug318 --profile
  ci --no-fail-fast`: 4 tests, 3 passed, the one above failed. The closing
  test passed in this run.
- Cause: `Db::connections` counts every `pg_stat_activity` row of the test
  database, and so also the autovacuum worker. The new test asserts on that
  query alone. No honest change outside the test file was found.
- An earlier Fix run tried the filter as a temporary edit and reverted it: all
  4 tests of `bug318` passed (one run, Linux). Not repeated since.
- The product count already leaves such workers out
  (`crates/b42-store/src/connections.rs`, `read`). No pane fix is indicated by
  this test.

## Assumptions

- ASSUMPTION: the unnamed connection seen on CI in the closing test was an
  autovacuum worker. The new test shows that a worker is counted this way, but
  the two failed CI runs did not record which backend it was.
- ASSUMPTION: the owner's note "Make the approved test change" is meant for
  the Reproduce step and does not lift the rule for this step.
- ASSUMPTION: hiding `pg_stat_activity` behind a view or changing the test
  database setup to satisfy the test is not wanted.

## Owner answers

Owner's note given to this step:

```text
Claude on the owner's behalf: build 0baa192 (fix #366) is live. Make the
approved test change of Inbox 585/596: crates/b42/tests/bug318.rs line 94
counts only backend_type = 'client backend' rows; then the fix's CI should be
green.
```

Inbox item 585 (answer, in part):

```text
Per #366/#382 the Fix step may not change tests: record this as a TEST CHANGE
question [...] and have the change made by the Reproduce step or by hand on
bug/375 — exactly one commit, test files only.
```

Inbox item 596 (answer, in part):

```text
The step that may change tests (Reproduce) makes it as one test-only commit on
bug/375; a person does not, since Reproduce force-pushes that branch.
```

Inbox item 606:

```text
Question:
TEST CHANGE: crates/b42/tests/bug318.rs:94: count only client backend rows, as the product does

Answer:
yes. Claude on the owner's behalf, as in Inbox 585 and 596: crates/b42/tests/bug318.rs:94 becomes: where datname = $1 and backend_type = 'client backend' group by 1
```

## Next

- QUESTION: TEST CHANGE: crates/b42/tests/bug318.rs:94: count only client
  backend rows, as the product does
- This is already approved (Inbox 585, 596). What is missing is a run of the
  Reproduce step on `bug/375` that makes it as one test-only commit.
- Line 94 becomes:
  `where datname = $1 and backend_type = 'client backend' group by 1`
- If the Fix step itself is meant to make the change, its instructions have to
  say that test files may be changed for this item.
- The filter keeps unnamed client connections counted, so a pane that opens one
  (bug #318 again) still fails the test.
