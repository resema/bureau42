# Bug #375: reproduce

## State

- Made the approved TEST CHANGE in `crates/b42/tests/bug318.rs:94`:
  `Db::connections` now has
  `where datname = $1 and backend_type = 'client backend' group by 1`.
  No other code or test changed.
- The CI log given to this step shows
  `bug375_an_autovacuum_worker_is_not_counted_as_a_connection` failing with
  `left: {"": 1}`, `right: {}`, before this change.
- After the change, one run of
  `cargo nextest run -p b42 --test bug318 --profile ci --no-fail-fast`:
  4 tests, 4 passed (Linux, local). `cargo fmt --all --check` is clean.
- The whole workspace, clippy, CI and macOS were not run in this step.
- One passing run does not prove that the flake is gone. The new test does
  show that an autovacuum worker is no longer counted.

## Assumptions

- ASSUMPTION: the unnamed connection seen on CI in the closing test was an
  autovacuum worker. The two failed CI runs did not record the
  `backend_type`.
- ASSUMPTION: the test database user sees the `backend_type` of every row, on
  CI too. The product count in `crates/b42-store/src/connections.rs` uses
  `coalesce(backend_type, 'client backend')` and so also counts a row whose
  type is hidden. The approved line does not.
- ASSUMPTION: the test database user may run `alter system` and
  `pg_reload_conf()`, on CI too.
- ASSUMPTION: looking for autovacuum work every second for a moment does not
  disturb other tests on the shared server.

## Owner answers

- Inbox 585: "Yes, the change is approved: count only client backends"; the
  change is made "by the Reproduce step or by hand on bug/375 — exactly one
  commit, test files only".
- Inbox 596: "crates/b42-store/src/connections.rs counts). Unnamed client
  connections stay counted, so bug #318 is still caught."
- Inbox 606: "crates/b42/tests/bug318.rs:94 becomes: where datname = $1 and
  backend_type = 'client backend' group by 1"

## Next

- No pane or product fix is indicated: the tests of `bug318.rs` pass with the
  test change alone.
- The bug375 test changes the server-wide `autovacuum_naptime`. If it is
  killed before the reset, the server keeps 1 s until someone runs
  `alter system reset autovacuum_naptime` and reloads.
