# Handoff: Cut #179

## State

- Wrote `docs/features/179/stories.toml`: 17 stories, `F179.1` to `F179.17`.
- SYS-90 to SYS-99 are each built by at least one story.
- Order: schema, then the new crate `b42-auto`; rules, classification and
  authorship side by side; then the pass, review, CLI, board; then undo per
  lane; the demo last.
- One existing test is named to change: the table list in `schema.rs`.
- No code, requirement, arc42, ADR or design file changed. Nothing was run.

## Assumptions

- ASSUMPTION: the `switch` story can add every dependency the later stories
  need, so none of them touches a manifest or `Cargo.lock`. A story that finds
  one missing cannot add it within its paths.
- ASSUMPTION: `b42-auto` depends on `b42-store`, `b42-inbox` and third-party
  crates only, so that the lanes and the queue can depend on it.
- ASSUMPTION: new port methods and arguments can be added so that existing
  tests still compile (defaults, new functions beside old ones).
- ASSUMPTION: the lanes can build the live revert port inside `b42-wire`
  without a change to `b42d`, so the bug and feature undo run side by side.
- ASSUMPTION: the board's key is `a`, and `k` and `u` keep and undo in its
  list.
- ASSUMPTION: the queue story of authorship builds the "whole diff judged"
  rule of ADR-0033 point 7.
- ASSUMPTION: `crates/b42-auto/**` joins `ask` in `bureau42.toml`, as Design
  asked. SYS-94's list of files that wait is unchanged.

## Owner answers

The answers of 2026-12-27 as `feature.md` records them: a time is always set;
ADR and stakeholder requirement changes wait; a deploy may be approved unless
the risk of losing data is high; such a risk waits; bug fixes are decided
within these rules.

## Next

For the owner:

- Design's recommendation is still open: add `crates/b42-auto/**` and
  `crates/b42-queue/**` to the files that wait (SYS-94). Until then auto mode
  may approve a change to its own rules.
- Several stories change protected paths (migration, manifests,
  `bureau42.toml`, CI, queue, lanes), so their merges ask you.
- "Within 2 minutes" (SYS-92) is not proven, and no story measures it.
- Undo is stories 12 to 16, a large part of the plan.

For Test and Build:

- `b42-wire/tests/common`, `b42-bug/tests` and `b42-feature/tests` helpers are
  shared; a new test file should keep its own helpers where it can.
- This feature's migration makes its own deploy high risk, so it waits.
