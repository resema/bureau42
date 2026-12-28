# Handoff: Cut #190

## State

- `docs/features/190/stories.toml` cuts the feature into seven stories that
  build SYS-120 to SYS-128. Ids, numbers, order, paths and the one changed test
  are as before.
- Order: 1 `run-cli`, then 2 `codex-budget`. After 2, stories 3
  `runner-limit` then 4 `story-gate` run beside 5 `cost-limits` then 6
  `board-limits`. Story 7 `lanes-demo` comes after 4 and 6.
- Changed in this rerun, to follow the owner's note:
  - story 4: the cap leaves out only a `building` story with `green_sha` empty,
    no run going on and a held Build; a test for stories waiting for CI on
    their Build head while Claude's window is full;
  - story 3: a run is interactive only if its spec asks and the CLI can; a
    headless spec stays headless on Claude too.
- Kept: story 4 marks ADR-0053 "superseded by ADR-0054", and its gate reads no
  plan usage itself.
- The note is in the plan only. Cut may not change ADRs or requirements, and
  on this branch they do not carry it yet (see Next).
- Read in the code: no `decide` step exists on this branch, and no ADR-0036.
- Nothing was built, run or tested.

## Assumptions

- ASSUMPTION: `decide` and ADR-0036 come from other work, as the owner names
  them. Story 3 keeps such a step headless by never raising a spec's mode, and
  asks for no test of `decide` itself.
- ASSUMPTION: the owner's concern that the gate could wait for ever on an
  unread window is met by the daemon's usage loop, so the gate needs no read of
  its own.
- ASSUMPTION: story 4 may edit the status line of ADR-0053, as the owner asked.
- ASSUMPTION: the `--demo` data of the board, cost pane and cost line carry no
  Codex figures or limits. So the exact demo line in `crates/b42/tests/cli.rs`
  and the look test stay true. The real panes always show them.
- ASSUMPTION: the Codex part of the cost line comes after `running now` and
  before `4 data ›`. One assertion of one existing test changes for it.
- ASSUMPTION: story 5 can leave the unit tests inside
  `crates/b42-board/src/cost.rs` true: it keeps the signature of `line` for
  them. If it adds fields to `RunInput`, their helper `run` needs the same
  fields, and Build may make that edit in the source file.
- ASSUMPTION: #189 is merged before story 2 is built.
- ASSUMPTION: this feature does not wire the lane's claim from `next` or the
  feature cap (SYS-83). If they are on main by then, a held Shape run must undo
  the claim.
- ASSUMPTION: the hold of a bug put first is joined with the gate in story 4
  only if F188 is on main by then. Else F188 has to do it.
- ASSUMPTION: the scheduler's and lanes' existing handling of `PlanWindowHeld`
  keeps its name; only the log text changes.
- ASSUMPTION: the assumptions of `feature.md` and of the Design handoff hold.

## Owner answers

- Owner, 2026-12-28, last round: ADR-0053 reads "superseded by ADR-0054"; only
  ADR-0054 and ADR-0055 are up for acceptance.
- Same note: the cap leaves out only a `building` story with `green_sha` empty,
  no run going on and a held Build; a story waiting for CI still counts.
- Same note: a CLI without interactive sessions runs headless, and steps
  another decision makes headless (`decide`, ADR-0036) stay headless on Claude.
- Same note: keep the plan-usage gate point of the round before.
- Owner, 2026-12-28, earlier round: the gate must not wait for ever on an
  unread plan window.

## Next

- Owner: before you accept ADR-0054 and ADR-0055, note that their text and the
  requirements still lack your note. The plan has it; these do not:
  - ADR-0055 decision 2 does not say `green_sha` is empty;
  - ADR-0054 decision 7 and SYS-128 do not say that a step another decision
    makes headless stays headless. SYS-128 reads "each Claude run as an
    interactive session", which contradicts it for `decide`;
  - ADR-0053 still reads `proposed` until story 4 is merged.
- The migration of story 1 takes the next free number. It is a protected path,
  as is `crates/b42-wire/src/agent.rs` of story 3, so their pull requests need
  the owner's word.
- Story 7's scenario tests may find that the daemon's passes cannot be driven
  with a fake runtime (`RoutedRunner` is fixed to Docker). Its paths do not
  include a change to that; `AgentRunner::execute` is generic over the runtime.
- The feature's acceptance file, `crates/b42-acceptance/tests/f190.rs`, is in
  no story's paths: the Accept step writes it.
- The open points for the owner in the Shape and Design handoffs stand.
