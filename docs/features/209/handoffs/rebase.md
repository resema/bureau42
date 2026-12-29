# Rebase handoff, feature 209

## State

- Merged `origin/main` (`08f2a56`) into `feature/209` with a merge commit.
- Five files were in conflict: `docs/arc42/05-building-blocks.md`,
  `06-runtime-view.md` and `08-crosscutting-concepts.md` in the same folder,
  `docs/requirements/stakeholder.md` and `docs/requirements/system.md`.
- Each holds the default branch's text as it is, followed by the text of
  feature 209. In the three arc42 files the intro paragraph of feature 209 is
  a paragraph of its own after those of the default branch.
- No ID was changed, and no requirement ID or ADR number occurs twice.
- No conflict was in code. No build or test was run.

## Assumptions

- ASSUMPTION: the default branch's text goes first, as it was merged earlier,
  also where this leaves requirement numbers out of numeric order.
- ASSUMPTION: the several "This file so far holds only" paragraphs stay
  separate, as the default branch already keeps one per feature.

## Owner answers

none

## Next

- The design of feature 209 says the author check of PR #207 is not on the
  default branch. That still holds: `edited_by_others` is not found under
  `crates` on `origin/main`.
- The default branch brought in new code, among it features 188 and 201 and
  renumbered migrations. The design of feature 209 was not checked against it.
