# Bug #375: reproduce

## State

- New test `bug375_an_autovacuum_worker_is_not_counted_as_a_connection` in
  `crates/b42/tests/bug318.rs`. It fails now with `left: {"": 1}`, `right: {}`.
- The cause shown: `Db::connections` counts every row of `pg_stat_activity` for
  the test database. An autovacuum worker is such a row. It has no
  `application_name` and is no connection of a pane.
- The test opens no pane. It makes a table that autovacuum cleans slowly, sets
  `autovacuum_naptime` to 1 s, waits for the worker, counts, and resets the
  setting before it asserts.
- No pane was found to open an unnamed connection. The pane commands connect
  through `b42_store::connect_pane_from_env`, which puts the name into the
  connection options (read in the code).
- The test's admin connection goes to another database than the counted one, so
  it is not the extra row.
- `cargo nextest run -p b42 --profile ci`: 264 tests, 263 passed, the new one
  failed. The 3 older tests of `bug318.rs` passed, so the flake did not show in
  this run. No crate depends on `b42`.
- `cargo clippy -p b42 --tests -- -D warnings` and `cargo fmt --all --check`
  are clean.
- Run on Linux with Postgres 17.12 only, not on CI and not on macOS.

## Assumptions

- ASSUMPTION: the unnamed connection seen on CI was an autovacuum worker. The
  test shows that one gives the same `"": 1`; the CI runs did not record the
  `backend_type`.
- ASSUMPTION: the test database user may run `alter system` and
  `pg_reload_conf()`, on CI too (it needs a superuser by default).
- ASSUMPTION: looking every second for a moment does not disturb other tests
  on the shared server.
- ASSUMPTION: the issue's `bug318.rs:283` is not the failing line in this
  checkout, where line 283 is in the `waitpid` helper. The three entries in
  `left` fit the first assertion of the closing test (`one_each`).

## Owner answers

none

## Next

- The fix belongs in the test helper, not in a pane: count only rows with
  `backend_type = 'client backend'` in `Db::connections`. The product's
  `b42_store::connections::read` already filters this way. `settle` and
  `wait_for` use the same helper.
- The new test changes a server-wide setting. If it is killed between setting
  and reset, `autovacuum_naptime` stays at 1 s on that server until someone
  runs `alter system reset autovacuum_naptime` and reloads. A wait with the
  default of 60 s would run into the 60 s limit of the `ci` profile.
