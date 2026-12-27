# Handoff: Cut #188

## State

- Rerun after the design was corrected. `docs/features/188/stories.toml` keeps
  its 8 stories, ids and numbers, F188.1 to F188.8. Every SYS-110 to SYS-117
  is built by at least one. SYS-86 is reused.
- Changed specs: `first-rule` now follows arc42 05 "What it waits for"
  (unknown or unreadable usage and a window that cannot be judged are waits);
  `command` promises no start while the usage is not known; `plan-bugs` updates
  the look test's Plan tab reference.
- Changed paths: `start-key` may also update the look references, as the key is
  named in the hint line. It runs after `plan-bugs`, so they do not overlap.
- Order: `first-rule` first. Then `hold`, `bug-lane`, `command` and
  `board-line` can run side by side. `chat-command` follows `command`.
  `plan-bugs` follows `command` and `board-line`. `start-key` is last.
- One existing test is named to change: the table list test in
  `b42-store/tests/schema.rs`, in `first-rule`.
- Decided from reading only. Nothing was run or tested; no spike.

## Assumptions

- ASSUMPTION: F149's `chat-prompt` is merged before `chat-command` runs, and
  its `roadmap-tab` and `pane-actions` before `plan-bugs` runs. `after` can
  only name stories of this plan, so the file cannot express this.
- ASSUMPTION: after F149 the Plan tab keeps the file names of F149's plan
  (`plan.rs`, `plan_render.rs`, `selected_render.rs`), which the paths of
  `plan-bugs` and `start-key` rely on.
- ASSUMPTION: F149 puts the Plan tab's look reference under
  `crates/b42-board/tests/look/` or in `plan-tab.png`. No existing test is
  named to change for it.
- ASSUMPTION: F149's stories leave no test that fails when `PlanView` gets a
  list of bugs.
- ASSUMPTION: the names of the new test files are suggestions.
- ASSUMPTION: the design's own assumptions, listed in `feature.md`, hold.

## Owner answers

none

## Next

- Approve the plan only once the F149 stories named above are merged, or hold
  `chat-command`, `plan-bugs` and `start-key` until then. The command, the
  hold, the bug lane and the board line do not wait for F149.
- Until `hold` and `bug-lane` are both merged, `b42 bug start` records the
  choice and answers, but does not yet fully put the bug first.
- Tests of the hold need the real `run_step` with a fake container runtime.
- One consequence for the owner: while the chosen bug waits, for the plan
  window, a usage that cannot be read or another bug step of its repository,
  nothing else starts anywhere.
