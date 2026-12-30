# Rebase handoff, feature 190

## State

- Merged `origin/main` into `feature/190` with a merge commit.
- Five files were in conflict: `docs/arc42/05-building-blocks.md`,
  `06-runtime-view.md`, `08-crosscutting-concepts.md`,
  `docs/requirements/stakeholder.md` and `system.md`.
- Both sides are kept: the default branch's text first, then feature 190's.
  Against either parent, these five files have added lines only.
- In the three arc42 files, the two sides had edited the same intro sentence.
  Feature 190's version now stands as a paragraph of its own after the default
  branch's paragraphs, with the shared first line repeated. No wording changed.
- No conflict marker is left. No SYS or StR heading appears twice, and each of
  ADR-0053 to ADR-0056 has a number of its own. No ID was changed.
- No code was edited and no tests were run.

## Assumptions

- ASSUMPTION: several "This file so far holds only" paragraphs may stand side
  by side, as the default branch already has them that way.
- ASSUMPTION: feature 190's sections belong at the end of each file, after all
  of the default branch's sections.

## Owner answers

none

## Next

- Some of feature 190's text describes the branch as it was before this merge
  and was left as written. SYS-122's introduction in `system.md` says F188 and
  ADR-0043 are not in this branch. `08-crosscutting-concepts.md` says F188 is
  not in this branch and places ADR-0036 "on the default branch". ADR-0043 and
  ADR-0036 are both in the branch now. Its ADRs and feature files may say the
  same; they were not checked.
- The default branch brought in features whose behaviour may touch this design,
  such as auto mode (F179), questions to the owner (F201) and the bug put first
  (F188). The design was not reviewed against them in this step.
