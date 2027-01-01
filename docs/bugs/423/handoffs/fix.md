# #423 fix: long-held lane locks leave the pool

## State

- `with_lane_lock` (`crates/b42-wire/src/daemon.rs`, used by the bug, feature
  and monitor lanes) detaches its connection from the pool once it holds the
  lock. It unlocks and closes it when the work ends.
- The merge queue's `run_repo` (`crates/b42-queue/src/engine.rs`) does the
  same.
- `deploy`'s `wait_idle` (`crates/b42/src/deploy.rs`) now logs a pool timeout
  and looks again, until the wait limit. Other errors still end the deploy.
- The pool size and the acquire timeout are unchanged.
- Tests of `b42-queue`, `b42-wire`, `b42`, `b42d` and `b42-acceptance`: 642
  run, 642 passed, `bug423` among them. `fmt --check` and `clippy --tests`
  for these crates are clean.
- No test covers the queue's detach or the deploy's retry.
- `b42 stuck` does not warn about a full pool (the report's "could").

## Assumptions

- ASSUMPTION: taking the locks off the pool is preferred to a larger pool. The
  report's "Expected" allows either.
- ASSUMPTION: a new server connection for each lane run that gets its lock is
  cheap enough. The pool opens a replacement for each detached one.
- ASSUMPTION: the server's `max_connections` (100) leaves room. Lock
  connections are no longer capped by the pool: at most one per repository and
  lane (bug, feature, monitor, queue) in the daemon.
- ASSUMPTION: the deploy retries only a pool timeout, and only inside
  `wait_idle`. A timeout in an earlier or later part of the deploy still ends
  it.

## Owner answers

none

## Next

- The cause of the report is not fully proven. As the code reads, 4 story runs
  and 1 bug run do not by themselves fill the pool through lane locks.
- `b42 deploy` has its own pools, so the daemon's full pool does not explain
  the deploy's timeout. Its cause is not known.
- Another possible holder, not changed: `plan_usage::refresh` keeps a
  transaction open while it asks for the usage (up to 30 s, longer than the
  5 s acquire timeout), and callers waiting for its lock each hold a pooled
  connection. If `pool timed out` returns, look there first.
- `CARGO_HOME` was read-only here; tests ran with a private one under `/tmp`.
