# Bug #318: reproduce

## State

- New file `crates/b42/tests/bug318.rs` with two tests. Both fail now.
- They run the real `b42` panes, each on a pseudo-terminal, against a database
  of their own, and count `pg_stat_activity` per `application_name`.
- `bug318_each_pane_of_the_full_layout_holds_one_named_connection`: the 8
  `b42 up` panes, one `step follow` and the rail and spec of 2 building
  features. Wanted: 13 panes, one named connection each. Seen: 35 and 37
  unnamed connections in two runs.
- `bug318_closing_a_feature_workspace_closes_the_connections_of_its_panes`:
  wants one named connection for rail and spec, then none within one refresh
  after their terminals hang up. Seen: 5 and 6 unnamed connections.
- The closing part is not broken in this simulation. With the first
  assertion taken out for one run, the test passed: both processes ended and
  their connections closed. The test fails today only on names and counts.
- `cargo nextest run -p b42 --profile ci`: 213 tests, 211 passed, the 2 new
  ones failed. No crate depends on `b42`. Clippy and the format check are
  clean after a last one-line change; the 2 new tests were run again after it.
- Not covered by a test: `b42d` (its name and larger pool), writing commands,
  the DB pane's used / max, and `b42 stuck` above 80 %. The last needs more
  than 80 connections on the test server that all tests share.
- Run on Linux only, not on macOS.

## Assumptions

- ASSUMPTION: a pane's `application_name` is its command without `--repo`
  (`b42 board`, `b42 feature 1 --spec`, `b42 step follow 1`).
- ASSUMPTION: closing a herdr workspace hangs up the terminals of its panes.
  The test does not run herdr.
- ASSUMPTION: 1 connection is enough for a pane that reads every 2 s (from the
  issue).
- ASSUMPTION: a test database user may create and drop databases.

## Owner answers

- «make sure closed features are also closing db connections» (2026-12-30,
  quoted in the issue).

## Next

- The fix must give each pane a pool of 1 and set `application_name` in the
  `b42` process, also when the database URL comes from `B42_DATABASE_URL`.
- `b42_testdb` finds a schema's connections by `application_name` when it
  drops the schema. Overriding the name inside `b42_store::connect(url)`, which
  tests call with that URL, would break this cleanup.
- Expected point 4 (DB pane, `b42 stuck`) still needs tests with the fix.
- QUESTION: should `b42 stuck` report above 80 % of `max_connections`, as the
  issue assumes?
