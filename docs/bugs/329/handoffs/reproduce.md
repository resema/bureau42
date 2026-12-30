# Reproduce #329: a run cancelled by a newer push counts as red

## State

- Added one failing test, `crates/b42-queue/tests/bug329.rs`. No other code
  changed.
- `bug329_a_check_cancelled_by_a_newer_push_is_not_a_failure` runs the queue
  with the real `GhCli` against a scripted `gh`. The entry waits on head
  `aaa`. A push of `bbb` lands as the queue reads the checks of `aaa`, whose
  job ended `cancelled` after it ran a step. `bbb` is pending, then green.
- It expects the entry to be `merged` on `bbb` with no Inbox item. It fails
  today: the entry is `failed`, detail `checks failed: ci / rust`, and the
  queue never reads the head again.
- On 2026-12-30: `b42-postgres`, then `cargo nextest run -p b42-queue -p b42
  -p b42-wire -p b42d -p b42-acceptance --profile ci --no-fail-fast`: 405
  run, 404 passed, 1 failed (the new test). `cargo clippy -p b42-queue --test
  bug329 -- -D warnings` passes. Other crates were not run.

## Assumptions

- ASSUMPTION: a scripted `gh` behind `GhCli` serves as the issue's "fake
  forge". `FakeForge` can only answer `Failure` with check names, so it cannot
  say "cancelled" without a change in `src/`, which this step may not make.
- ASSUMPTION: the script's answers are shaped like GitHub's. They are written
  by hand, not recorded from run 52789272634.
- ASSUMPTION: the pull request shows the new head by the time the cancelled
  check can be read.
- ASSUMPTION (from the issue): the queue may continue with a head it did not
  push itself only after the same "head moved" checks it already uses (the
  PR's head, not a fork).

## Owner answers

- 2026-12-30, on filing this as a bug: «Yes file this as a bug.»

## Next

- Fix step: after a `cancelled` check, read the pull request's head again. If
  it moved, go on with the new head.
- The queue itself raises no Inbox item for a failed entry. "Merge queue
  failed after Resolve" comes from the lane (`crates/b42-feature/src/story.rs`)
  when it reads a `failed` entry. So the test's "no Inbox item" check holds
  today too; what protects Expected 3 is that the entry does not fail.
- Not covered by a new test:
  - Expected 2, a `cancelled` check on the head that is still current. The fix
    must keep it red, or not started (#223) when no step ran.
  - A cancelled job with no step on an old head. Today the queue takes it as
    "CI does not run" and keeps the entry `queued`.
  - A new head that is in a fork.
- QUESTION: Shall the issue's rule be adopted: a change to the `concurrency`
  of `ci.yml` needs a matching queue test? No rule file was changed.
