# Handoff: Cut #190

## State

- `docs/features/190/stories.toml` cuts the feature into seven stories that
  build SYS-120 to SYS-128.
- Order: 1 `run-cli`, then 2 `codex-budget`. After 2, stories 3
  `runner-limit` then 4 `story-gate` run beside 5 `cost-limits` then 6
  `board-limits`. Story 7 `lanes-demo` comes after 4 and 6.
- This rerun keeps the seven stories, their numbers and their order. Changes:
  - `cost-limits` names one changed test,
    `sys45_the_cost_line_has_today_the_window_and_the_runs_in_flight`. This
    closes the open finding of the Design handoff.
  - `runner-limit` cites ADR-0054 and may also touch
    `crates/b42-runner/src/spec.rs`, where the run mode is read.
- Read in the code: `roadmap::claim` exists, and nothing outside its tests
  calls it. F188's hold was not found by the first Cut run.
- Nothing was built, run or tested.

## Assumptions

- ASSUMPTION: the `--demo` data of the board, cost pane and cost line carry no
  Codex figures or limits. So the exact demo line in `crates/b42/tests/cli.rs`
  and the look test stay true. The real panes always show them.
- ASSUMPTION: the Codex part of the cost line comes after `running now` and
  before `4 data ›`. One assertion of one existing test changes for it.
- ASSUMPTION: story 5 can leave the unit tests inside
  `crates/b42-board/src/cost.rs` true: it keeps the signature of `line` for
  them. If it adds fields to `RunInput`, their helper `run` needs the same
  fields, and Build may make that edit in the source file.
- ASSUMPTION: #189 is merged before story 2 is built. It is not in this branch
  (`settings.rs` still refuses `[agent]`).
- ASSUMPTION: this feature does not wire the lane's claim from `next` or the
  feature cap (SYS-83). If they are on main by then, a held Shape run must undo
  the claim.
- ASSUMPTION: the hold of a bug put first is joined with the gate in story 4
  only if F188 is on main by then. Else F188 has to do it.
- ASSUMPTION: the scheduler's and lanes' existing handling of `PlanWindowHeld`
  keeps its name; only the log text changes.
- ASSUMPTION: the assumptions of `feature.md` and of the Design handoff hold.

## Owner answers

none

## Next

- The migration of story 1 takes the next free number. It is a protected path,
  as is `crates/b42-wire/src/agent.rs` of story 3, so their pull requests need
  the owner's word.
- Story 7's scenario tests may find that the daemon's passes cannot be driven
  with a fake runtime (`RoutedRunner` is fixed to Docker). Its paths do not
  include a change to that; `AgentRunner::execute` is generic over the runtime.
- The feature's acceptance file, `crates/b42-acceptance/tests/f190.rs`, is in
  no story's paths: the Accept step writes it.
- The open points for the owner in the Shape and Design handoffs stand.
