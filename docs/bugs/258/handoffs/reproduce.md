# Bug #258: reproduce

## State

- Added one test to `crates/b42-feature/tests/sched.rs`:
  `issue258_a_story_that_keeps_failing_holds_no_slot_between_its_runs`.
  `FakeStepper` got a `fails` set: every tick of such a story is an error.
- Setup: cap 2. Story `b` has a run going on. Story `a` is `building` and
  fails on each pass. Then story `c` becomes `ready`.
- The test fails today: `c` stays `ready`, expected `testing`. `a` is counted
  for its state alone (the `others` query in `Slots::take`,
  `crates/b42-feature/src/sched.rs`).
- The whole workspace ran: 1278 tests, 1277 passed, only the new one failed,
  3 skipped.
- With `building` temporarily taken out of that query, the new test passed 40
  of 40 times. The change is reverted; it was a probe, not a proposed fix.
- No product code changed. The bug is not fixed.
- `a` is in a later feature than `b` and `c` on purpose: a pass asks for `c`'s
  slot before it drives `a`, so the result does not depend on task timing.

## Assumptions

- ASSUMPTION: the issue's example (cap 2, one failing story, one ready story)
  needs a third story with a run going on. With only two stories the ready one
  gets the second slot today, and the test would pass with the bug present.
- ASSUMPTION: a failed or timed-out run that leaves the story `building` can be
  stood for by a tick that returns an error. The test does not go through
  `StoryLane`.
- ASSUMPTION: `testing`, and `building` with a green commit, are CI waits and
  keep their slot. The new test does not cover either.

## Owner answers

none

## Next

- The fix changes a rule that is written down: the module doc of `sched.rs`
  and `docs/arc42/06-runtime-view.md` ("The scheduler starts stories") count a
  `building` story by its state. ADR-0055 (status: proposed) frees it only
  when a limit holds its Build. The issue expects more than that, so these
  texts need an update with the fix.
- In the code read for this step, `sched.rs` has no per-CLI gate as described
  by ADR-0055; only the deploy hold and the plan window are asked.
- The stuck-check line "story X has held a slot for N hours" (F141 observer)
  has no test here. It is an addition, not needed to show the bug.
- Not examined: why the Build runs 508, 515 and 525 failed or timed out. In
  `StoryLane::step_failed` a timeout raises an `exception`, which holds no
  slot, so the run records may be worth a look.
