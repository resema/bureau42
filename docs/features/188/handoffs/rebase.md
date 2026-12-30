# Rebase handoff, feature #188

## State

- Merged `origin/main` into `feature/188` again, with one new merge commit on
  top of the earlier one. It brings in, among others, feature #201 and bug #208.
- Five files conflicted: arc42 `05`, `06` and `08`, and
  `docs/requirements/stakeholder.md` and `system.md`.
- Both sides are kept. The text of #201 (from `main`) comes first and the text
  of #188 after it, the introductions included.
- Where the two sides shared a code fence's end and a table header (arc42 05),
  each section now has its own.
- One heading of #188 was renamed, as the owner's note asks: `### Data` in
  arc42 05 is now `### Data of a chosen bug first` (MD024).
- No ID changed. No code was edited by hand.
- `npx --yes markdownlint-cli2` (0.25.0, on Node 20, below its required 22)
  reports 0 issues in 161 files. No other tests were run.

## Assumptions

- ASSUMPTION: `main`'s text counts as the older one in every conflict, so it
  stands first, also where that puts StR-71 before StR-41 and SYS-140 to
  SYS-146 before SYS-110 to SYS-117.
- ASSUMPTION: the introductions of arc42 05, 06 and 08 are not to be combined,
  so each stands on its own.

## Owner answers

- The merge queue ended Failed on the Markdown check: "a second heading
  'Data'. Give the new heading a unique name (e.g. `Data of <building block>`),
  then merge again."

## Next

- Check before the build (ASSUMPTION: read from the documents, not tested):
  #201 holds a bug's Fix while a question of it is open (SYS-142). ADR-0043
  lets a `red` bug put first hold every other run while it has no run
  `running`, and does not know of questions. So putting such a bug first could
  stop all runs until the owner answers. The design of #188 should say whether
  an open question suspends the choice.
- Still open from the earlier merge: SYS-112 holds runs "of any bug or
  feature", while arc42 08 "Holds on new runs" speaks of every new run. It is
  not settled whether a bug put first also holds a `decide` run of auto mode.
- arc42 05, 06 and 08 have several introductions that start "This file so far
  holds only". None is complete alone. A later edit could make one list.
