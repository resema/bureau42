# Rebase handoff, feature 209

## State

- Merged `origin/main` (`1b003d6`) into `feature/209` with a merge commit. The
  earlier merges on the branch are unchanged.
- Five files were in conflict: `docs/arc42/05-building-blocks.md`,
  `06-runtime-view.md` and `08-crosscutting-concepts.md` in the same folder,
  `docs/requirements/stakeholder.md` and `docs/requirements/system.md`.
- Each now holds the text of feature 190 from the default branch, followed by
  the text of feature 209. In the three arc42 files the intro paragraph of
  feature 209 is a paragraph of its own after that of feature 190.
- In `05-building-blocks.md` the code fence and table header that the two sides
  shared are now written once for each section.
- No ID was changed. The StR and SYS headings and the ADR file names show no
  number twice.
- The merge brought in documents only, those of feature 190 among them. No build
  or test was run.

## Assumptions

- ASSUMPTION: the text of feature 190 goes first, as the default branch had it
  before this merge.
- ASSUMPTION: the several "This file so far holds only" paragraphs stay
  separate, as the default branch already keeps one per feature.

## Owner answers

- The merge queue failed on the markdown check. The owner's note says the errors
  are fixed on the branch (line wrapping; in F190 also two headings made
  unique). Those fixes are kept as they are.

## Next

- The design of feature 209 says the author check of PR #207 is not on the
  default branch. That still holds: `edited_by_others` is not found under
  `crates` on `origin/main`.
- Features 190 and 209 each plan a migration with the next free number. The one
  built second takes the number after the first.
