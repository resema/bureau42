# Build handoff, feature 199, story rehearsal-run

## State

- `Rehearsal::run` in `crates/b42/src/rehearsal.rs` runs the steps of arc42 06
  and `remove` after every end. No `todo!()` is left.
- `remove` is unchanged for its callers (120 s). `run` gives it
  `limits.remove`.
- In `remove`, `b42 down` now gets at most half of the time left, so that one
  that hangs does not keep herdr and the container. No test covers this.
- `target.rs` and the tests are unchanged.
- `cargo nextest run -p b42`: 206 run, 206 passed. Clippy and `fmt` on `b42`
  are clean.
- There is no Docker here. `rehearsal_run` ran against its fake `docker`.
- The CI output given to this step showed Postgres log lines and runner
  cleanup. I found no failing test or build error in it.

## Assumptions

- ASSUMPTION: the steps end by `all - remove`, counted from the start of `run`,
  or at the live target's deadline if that is sooner.
- ASSUMPTION: a heartbeat is looked for every 500 ms.
- ASSUMPTION: "the last lines" are 20 of each of `daemon.log` and
  `herdr/server.log` in the rehearsal folder.
- ASSUMPTION: a migration ran when the rows of `_sqlx_migrations` differ
  between before `start new` and after `stop new`.
- ASSUMPTION: when a step and `remove` both fail, the failure names the step;
  its reason also says why `remove` failed and what is left.
- ASSUMPTION: the look for what is left has 10 s of its own, after the time of
  `remove`.

## Owner answers

none

## Next

- `run` does not remove a leftover of an earlier run first. The caller
  (`deploy-rehearses`) has to call `rehearsal::remove` before it (arc42 06,
  SYS-136).
- `run` returns a `Failure`; `log` has already had its step, reason and last
  lines.
- `remove` calls `b42 down` through `current`, so after a failed `start new` it
  is the new build's. The two stop steps use the old build's.
- Run `crates/b42/tests/rehearsal_run.rs` where Docker is.
