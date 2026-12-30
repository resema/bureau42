# Handoff: story `scheduler` of feature #234, Build

## State

- `Slots::take` asks `b42_store::pause::current` beside `hold::held` and returns
  `Slot::Held`. It asks before the early return for a story that already holds a
  slot, so the next run of a story in flight waits too. Doc comments name the
  pause.
- **One of the three new tests still fails:**
  `sys171_after_resume_the_ready_story_starts_on_the_next_pass`, at line 256
  (`ticks_of("a")` is 2, the test expects 1). The other two pass.
- I believe that assertion is wrong. After resume the story goes from `ready` to
  `testing`, and the same pass ticks it again to ask CI. The fake records that
  second tick too. The lines before it pass: the story is `testing` and stamped
  as started.
- The existing test `sys37_one_scheduler_per_repository` expects two ticks for
  the same `ready` to `testing` step. I tried ending the drive when a story
  enters `testing`: it broke that test and two in `e2e.rs`. I removed it.
- Tests of `b42-feature`, `b42`, `b42-board`, `b42-acceptance`, `b42-wire` and
  `b42d`: 920 run, 919 passed, 1 failed (the one above). `cargo fmt --check` and
  clippy for `b42-feature` with `-D warnings` are clean.

## Assumptions

- ASSUMPTION: the spec's line about a wait's own text needs no change in
  `sched.rs`, which already prints a tick's error as it is (as the Test step
  found).
- ASSUMPTION: the scheduler does not hold the Accept tick; the runner refuses
  its run (story `runs`).
- ASSUMPTION: a pause adds no log line of its own in the scheduler, like a
  deploy hold.

## Owner answers
Inbox item 438:

```text
Question:
May `sys171_after_resume_the_ready_story_starts_on_the_next_pass` expect 2 ticks at line 256 instead of 1? The scheduler asks CI in the same pass, as existing tests require. Until the test changes, CI stays red.

Answer:
Claude on the owner's behalf (delegation to 02:30 CET): yes, expect 2 ticks at line 256 of sys171_after_resume_the_ready_story_starts_on_the_next_pass.
```

## Next

- QUESTION: May `sys171_after_resume_the_ready_story_starts_on_the_next_pass`
  expect 2 ticks at line 256 instead of 1? The scheduler asks CI in the same
  pass, as existing tests require. Until the test changes, CI stays red.
- A pause that begins between a story's start and its drive task's first check
  leaves the story `ready` but stamped as started. No run starts.
