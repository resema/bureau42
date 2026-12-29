# Rebase handoff, feature 209

## State

- Merged `origin/main` (`a72b200`) into `feature/209` with a merge commit. The
  earlier merges on the branch, that of `1b003d6` among them, are unchanged.
- Five files were in conflict: `docs/arc42/05-building-blocks.md`,
  `06-runtime-view.md` and `08-crosscutting-concepts.md` in the same folder,
  `docs/requirements/stakeholder.md` and `docs/requirements/system.md`.
- In each conflict the default branch's text (feature 199) now comes first and
  the text of feature 209 follows it. No wording was changed.
- No ID was changed. The StR and SYS headings and the ADR file names show no
  number twice.
- The merge brought in code from the default branch, PR #207 among it. No build
  or test was run.
- `markdownlint-cli2` was not run: it is not installed where this step ran. A
  search of the conflicted files and this handoff found one line over 80 bytes,
  in `system.md`, which is not from this merge's conflicts.
- The design of feature 209 is now out of date about PR #207. It says the
  author check is not on the default branch; it is, in
  `crates/b42-wire/src/github.rs`.

## Assumptions

- ASSUMPTION: the intro paragraphs that begin "This file so far holds only"
  stay separate, one per feature, as the default branch keeps them.

## Owner answers

- The owner's note on this run: keep the default branch's sections and add
  those of feature 209 after them, change no wording, renumber no ID on the
  default branch, and run `markdownlint-cli2` before pushing.

## Next

- QUESTION: PR #207 is now on the default branch. Should the design of feature
  209 merge as it is, with Build following its fallback ("build on it"), or
  should Design run again against the code first?
- What differs in the code, as read in `github.rs`: the check sits in the
  listing that `open_bugs` and `open_features` share, while ADR-0065 wants it
  out of the listing. It looks at changes of the body, not the title, made
  since the label was set. Setting the label again accepts a changed body. Its
  "left alone" item has the one option `ok`.
- Statements that are now wrong stand in ADR-0065, arc42 5 and 6,
  `stories.toml` and the Cut handoff. This step did not reword them.
