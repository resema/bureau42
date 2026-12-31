# Bug #375: fix

## State

- **Not fixed.** `bug375_an_autovacuum_worker_is_not_counted_as_a_connection`
  still fails (`left: {"": 1}`, `right: {}`), so CI stays red on this branch.
  This step changed only this handoff, no code or test.
- Rerun after Inbox 585 (Linux, one run of `cargo nextest run -p b42 --test
  bug318 --profile ci --no-fail-fast`): 4 tests, 3 passed, the one above
  failed. The closing test passed in this run.
- Cause: `Db::connections` in `crates/b42/tests/bug318.rs` counts every
  `pg_stat_activity` row of the test database, and so also the autovacuum
  worker. The new test asserts on that query alone and requires that a worker
  exists. No honest change outside the test file was found.
- The change is approved (Inbox 585) but not made: the same answer says the Fix
  step may not make it. The Reproduce step or a person has to, on `bug/375`.
- An earlier Fix run tried the filter as a temporary edit and reverted it: all 4
  tests of `bug318` passed (one run, Linux). This run did not repeat that.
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

Inbox item 596:

```text
Question:
TEST CHANGE: crates/b42/tests/bug318.rs:94: count only client backend rows, as the product does

Answer:
Claude on the owner's behalf: yes, as approved in Inbox 585. crates/b42/tests/bug318.rs line 94 becomes: where datname = $1 and backend_type = 'client backend' group by 1 (as crates/b42-store/src/connections.rs counts). Unnamed client connections stay counted, so bug #318 is still caught. The step that may change tests (Reproduce) makes it as one test-only commit on bug/375; a person does not, since Reproduce force-pushes that branch.
```

## Next

- QUESTION: TEST CHANGE: crates/b42/tests/bug318.rs:94: count only client
  backend rows, as the product does
- The change is approved (Inbox 585). It is to be made by the Reproduce step or
  by hand on `bug/375`, as exactly one commit with test files only.
- Line 94 becomes:
  `where datname = $1 and backend_type = 'client backend' group by 1`
- The filter keeps unnamed client connections counted, so a pane that opens one
  (bug #318 again) still fails the test.
