# Fix #175: a deploy waits until a finished step is saved

## State

- A lane now marks itself before every step run and releases the mark when
  its tick has saved the result. The mark is a shared advisory lock on a
  database connection of its own (`crates/b42-store/src/unsaved.rs`).
- `wait_idle` in `crates/b42/src/deploy.rs` waits while any mark is held,
  and still waits for running steps and merges. The hold is unchanged.
- All lanes that run steps are covered: the bug, story, feature and Accept
  lanes. Each run site calls `unsaved::mark` itself. The call fails with an
  error outside a lane's tick, but a new run site without it is not caught.
- A daemon that dies closes its connections, so no mark is left behind.
- `b42-store` now depends on `tokio`; `b42-bug` needs `b42-store` outside
  tests too. `Cargo.lock` is unchanged.
- `cargo nextest run --workspace --profile ci`: 1033 passed, 1 skipped.
  `cargo fmt --check` and `cargo clippy -D warnings` are clean.
- There is no Docker here, so the deploy to `done` (dump, switch, restart)
  has not been run. CI has the container.

## Assumptions

- ASSUMPTION: only the story lane's Build is shown by a test. The other
  lanes and steps use the same mark but have no deploy test of their own.
- ASSUMPTION: one extra database connection for each tick that runs a step
  is acceptable.
- ASSUMPTION: a push or save that fails with an error is outside this bug.
  The mark is released then, and a later tick may run the step again.
- ASSUMPTION: a crash or a manual `b42 down` in the window stays as before,
  as the issue says.
- ASSUMPTION: a daemon without a heartbeat for two minutes is still not
  waited for, marks or not.
- ASSUMPTION: SYS-64 ("wait up to a limit until none runs") and ADR-0022
  ("waits until nothing runs") need no change; neither was edited.

## Owner answers

none

## Next

- The deploy that brings in this fix is not protected by it: the old
  `b42 deploy` runs it and the old daemon takes no mark. Start it when no
  step is about to end. Deploys after it are covered.
