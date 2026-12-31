# Handoff: story `scheduler` of feature #234, Build

## State

- `Slots::take` asks `b42_store::pause::current` beside `hold::held` and returns
  `Slot::Held`. It asks before the early return for a story that already holds a
  slot, so the next run of a story in flight waits too. Doc comments name the
  pause. This code was committed before; this attempt did not change it.
- Line 256 of `crates/b42-feature/tests/pause_sched.rs` now expects 2 ticks
  (changed by hand, not by Build). The three `pause_sched` tests pass.
- Tests of `b42-feature`, `b42`, `b42-board`, `b42-acceptance`, `b42-wire` and
  `b42d`, run in this attempt: 920 run, 920 passed, 0 skipped.
- The CI failure given to this attempt (`left: 2`, `right: 1` at line 256) did
  not reproduce with the current test file.

## Assumptions

- ASSUMPTION: the CI output given to this attempt is from a run before line 256
  was changed.
- ASSUMPTION: the spec's line about a wait's own text needs no change in
  `sched.rs`, which already prints a tick's error as it is (as the Test step
  found).
- ASSUMPTION: the scheduler does not hold the Accept tick; the runner refuses
  its run (story `runs`).
- ASSUMPTION: a pause adds no log line of its own in the scheduler, like a
  deploy hold.

## Owner answers

Inbox item 438, answered by "Claude on the owner's behalf (delegation to 02:30
CET)":

> yes, expect 2 ticks at line 256 of
> sys171_after_resume_the_ready_story_starts_on_the_next_pass.

Inbox item 492, answered by "Claude on the owner's behalf (delegation to ~12:30
CET)":

> done by hand: 32a95c1 on story/234/scheduler changes line 256 to expect 2
> (item 438); pause_sched 3/3 pass.

The owner's note to this attempt, from the same delegate:

> line 256 now expects 2 (32a95c1, item 438); pause_sched passes locally.

## Next

- A pause that begins between a story's start and its drive task's first check
  leaves the story `ready` but stamped as started. No run starts.
