# Test handoff, feature 199, story rehearsal-run

## State

- New tests in `crates/b42/tests/rehearsal_run.rs`: a good build, one with a
  migration, a build that starts no daemon, an old build that starts only once,
  a step past the deadline, and a failed `remove`.
- Stub added in `crates/b42/src/rehearsal.rs` (only added lines): `Limits`,
  `Failure` and `Rehearsal::run`, whose body is `todo!()`.
- All six tests fail with `not yet implemented`.
- The six passed once against a throwaway implementation of `run`, which is not
  committed. That was with the fake `docker`.
- There is no Docker here. The path with a real Docker (CI) has not run.

## Assumptions

- ASSUMPTION: the one public function is
  `Rehearsal::run(&self, limits, log) -> Result<(), Failure>`; `Rehearsal::new`
  takes the other inputs.
- ASSUMPTION: `Limits::all` covers `remove`; the steps end by
  `all - remove`, counted from the start of `run`.
- ASSUMPTION: "the log" is the callback `log`, one call a line. A passed
  rehearsal calls it exactly ten times, once a step, in order, each line with
  the step's name. Only the `start old` line must not say `again`.
- ASSUMPTION: after a failure, `log` also gets the failed step's name and the
  last lines.
- ASSUMPTION: "the last lines" is fewer than 500 lines of each file. The files
  are `<home>/rehearsal/daemon.log` and `<home>/rehearsal/herdr/server.log`,
  where `b42 up` writes them.
- ASSUMPTION: the reason of a missed heartbeat says `heartbeat`, and that of a
  command killed at the deadline says `deadline`, as `target.rs` does today.
- ASSUMPTION: a failed `remove` after passed steps is `step == "remove"`, and
  its reason names both the container and the rehearsal folder.
- ASSUMPTION: the dump is restored once without a migration and twice with one.

## Owner answers

none

## Next

- `remove` calls `b42 down` through `current`; the existing `remove` does this.
- The fake daemon holds `daemon.lock` for a second after `down` returns, so both
  stops must wait for the lock (`Target::stop` does).
- Without the test database's container, the fake `docker` in the tests runs a
  Postgres server per "container" with the local `initdb`. It answers only
  `inspect`, `run`, `port`, `ps`, `rm` and `exec`. A new kind of `docker` call
  in `run` needs a real Docker.
- With a real Docker the fake daemon uses the host's `psql`.
- `run` has to stay usable from `deploy.rs` (story `deploy-rehearses`).
