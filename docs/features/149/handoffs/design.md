# Handoff: Design #149

## State

- Added `ADR-0028` (the owner's order: two columns on `features`, derived
  column, feature cap, claim) and `ADR-0029` (roadmap in three herdr panes,
  requirements copied into Postgres; replaces the tree of ADR-0019).
- Added the F149 blocks, scenarios and concepts to arc42 sections 5, 6 and 8.
  Sections 3, 4 and 7 have no file and got none.
- No code, requirement or `feature.md` changed. Nothing was run or tested;
  no spike.
- A later pass checked parts of this design against the code and fixed one
  error: the acceptance day is in `accepts`, not in `features`.
- Found in code: `accepts.accepted_at` exists, so `done` needs no new date.
  `CodeHost` has `main_head`, `pr_head_sha` and `read_file`, which is all the
  requirements pass needs.
- Code and requirement disagree: SYS-12 says live state is written by the
  daemon only, but `b42 milestone` and the Plan tab write milestones today.
  F149 adds more such writes. It is raised here, not resolved.

## Assumptions

- ASSUMPTION: all new names (columns, tables, modules, pane labels,
  `b42 plan-selected`).
- ASSUMPTION: a claim sets `started_at` before the run and is undone when the
  tick fails with no Shape run recorded.
- ASSUMPTION: two `b42` panes share selection and open window through one
  Postgres row, read every 250 ms; both take the same keys.
- ASSUMPTION: the requirement's window is drawn inside the roadmap pane, and
  the lower panes are not dimmed.
- ASSUMPTION: the requirements pass runs every 30 s and reads again only when
  a head moved.
- ASSUMPTION: a requirement's "from" feature is the one whose reserved block
  holds its number.
- ASSUMPTION: the chat gets its rules by `claude --append-system-prompt`; the
  flag was not tried here.
- ASSUMPTION: the "about" line of the selected feature is the first line of
  the issue body, and is empty without a body.
- ASSUMPTION: `i` with no selected feature uses the only registered
  repository, else refuses.
- ASSUMPTION: the hint line does not say that keys work as clicks, since
  clicks in herdr panes are unconfirmed.
- ASSUMPTION: `b42 up` closes the old `plan` and `plan-chat` panes to build
  the new ones, which ends the old chat session.

## Owner answers

none

## Next

For Cut:

- A claim without the release command leaves every new idea stuck: ship
  `release` no later than the lane change.
- The lane change breaks tests that expect Shape on intake, also acceptance
  tests of earlier features; the story that makes it must list them in
  `changes_tests`.
- The migration takes the next free number. The F141 design names 0039, and
  0038 is the last one in the tree.
- `feature_cap` needs no line in `bureau42.toml` (default 2).
- The look reference `plan-tab.png` must be rendered anew, and the tests of
  the tree pane (`plan.rs`, `tui.rs`, `layout.rs`) are replaced with it.

For the owner:

- The plan chat can read issue titles and requirement texts, which others may
  write, and nothing but its instruction stops it from running a planning
  command without your yes.
