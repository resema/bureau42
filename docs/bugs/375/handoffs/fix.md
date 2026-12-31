# Bug #375: fix

## State

- **Not fixed.** `bug375_an_autovacuum_worker_is_not_counted_as_a_connection`
  still fails (`left: {"": 1}`, `right: {}`), so CI stays red on this branch.
  Only this handoff is committed; no code or test changed.
- Cause: the test counts with its own query, `Db::connections` in
  `crates/b42/tests/bug318.rs`. It counts every `pg_stat_activity` row of the
  database, and so also the autovacuum worker. The test asserts on that query
  alone, and requires that a worker exists. The fix belongs in the test file,
  which this step may not change. No honest change outside it was found.
- Proposed fix, in the query of `Db::connections`:
  `where datname = $1 and backend_type = 'client backend' group by 1`
- That line was tried as a temporary edit and then reverted: all 4 tests of
  `bug318` passed (one run, Linux).
- Without it, 3 of the 4 passed, the closing test among them.
- The product count already leaves such workers out
  (`crates/b42-store/src/connections.rs`, `read`). No pane fix is indicated by
  this test.

## Assumptions

- ASSUMPTION: the unnamed connection seen on CI in the closing test was an
  autovacuum worker. The new test shows that a worker is counted this way, but
  the two failed CI runs did not record which backend it was.
- ASSUMPTION: hiding `pg_stat_activity` behind a view or changing the test
  database setup to satisfy the test is not wanted.

## Owner answers

Inbox item 585:

```text
Question:
may the query of `Db::connections` in `crates/b42/tests/bug318.rs` be changed as proposed above (by this lane or by rerunning the reproduce step)? The bug cannot be closed without it.

Answer:
Yes, the change is approved: count only client backends (where datname = $1 and backend_type = 'client backend'), matching the product count in crates/b42-store/src/connections.rs; the pane-catching property of the test is kept. Per #366/#382 the Fix step may not change tests: record this as a TEST CHANGE question (TEST CHANGE: crates/b42/tests/bug318.rs:<line>: count only client backend rows, as the product does) and have the change made by the Reproduce step or by hand on bug/375 — exactly one commit, test files only. Kimi 3 on the owner's behalf.
```

## Next

- QUESTION: may the query of `Db::connections` in
  `crates/b42/tests/bug318.rs` be changed as proposed above (by this lane or by
  rerunning the reproduce step)? The bug cannot be closed without it.
- The filter keeps unnamed client connections counted, so a pane that opens one
  (bug #318 again) still fails the test.
