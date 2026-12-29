# Rebase handoff, feature #199

## State

`origin/main` is merged into `feature/199` with a merge commit. Six files were
in conflict: arc42 05, 06, 07 and 08, `stakeholder.md` and `system.md`. Both
sides are kept, the default branch's text first and the feature's after it.
No ID was changed. No code was edited by hand. No tests were run.

In arc42 07, added by both sides, there is one title. The two introductory
paragraphs stand together under it, then the sections of #184, then those
of #199. In arc42 05, 06 and 08 the feature's introductory paragraph
follows those of the default branch, with its first line repeated so that
it reads whole.

## Assumptions

- ASSUMPTION: the default branch's text counts as the older one in every
  conflict, so it comes first.
- ASSUMPTION: the two introductory paragraphs of arc42 07 may stand together
  above all sections, so that neither falls under the other side's section.

## Owner answers

none

## Next

The arc42 files 05 to 08 now have several "This file so far holds only"
paragraphs that contradict one another. They were left as written, since this
step rewords nothing. A later documentation change could make them one.
