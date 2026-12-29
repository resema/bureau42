# Rebase handoff, feature #199

## State

`origin/main` (with feature #190) is merged into `feature/199` again, with a
new merge commit. The earlier commits are unchanged.

Five files were in conflict: arc42 05, 06 and 08, `stakeholder.md` and
`system.md`. Both sides are kept, the default branch's text first and the
feature's after it. In arc42 05, 06 and 08 the feature's introductory
paragraph follows those of the default branch, with the lines it shared with
them repeated so that it reads whole. No ID was changed and no code was edited
by hand.

Checked: no conflict marker is left, and no heading is repeated in arc42 05 to
08. `markdownlint-cli2` is not installed here, so it was not run. No tests
were run.

## Assumptions

- ASSUMPTION: the default branch's text counts as the older one in every
  conflict, so it comes first.
- ASSUMPTION: the owner's note on markdownlint is met by the fix already on the
  branch, and this step only has to merge the default branch again.

## Owner answers

The note on this rerun: "markdownlint errors fixed on the branch (line
wrapping only; F190 also two headings made unique); local markdownlint-cli2:
0 issues."

## Next

CI's `markdown` check is the first lint run on this merge.

The arc42 files 05 to 08 have several "This file so far holds only" paragraphs
that contradict one another. They were left as written, since this step
rewords nothing. A later documentation change could make them one.
