# Rebase of feature #179

## State

`origin/main` is merged into `feature/179` with one merge commit. It brings
in, among other changes, the design of feature #184.

Five files were in conflict: `docs/arc42/05-building-blocks.md`,
`docs/arc42/06-runtime-view.md`, `docs/arc42/08-crosscutting-concepts.md`,
`docs/requirements/stakeholder.md` and `docs/requirements/system.md`. Each
keeps both sides, F179 before #184, in the order of their requirement and ADR
numbers. No ID was changed. F179 has StR-21 to StR-23 and SYS-90 to SYS-99.
Feature #184 has StR-31 to StR-33 and SYS-100 to SYS-106.

The first sentence of each of the three arc42 files was changed by both sides.
It is now one list that names F141, F149, F179 and #184 with their ADRs.

In `05-building-blocks.md` two headings were renamed so that every heading is
unique (owner's note, `MD024`):

- F179's `Data` is now `Data of auto mode` (the finding at line 182).
- #184's `Interfaces` is now `Interfaces of the limit and scan`.

`markdownlint-cli2` 0.25.0 reports 0 issues. It ran over the five files named
above and, through the repository's globs, all other Markdown files. It ran on
Node 20 although it asks for Node 22. No code tests were run.

## Assumptions

- ASSUMPTION: joining the two versions of each first sentence into one list is
  right, although the step otherwise keeps both texts word for word. Two
  sentences would each have said the file holds only its own side's features.
- ASSUMPTION: the two new heading names are acceptable.

## Owner answers

- "The markdown check failed: docs/arc42/05-building-blocks.md:182
  MD024/no-duplicate-heading (a heading text appears twice). Rename the second
  heading so every heading in that file is unique, then run markdownlint-cli2
  on the changed files before pushing."

## Next

The branch is not pushed. After the push, the checks of pull request #180 have
to run again.
