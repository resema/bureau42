# Handoff: Cut #188

## State

- `docs/features/188/stories.toml` has 9 stories, F188.1 to F188.9, with the
  same ids and numbers as in the last plan. Every SYS-110 to SYS-117 is built
  by at least one. SYS-86 is reused.
- This rerun, the Check finding on `board-line`: the demo "the board names it
  until it starts" moved to `start-key`, which comes after `hold`. It is proven
  there with a real start, in `crates/b42-acceptance/tests/f188.rs`, now in the
  paths of `start-key`. `board-line` keeps its own tests of the line.
- Adding `hold` to the `after` of `board-line` was not taken: `b42-board` has
  no dependency on the runner, so the story could still not test a real start.
- From the earlier rerun: `chat-command` and `plan-bugs` come after
  `f149-gate`, and `start-key` after `plan-bugs`. The gate's only path is a
  test file, so it can ship no code. It passes as `satisfied` once F149 is
  there, and else ends in an exception.
- arc42 08 "Holds on new runs" is NOT yet corrected, as Cut may only change the
  plan. `hold` has that file in its paths, and its spec says what the text must
  say.
- Order: `first-rule` first. Then `hold`, `bug-lane`, `command` and
  `board-line` can run side by side. `f149-gate` follows `command` and
  `board-line`. Then `chat-command` and `plan-bugs`. `start-key` is last.
- One existing test is named to change: the table list test in
  `b42-store/tests/schema.rs`, in `first-rule`.
- Decided from reading only. Nothing was run or tested; no spike.

## Assumptions

- ASSUMPTION: a gate story is an acceptable way to make the order enforceable.
  `after` holds the three stories back in code; whether F149 is there is judged
  by the gate's Test step from its spec. The code only checks that the tests a
  `satisfied` verdict names exist, not that they cover F149.
- ASSUMPTION: after F149 the Plan tab keeps the file names of F149's plan
  (`plan.rs`, `plan_render.rs`, `selected_render.rs`), which the paths of
  `plan-bugs` and `start-key` rely on.
- ASSUMPTION: F149 puts the Plan tab's look reference under
  `crates/b42-board/tests/look/` or in `plan-tab.png`. No existing test is
  named to change for it.
- ASSUMPTION: F149's stories leave no test that fails when `PlanView` gets a
  list of bugs.
- ASSUMPTION: `b42-acceptance` can drive the real `run_step` with a fake
  container runtime and load the board; it lists both crates as dependencies.
- ASSUMPTION: the names of the new test files are suggestions, except
  `f188.rs`, which follows the repository's rule.
- ASSUMPTION: the design's own assumptions, listed in `feature.md`, hold.

## Owner answers

- Owner, 2026-12-27: keep ADR-0043 as designed.
- Owner, 2026-12-27: move `chat-command`, `plan-bugs` and `start-key` into a
  later plan, or make their order enforceable. The second was taken.
- Owner, 2026-12-27: correct arc42 08, a deploy hold also holds new merges.
  Passed to the `hold` story.

## Next

- If F149's `pane-actions` is not merged when `command` and `board-line` are,
  `f149-gate` raises an exception after one rerun. Answer `retry` once it is
  merged. This is intended. The other stories are not held by it.
- Because `start-key` waits for F149, the demo of the board line with a real
  start is proven only then, though `board-line` and `hold` can merge earlier.
- Until `hold` is merged, arc42 08 still says that the merge queue is held by
  nothing, which is wrong for a deploy hold.
- Until `hold` and `bug-lane` are both merged, `b42 bug start` records the
  choice and answers, but does not yet fully put the bug first.
- Tests of the hold need the real `run_step` with a fake container runtime.
- One consequence for the owner: while the chosen bug waits, for the plan
  window, a usage that cannot be read or another bug step of its repository,
  nothing else starts anywhere.
