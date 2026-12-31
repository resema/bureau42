# Handoff: story `scheduler` of feature #234, Test

## State

- New file `crates/b42-feature/tests/pause_sched.rs` with three tests. No stub
  and no other code.
- `sys171_a_ready_story_does_not_start_while_paused_and_keeps_its_state`: no
  tick, no start stamp, no exception; a story waiting for its Build waits too.
- `sys171_a_story_run_in_flight_finishes_and_is_saved_while_nothing_new_starts`:
  the Test run ends in `building`; its Build run and a story of a second
  feature do not start.
- `sys171_after_resume_the_ready_story_starts_on_the_next_pass`.
- All three fail today because the scheduler starts runs during a pause.
- Tests of `b42-feature` and the crates that depend on it: 920 run, 917 passed;
  the 3 failures are the new tests. `cargo fmt --check` is clean.
- No test for "a wait prints its own text": it holds already. `sched.rs` prints
  the tick's error as it is for story and Accept ticks. The existing test
  `issue204_the_story_lane_logs_why_a_story_waits` in
  `crates/b42-feature/tests/sched.rs` covers the story line; no test covers the
  Accept line.

## Assumptions

- ASSUMPTION: the spec's line about a wait's text asks for no change in
  `sched.rs`. The lines that say "waits for the plan window" are in
  `b42-wire` (`daemon.rs`, `features.rs`), which story `runs` changes.
- ASSUMPTION: a Build run that would follow a run in flight is new work, so it
  waits for `resume`, even though the story already holds a slot.
- ASSUMPTION: the scheduler need not hold the Accept tick itself; the runner
  refuses its run (story `runs`). No test here asks either way.

## Owner answers

none

## Next

- In `Slots::take`, ask `b42_store::pause::current` before the early return for
  a job that already holds a slot, and return `Slot::Held`. The second test
  depends on this order.
- The doc comments on `Slot::Held` and the module could name the pause.
