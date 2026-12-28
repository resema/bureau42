# Handoff: Design #209

## State

- Added ADR-0063 (proposed): an adoption is a row in Postgres with the text
  taken, and holds until someone other than the owner changes title or body.
  It replaces ADR-0001's sentence that the label is the trigger.
- Added the #209 parts of arc42 sections 3, 5, 6 and 8. Section 7 is
  unchanged: the feature deploys nothing new, only one migration.
- No code, test or requirement changed. Nothing was run or tried.
- The author check of PR #207 is not in this checkout: no `edited_by_others`,
  and `open_issues` in `crates/b42-wire/src/github.rs` takes every open issue
  with the label. The design rests on the issue's description of #207.
- Steps read the stored title and body of a bug or feature, not the issue, and
  intake never overwrites a stored copy.

## Assumptions

- ASSUMPTION: #207 is merged before this is built, filters in `github.rs`, and
  raises one Inbox item per issue that can be matched to repository and number.
- ASSUMPTION: GitHub's API gives, for one issue, the body's edit history with
  editor and time, and title renames with actor and time. Not checked.
- ASSUMPTION: `gh` on the owner's host is logged in as someone who may read
  that history, and "the owner" is the account #207 means by it.
- ASSUMPTION: `b42 adopt` also replaces the stored text of recorded work on
  which no step has started. Without this, adopting again would not take the
  new text for a feature already in `later`.
- ASSUMPTION: work on which a step has started keeps its text; the command
  says so.
- ASSUMPTION: a stranger's change ends the adoption even if undone or followed
  by the owner's edit.
- ASSUMPTION: invisible format characters are shown too, not only control
  characters.

## Owner answers

none

## Next

For the owner, at T1 or T2:

- "Adopting again takes the new text" holds only until a step has started. A
  bug starts at once, so it usually keeps the text first recorded.
- A step's container can reach GitHub, so an agent can read a stranger's later
  edit or comment there on its own. bureau42 does not hand it over, but this
  design does not prevent it.

For Cut and Build:

- Check first that #207 is on the default branch. Read what its check covers:
  if it watches the body only, the title must be added.
- Read how #207 remembers that it told the owner, and what it does with
  recorded work whose issue is edited. This design changes neither, except
  that adopting resets the "told once" mark.
- If #207 brought a requirement that repeats SYS-157, keep one and deprecate
  the other.
- The fake GitHub needs authors and change histories.
