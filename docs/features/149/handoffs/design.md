# Handoff: Design #149

## State

- ADRs of this feature: `ADR-0029` (roadmap in three herdr panes, requirements
  copied into Postgres; replaces the tree of ADR-0019) and `ADR-0030` (the
  owner's order: two columns on `features`, derived column, feature cap,
  claim). `ADR-0030` replaces `ADR-0028`, which stays unedited.
- arc42 sections 5, 6 and 8 hold the F149 blocks, scenarios and concepts.
  Sections 3, 4 and 7 have no file and got none.
- This rerun fixed the three findings of the Check step:
  - A claim that is undone now ends the claiming of that lane run, so the lane
    cannot loop (ADR-0030 point 5, arc42 06).
  - A requirement without a story reads `proposed` in every state before
    `cut-ok`, also after a send-back or an exception before T2 (arc42 08).
  - `b42 up` replaces only a `plan` pane in the tab `plan` (arc42 06).
- The tests for the first two are asked for in arc42 08 "Tests of the
  roadmap". `stories.toml` is not changed, as Design may not change it.
- No code, requirement or `feature.md` changed. Nothing was run or tested;
  no spike.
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
- ASSUMPTION: after an undone claim the lane claims nothing more in that run,
  and does not skip to the feature behind.
- ASSUMPTION: a requirement that names no feature and has no story reads
  `no story yet`.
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
- ASSUMPTION: `b42 up` replaces a `plan` pane in the tab `plan` and its
  `plan-chat`, which ends the old chat session. A `plan` pane elsewhere is
  left.

## Owner answers

none

## Next

For Test and Build:

- `stories.toml` still cites ADR-0028. Read ADR-0030 in its place.
- `lane-order`: its spec ends the run only for a held plan window. Any undone
  claim ends the claiming (ADR-0030), and needs the test of arc42 08.
- `requirements-pass`: test `proposed` and `no story yet` by state as in
  arc42 08.
- A claim without the release command leaves every new idea stuck: ship
  `release` no later than the lane change.
- The lane change breaks tests that expect Shape on intake, also acceptance
  tests of earlier features; the story that makes it must list them in
  `changes_tests`.
- The migration takes the next free number.
- The look reference `plan-tab.png` must be rendered anew, and the tests of
  the tree pane are replaced with it.

For the owner:

- A feature whose start always fails stays first in `next` and holds back
  those behind it in its repository. Only the daemon's log says why.
- The plan chat can read issue titles and requirement texts, which others may
  write, and nothing but its instruction stops it from running a planning
  command without your yes.
