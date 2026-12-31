# Build handoff, feature 199, story rehearsal-instance

## State

- `crates/b42/src/rehearsal.rs` has `Rehearsal` (`folder`, `environment`,
  `database`, `dump`, `restore`, `empty`), `check_apart` and `remove`. No
  `todo!()` is left.
- `crates/b42/src/target.rs` gained `await_daemon_gone` (taken out of `stop`),
  `await_login` and `output`; `log_file` and `bounded` are now `pub(crate)`.
- `dump`, `restore` and `empty` call `check_apart` first, so that none of them
  runs on the live instance.
- `cargo nextest run -p b42`: 200 run, 200 passed. Clippy on `b42` is clean.
- There is no Docker here. The five Docker tests passed without running their
  Docker part. The container, its port, label, password and removal are not
  proven by a run.
- Once, before the handoff, `dump_restore_and_empty_…` ran in full against a
  scratch stand-in `docker` with two real Postgres servers, and passed. The
  stand-in is not committed.
- The CI output given to this step showed Postgres log lines and runner
  cleanup. I found no failing test or build error in it.

## Assumptions

- ASSUMPTION: a live home without `herdr/herdr/config.toml` gives a rehearsal
  without a config, not an error.
- ASSUMPTION: the given `herdr` is a full path; `folder` refuses another.
- ASSUMPTION: the new container gets `POSTGRES_USER` (the live user) and
  `PGDATA=/var/lib/postgresql/data`, where the `tmpfs` is. The image is a
  `postgres` image that reads these.
- ASSUMPTION: a new container takes logins within 60 s.
- ASSUMPTION: `remove` has 120 s of its own, whatever `live.deadline` says.
- ASSUMPTION: a `b42 down` that fails does not fail `remove` when herdr then
  stops and the daemon lock is free. Its error goes into the log.
- ASSUMPTION: a `herdr server stop` that fails is an error only when
  `herdr workspace list` still answers; else the socket is a dead server's.
- ASSUMPTION: when something does not stop or a container stays, the folder
  stays too, with its dump (arc42 06, "A failed `remove`").
- ASSUMPTION: `B42_CONFIG`, `GH_CONFIG_DIR` and `DOCKER_HOST` point to paths in
  the folder that are never made.
- ASSUMPTION: `localhost`, `::1` and `127.0.0.1` are one database host.

## Owner answers

none

## Next

- Run `crates/b42/tests/rehearsal.rs` where Docker is, above all the login,
  password and removal tests.
- `database` does not remove a leftover first. Call `remove` before it
  (arc42 06).
- `folder` does not make `current`; `rehearsal-run` switches it.
- A failed `database` can leave a container and the folder; call `remove`.
- A dump or restore killed at the deadline may go on inside its container.
  `remove` ends the rehearsal's container, not a `pg_dump` in the live one.
