# Handoff: Cut #188

## State

- Wrote `docs/features/188/stories.toml` with 8 stories, F188.1 to F188.8.
  Every SYS-110 to SYS-117 is built by at least one. SYS-86 is reused.
- Order: `first-rule` first. Then `hold`, `bug-lane`, `command` and
  `board-line` can run side by side. `chat-command` follows `command`.
  `plan-bugs` follows `command` and `board-line`, as it shares `main.rs` and
  board files with them. `start-key` is last.
- One existing test is named to change: the table list test in
  `b42-store/tests/schema.rs`, in `first-rule`.
- Changes to the migrations and `b42-wire/src/agent.rs` are on `ask` paths,
  so those merges need the owner.
- Decided from reading only. Nothing was run or tested; no spike.

## Assumptions

- ASSUMPTION: F149's `chat-prompt` is merged before `chat-command` runs, and
  its `roadmap-tab` and `pane-actions` before `plan-bugs` runs. None of the
  three was found in the code. `after` can only name stories of this plan, so
  the file cannot express this.
- ASSUMPTION: after F149 the Plan tab keeps the file names of F149's plan
  (`plan.rs`, `plan_render.rs`, `selected_render.rs`), which the paths of
  `plan-bugs` and `start-key` rely on.
- ASSUMPTION: the look test still passes with sample bugs in the demo data,
  within the bound F149 plans (40). So no look test is named to change; the
  bound was not measured.
- ASSUMPTION: F149.8 and F149.9 leave no test that fails when `PlanView` gets
  a list of bugs.
- ASSUMPTION: the test files named for new tests (`first.rs`, `first_bug.rs`,
  `first_lane.rs`, `bug_start.rs`, `first_line.rs`, `chat_bug_start.rs`,
  `plan_bugs.rs`, `start_key.rs`) are suggestions for names.
- ASSUMPTION: the design's own assumptions, listed in `feature.md`, hold.

## Owner answers

none

## Next

- Do not start `chat-command`, `plan-bugs` or `start-key` before the F149
  stories named above are merged. The command, the hold, the bug lane and the
  board line do not wait for F149.
- Until `hold` and `bug-lane` are both merged, `b42 bug start` records the
  choice and answers, but does not yet fully put the bug first.
- Tests of the hold need the real `run_step` with a fake container runtime.
- One consequence for the owner: while the chosen bug waits, for the plan
  window or another bug step of its repository, nothing else starts anywhere.
