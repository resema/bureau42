# Handoff: Design #209

## State

- ADR-0064 (proposed) replaces ADR-0063 as a whole. ADR-0063 is unchanged.
- It keeps ADR-0063's adoption rule and fixes the two findings of Check:
  - A bug's text is fixed by a new mark, `bugs.text_taken_at`, not by the state
    `recorded`.
  - The rule applies to intake only. `open_bugs` keeps listing every open `bug`
    issue for the monitor and Accept; a new `intake_bugs` serves intake.
- arc42 sections 3, 5, 6 and 8 say the same. Section 7 is unchanged: the
  feature deploys nothing new, only one migration.
- `stories.toml` is unchanged, as Design may not edit it. It no longer matches
  the design; see Next.
- No code, test or requirement changed. Nothing was run or tried.
- The author check of PR #207 is not in this checkout: no `edited_by_others`,
  and `open_issues` in `crates/b42-wire/src/github.rs` takes every open issue
  with the label.

## Assumptions

- ASSUMPTION: #207 is merged before this is built, and raises one Inbox item
  per issue that can be matched to repository and number.
- ASSUMPTION: GitHub's API gives, for one issue, the body's edit history with
  editor and time, and title renames with actor and time. Not checked.
- ASSUMPTION: `gh` on the owner's host is logged in as someone who may read
  that history, and "the owner" is the account #207 means by it.
- ASSUMPTION: `b42 adopt` also replaces the stored text of recorded work whose
  text no step has taken. Without this, adopting again would not take the new
  text for a feature already in `later`.
- ASSUMPTION: work whose text was taken keeps it; the command says so.
- ASSUMPTION: a bug whose run was refused before it was recorded counts as not
  started. A daemon that dies between the mark and the run leaves it fixed.
- ASSUMPTION: an open issue that is not accepted counts as open for the monitor
  and Accept, also when it carries their marker.
- ASSUMPTION: a stranger's change ends the adoption even if undone or followed
  by the owner's edit.
- ASSUMPTION: invisible format characters are shown too, not only control
  characters.

## Owner answers

none

## Next

For the owner, at T1 or T2:

- "Adopting again takes the new text" holds only until the lane takes the text.
  A bug starts at once, so it usually keeps the text first recorded.
- A step's container can reach GitHub, so an agent can read a stranger's later
  edit or comment there on its own. This design does not prevent it.
- An issue that is not accepted but carries a marker of the monitor or Accept
  holds back their own bug issue until it is closed or adopted.

For Cut, `stories.toml` needs these changes before Build:

- `s1`: cite ADR-0064. The migration also adds `bugs.text_taken_at` and sets it
  for bugs that have a run or are past `recorded`.
- `s3`: add `crates/b42-bug/src/ports.rs`, `lane.rs`, `fakes.rs` and lane and
  monitor/Accept tests (`crates/b42-feature/tests/`). Split `open_bugs` and
  `intake_bugs`, and test both as in arc42 8. Its `changes_tests` entry for
  `sys1_open_bugs_lists_issues_not_pull_requests` should no longer be needed.
- `s3` or a story of its own: the lane sets and clears the mark, with the tests
  of arc42 8. It must be in before `s4`.
- `s4`: replace a bug's copy only while `recorded` with an empty mark, with a
  test that a bug with a failed reproduce back in `recorded` keeps its text.
- `s2` and `s4` otherwise stand.

For Build:

- Check first that #207 is on the default branch. Read what its check covers:
  if it watches the body only, the title must be added. If it filters the
  listing behind `open_bugs`, move the filter to intake.
- Read how #207 remembers that it told the owner, and what it does with
  recorded work whose issue is edited. This design changes neither, except
  that adopting resets the "told once" mark.
- If #207 brought a requirement that repeats SYS-157, keep one and deprecate
  the other.
- The fake GitHub needs authors and change histories.
