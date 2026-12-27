# Handoff: Cut #179

## State

- Updated `docs/features/179/stories.toml` for the owner's note on the three
  findings of the Check step: now 19 stories, `F179.1` to `F179.19`. Numbers 1
  to 18 are unchanged.
- Finding 1: `undo-core` (F179.12) now has `protect.rs` in its paths. An undone
  approval of bureau42 no longer counts in the queue's earlier-approval lookup,
  and a test shows that the owner is asked again.
- Finding 2: `classify` (F179.4) leaves a protected-path item to the owner when
  no undo covers its pull request: Accept pull requests, and entries queued by
  hand with `b42 queue add`.
- Finding 3: new story `permission-author` (F179.19) words a run permission
  `deny` of bureau42 as bureau42's (`permission.rs`). It comes after `author`
  and `restricted-run`, whose paths cover the runner's sources. `demo` also
  comes after it.
- `restricted-run` (F179.18) builds the restricted command of the deciding run
  (ADR-0035 point 6). `author-lanes` (F179.6) takes the pack and the playbooks
  of arc42 08 "Who answered".
- SYS-90 to SYS-99 are each built by at least one story.
- One existing test is named to change: the table list in `schema.rs`.
- No code, requirement, arc42, ADR or design file changed. No test was run.

## Assumptions

- ASSUMPTION: an undo "covers" a pull request when the record of a bug, a story
  or a feature (its design pull request) holds the item's queue entry. So a
  lane's pull request that you queue again by hand, under a new entry, waits
  for you too.
- ASSUMPTION: an approval stops counting as soon as the undo is requested, and
  stays so when the undo fails.
- ASSUMPTION: the `switch` story can add every dependency the later stories
  need, so none of them touches a manifest or `Cargo.lock`. A story that finds
  one missing cannot add it within its paths.
- ASSUMPTION: `restricted-run` needs no new dependency, also not for its tests;
  it runs beside `switch` and may not touch a manifest.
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

- Note of 2026-12-27: fix the three findings the Check step left open, as it
  proposed: an undone approval of bureau42 no longer counts in the queue's
  earlier-approval lookup, with a test that the owner is asked again;
  protected-path items of pull requests that no undo covers (Accept pull
  requests, pull requests queued by hand) are left to the owner; the run
  permission answer words the author, built and tested by a story.
- The answers of 2026-12-27 as `feature.md` records them: a time is always set;
  ADR and stakeholder requirement changes wait; a deploy may be approved unless
  the risk of losing data is high; such a risk waits; bug fixes are decided
  within these rules.

## Next

For the owner:

- The design documents do not yet say two things of your note. The table of
  `feature.md` still lets auto mode decide every protected-path merge in
  bureau42's repository, and arc42 08 "Who answered" does not list the run
  permission answer. The story specs follow your note.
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
