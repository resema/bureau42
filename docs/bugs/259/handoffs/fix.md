# Bug #259: fix handoff

## State

A wait for a story slot is now visible. `cargo nextest run --workspace
--profile ci` passes (1279 passed, 3 skipped), both tests of
`crates/b42/tests/bug259.rs` among them. Clippy (`--all-targets -D warnings`)
is clean. No test file was changed.

- Migration `0054_story_slot_wait.sql` adds `stories.slot_wait_since`.
- When the cap leaves a story without a slot, the scheduler sets the column and
  logs `b42d: story <feature id>/<story>: waits for a story slot, ...`, once
  per wait. This holds for `ready`, `building` and `queued` stories.
- The column is cleared when the story gets a slot, or when a pass finds that it
  needs no run any more or its feature is not `planned` or `building`.
- `b42 stuck` lists such a story after one hour as
  `demo F3.2: story waiting for a slot since ...`.
- The observer raises one `stuck` Inbox item for it, as for a step or a queue
  entry, and closes it when the wait ends.
- No test covers the clearing of the column or the Inbox item of a story.

The cap itself is unchanged: Resolve still takes a story slot. So F184.3 and
F188.1 will be reported, but this fix does not let them run.

## Assumptions

- ASSUMPTION: the limit of the stuck-check is one hour (`SLOT_WAIT`).
- ASSUMPTION: the observer's Inbox item is wanted, because the issue names the
  missing item. SYS-77 and SYS-79 name daemon, step and queue entry only, and
  no requirement text was changed.
- ASSUMPTION: only the cap starts a wait. A held plan window or a deploy hold
  does not. A wait that already began stays listed during such a hold.
- ASSUMPTION: "once per wait" also holds across a daemon restart, so a restart
  does not log the same wait again.
- ASSUMPTION: every `ready` story left without a slot waits, not only the
  oldest one.

## Owner answers

none

## Next

- QUESTION: Should Resolve of a conflict take no story slot, like the Accept
  step? It was not done here. If yes,
  `sys37_a_resolve_run_counts_against_the_cap` and
  `sys37_a_resolve_waits_while_the_cap_is_taken_by_a_building_story` in
  `crates/b42-feature/tests/sched.rs` must change, and so must the two tests of
  `bug259.rs`, which need the Resolve to wait.
- QUESTION: Is one Inbox item for each story that waits over an hour right? With
  a full cap and many `ready` stories this gives many items at once. The other
  choices are a longer limit, or `b42 stuck` without an item.
- The slot bug that the issue mentions (why no slot came free) is not covered.
