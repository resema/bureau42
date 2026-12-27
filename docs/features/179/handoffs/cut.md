# Handoff: Cut #179

## State

- Updated `docs/features/179/stories.toml` for the second Design run: now 18
  stories, `F179.1` to `F179.18`. Numbers 1 to 17 are unchanged.
- New: `restricted-run` (F179.18), the restricted command of the deciding run
  (ADR-0035 point 6). `decide-run` (F179.9) now comes after it and only wires
  it up.
- `author-lanes` (F179.6) also takes the pack and the playbooks of arc42 08
  "Who answered".
- `decide-run` also covers the pane feed and herdr as readers of `step_runs`.
- Specs cite ADR-0035 where they cited ADR-0033.
- SYS-90 to SYS-99 are each built by at least one story.
- One existing test is named to change: the table list in `schema.rs`.
- No code, requirement, arc42, ADR or design file changed. No test was run.

## Assumptions

- ASSUMPTION: the `switch` story can add every dependency the later stories
  need, so none of them touches a manifest or `Cargo.lock`. A story that finds
  one missing cannot add it within its paths.
- ASSUMPTION: `restricted-run` needs no new dependency, also not for its tests;
  it runs beside `switch` and may not touch a manifest.
- ASSUMPTION: a story of its own for point 6 is better than the one
  `decide-run` that Design's handoff names, as it is smaller to review.
- ASSUMPTION: `b42-auto` depends on `b42-store`, `b42-inbox` and third-party
  crates only, so that the lanes and the queue can depend on it.
- ASSUMPTION: new port methods and arguments can be added so that existing
  tests still compile (defaults, new functions beside old ones).
- ASSUMPTION: the lanes can build the live revert port inside `b42-wire`
  without a change to `b42d`, so the bug and feature undo run side by side.
- ASSUMPTION: the board's key is `a`, and `k` and `u` keep and undo in its
  list.
- ASSUMPTION: the `author` story builds the "whole diff judged" rule of
  ADR-0035 point 7.
- ASSUMPTION: `crates/b42-auto/**` joins `ask` in `bureau42.toml`, as Design
  asked. SYS-94's list of files that wait is unchanged.

## Owner answers

The answers of 2026-12-27 as `feature.md` records them: a time is always set;
ADR and stakeholder requirement changes wait; a deploy may be approved unless
the risk of losing data is high; such a risk waits; bug fixes are decided
within these rules.

## Next

For the owner:

- The restriction of the deciding run is not proven. Run the ignored real-CLI
  test of F179.18 before using auto mode for the first time.
- Design's recommendation is still open: add `crates/b42-auto/**`,
  `crates/b42-queue/**` and `crates/b42-agent-claude/**` to the files that wait
  (SYS-94). Until then auto mode may approve a change to its own rules.
- Several stories change protected paths (migration, manifests,
  `bureau42.toml`, CI, queue, lanes, playbooks, agent launch), so their merges
  ask you.
- "Within 2 minutes" (SYS-92) is not proven, and no story measures it.
- Undo is stories 12 to 16, a large part of the plan.

For Test and Build:

- `b42-wire/tests/common`, `b42-bug/tests` and `b42-feature/tests` helpers are
  shared; a new test file should keep its own helpers where it can.
- This feature's migration makes its own deploy high risk, so it waits.
