# Rebase handoff, feature #201

## State

- Merged `origin/main` into `feature/201` with a merge commit. No commit was
  rewritten.
- Five files were in conflict: `docs/arc42/05-building-blocks.md`,
  `docs/arc42/06-runtime-view.md`,
  `docs/arc42/08-crosscutting-concepts.md`,
  `docs/requirements/stakeholder.md` and `docs/requirements/system.md`.
- Both sides are kept. In each file the default branch's text (F179, #184)
  comes first and the F201 text after it.
- Both sides had rewritten the opening "This file so far holds only ..."
  sentence of the three arc42 files. Both versions stand, as two paragraphs.
- Where the two sides shared a line (that sentence's first line, a table
  header), it is repeated so that each side's text is complete.
- No ID was changed, and no requirement or ADR number appears twice.
- No code was changed. No tests were run; the conflicts were in documents only.

## Assumptions

- ASSUMPTION: the two opening paragraphs are better left side by side than
  combined, because this step may not reword or merge text.
- ASSUMPTION: the default branch's text counts as the older one in every
  conflict.

## Owner answers

none

## Next

- In the three arc42 files, each opening paragraph says the file holds "only"
  its own features. Read alone, each is now incomplete. A later change could
  combine them into one sentence.
- SYS-92 (#179) lists the item kinds auto mode answers, and `question` is not
  among them. This agrees with SYS-146 (#201).
