# Rebase handoff, feature #188

## State

- Merged `origin/main` into `feature/188` with a merge commit.
- Five files conflicted: arc42 `05`, `06` and `08`, and
  `docs/requirements/stakeholder.md` and `system.md`.
- Both sides are kept word for word. The default branch's text comes first and
  the feature's text after it, the introductions included.
- Where the two sides shared a code fence's end and a table header (arc42 05),
  each section now has its own.
- No ID changed. No code was edited by hand.
- No tests were run.

## Assumptions

- ASSUMPTION: `main`'s text counts as the older one in every conflict, so it
  stands first, also where that puts StR-41 after StR-33.
- ASSUMPTION: the two sides' introductions of arc42 05, 06 and 08 are not to be
  combined into one sentence, so both stand, one after the other.

## Owner answers

none

## Next

- arc42 05, 06 and 08 each have two introductions that start "This file so far
  holds only". Each names only its own side's features, so neither is complete
  alone. A later edit could make one list of them.
- Check before the build: auto mode (F179, from `main`) has `decide` runs with
  no bug and no feature. SYS-112 holds runs "of any bug or feature", while
  arc42 08 "Holds on new runs" speaks of every new run. It is not settled here
  whether a bug put first also holds a `decide` run.
