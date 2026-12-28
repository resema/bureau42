# Handoff: Cut #190

## State

- `docs/features/190/stories.toml` cuts the feature into seven stories that
  build SYS-120 to SYS-128. Stories, numbers, order and the one changed test
  are as before.
- Order: 1 `run-cli`, then 2 `codex-budget`. After 2, stories 3
  `runner-limit` then 4 `story-gate` run beside 5 `cost-limits` then 6
  `board-limits`. Story 7 `lanes-demo` comes after 4 and 6.
- The owner's note of 2026-12-28 is planned in story 4, not yet done:
  - the gate reads a due plan usage before it judges a Claude step, with a
    test for an expired reading;
  - arc42 05 and 06 say so, and ADR-0053 is marked superseded by ADR-0054.
- ADR-0054 already names its amendment of ADR-0009 (its header and decision
  7). ADR-0053 still reads `proposed` on this branch.
- Cut changed no design file: this step may not, and an earlier attempt was
  rejected for it.
- Nothing was built, run or tested.

## Assumptions

- ASSUMPTION: of the two fixes the owner offered for finding 1, the gate reads
  the usage itself. It does not leave an unread window to the runner.
- ASSUMPTION: story 4 may make the doc edits the owner asked for. Its paths
  hold the four files.
- ASSUMPTION: #208 is only a comparison; it was not read.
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

- Owner, 2026-12-28: fix the two findings the Check step left open: (1) the
  scheduler gate must not wait for ever on an unread plan window; (2) mark
  ADR-0053 superseded by ADR-0054, which names the amendment of ADR-0009.

## Next

- Owner: until story 4 is merged, the design pull request still shows ADR-0053
  as `proposed`. Accept only ADR-0054. To have the design right before that,
  a Design rerun has to make the edits; story 4 then leaves them as they are.
- The migration of story 1 takes the next free number. It is a protected path,
  as is `crates/b42-wire/src/agent.rs` of story 3, so their pull requests need
  the owner's word.
- Story 7's scenario tests may find that the daemon's passes cannot be driven
  with a fake runtime (`RoutedRunner` is fixed to Docker). Its paths do not
  include a change to that; `AgentRunner::execute` is generic over the runtime.
- The feature's acceptance file, `crates/b42-acceptance/tests/f190.rs`, is in
  no story's paths: the Accept step writes it.
- The open points for the owner in the Shape and Design handoffs stand.
