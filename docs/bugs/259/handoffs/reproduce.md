# Bug #259: reproduce handoff

## State

Two tests in `crates/b42/tests/bug259.rs` show the bug. Both fail on the
current code. No product code is changed. `cargo fmt --all --check` and clippy
on the new test (`-D warnings`) are clean. The whole workspace test command was
not run, only this test binary.

Setup of both: `story_cap = 1`, story `a` is `testing`, story `b` is `queued`
with no queue entry id and the input of a failed merge-queue entry.

- `issue259_a_wait_for_a_slot_is_logged_once`: three scheduler passes log no
  line about `b`. One is expected.
- `issue259_a_long_wait_for_a_slot_is_stuck`: after the wait is two days old,
  `b42::stuck::look` lists nothing. It should list `demo F3.2`.

## Assumptions

- ASSUMPTION: the log line has the form of the other story lines
  (`b42d: story <feature>/b: ...`) and contains the word `slot`.
- ASSUMPTION: "once per wait" holds across passes of one daemon process.
- ASSUMPTION: the limit of the stuck-check is more than zero and at most two
  days. A wait that just began is not listed.
- ASSUMPTION: the stuck-check can only see the database (it is a process of its
  own), so the fix records the wait there or derives it from what is there. The
  test moves every `timestamptz` of the schema back two days, so it does not
  depend on which column holds the start of the wait.
- ASSUMPTION: the listed thing is named by the story reference (`demo F3.2`).

## Owner answers

none

## Next

- QUESTION: Should Resolve of a conflict take no story slot, like the Accept
  step? The issue marks this as an assumption, so no test asks for it.
- If the answer is yes, two existing tests in
  `crates/b42-feature/tests/sched.rs` assert the opposite and must change:
  `sys37_a_resolve_run_counts_against_the_cap` and
  `sys37_a_resolve_waits_while_the_cap_is_taken_by_a_building_story`. The
  module doc of `sched.rs` says the same as those tests.
- If the answer is yes, the two new tests must change too: `b` would no longer
  wait because of the cap. A `ready` story, or a held plan window, would be
  another way to make a story wait.
- `stories` has no column that says since when a story waits (no `updated_at`).
  The fix probably needs a migration or has to derive the time, for example from
  the failed queue entry.
- The tests are in `b42` because they need the scheduler and the stuck-check
  together. `b42` does not depend on `async_trait`, so the fake stepper spells
  the trait method out.
- The slot bug that the issue mentions (why no slot ever came free) is not
  covered here.
