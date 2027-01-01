# #423 reproduce: lane locks use up the daemon's pool

## State

- Added `crates/b42-wire/tests/bug423.rs`. No product code is changed.
- The test uses the daemon's pool (`b42_store::connect`: 10 connections,
  5 s acquire timeout) and starts one long bug run in each of 10
  repositories through `BugLoop::pass`.
- It fails today: run 10 never reaches its step, and the lanes log
  `pool timed out while waiting for an open connection`.
- Cause shown: `with_lane_lock` (`crates/b42-wire/src/daemon.rs`) keeps a
  pooled connection checked out for as long as the lane works. It serves the
  bug, feature and monitor lanes.
- With that connection detached (a temporary change, reverted) the test
  passed.
- `cargo nextest run -p b42-wire --profile ci`: 209 run, 208 passed, only the
  new test failed. `fmt --check` and `clippy -p b42-wire --tests` are clean.
- From reading the code, not from a test:
  - The merge queue's lock (`crates/b42-queue/src/engine.rs`, `run_repo`)
    also stays on a pooled connection for the whole run, CI waits included.
  - The `unsaved-step` and `schedule` locks are detached and take no pool
    slot. Story runs hold no lane lock of their own.
  - `plan_usage::refresh` holds a transaction while it asks for the usage (up
    to 30 s). Callers waiting for its lock each hold a pooled connection.
  - `b42 deploy` is a process of its own with its own pools
    (`crates/b42/src/deploy.rs`). The daemon's full pool cannot by itself
    explain the deploy's `pool timed out`. This disagrees with the report.

## Assumptions

- ASSUMPTION: 10 repositories with one bug run each stand for "enough long
  lock holders". The report's case (4 story runs and 1 bug run) does not by
  itself fill the pool through lane locks as the code reads. What else held
  connections then is not proven.
- ASSUMPTION: either fix named in the report is acceptable. Locks off the
  pool pass the test; a larger pool passes only if it is larger than the
  number of runs in the test by enough to serve the loops.
- ASSUMPTION: the report was filed by Claude on the owner's behalf, so its
  "Expected" is not counted as an owner's answer.

## Owner answers

none

## Next

- Fix `with_lane_lock` and the queue's `run_repo` alike. The test covers only
  the first.
- Not covered by a test: "a deploy that meets a pool timeout keeps waiting".
  `wait_idle` returns the first database error. The deploy's timeout has no
  proven cause (unproven guess: a loaded host or slow new connections).
- The test calls the bug loop, the heartbeat and `unsaved::any`, not every
  loop of the daemon.
- Here `CARGO_HOME` was read-only; tests ran with a private one under `/tmp`.
