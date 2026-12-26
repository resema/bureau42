# Handoff: Shape #149

## State

- Wrote `docs/features/149/feature.md` (vision, assumptions, nine demo
  scenarios).
- Rerun on the owner's note: the scenario "the chat plans" now runs as a plain
  test without an agent (ADR-0017). It reorders `next` with `b42` commands and
  checks the command that starts `plan-chat`. Nothing else in `feature.md` or
  the requirements changed.
- Added StR-11 to StR-13, and SYS-80 to SYS-89.
- Reused SYS-12, SYS-16, SYS-37, SYS-50, SYS-51, SYS-52, SYS-58 and SYS-60.
- Rerun after the Check step: the section intro in `system.md` now says that the
  roadmap replaces SYS-60's sentence on story levels, and that SYS-85 narrows
  SYS-51. A new idea gets its milestone by `b42 feature "<text>" --milestone`
  (SYS-86).
- Second rerun after the Check step: StR-12 now speaks of features only, so
  bugs still start at once (SYS-2). The assumption on the switch in `feature.md`
  says "no feature" for the same reason.
- Read the issue, the approved drawing and its source, the requirements, and
  parts of the code and design docs. No code, test or ADR changed. Nothing was
  run or tested.
- Today (`crates/b42-wire/src/features.rs`) the feature lane ticks every feature
  with design work, in the order it was recorded (`order by id`), with no cap on
  features. Stories build side by side under `story_cap`.

## Assumptions

- ASSUMPTION: at most 2 features per repository are in `now` (`feature_cap`),
  counting those that wait for the owner or are stuck.
- ASSUMPTION: one order of `next` across repositories; a release goes last.
- ASSUMPTION: every new feature issue is parked, however it was made; recorded
  and unstarted features are parked at the switch.
- ASSUMPTION: bugs are outside the roadmap, the order and the cap.
- ASSUMPTION: order, park and release act only on unstarted features.
- ASSUMPTION: marking with `space` and the printed story levels go away.
- ASSUMPTION: an accepted feature cannot be moved, by key or by command.
- ASSUMPTION: new commands are `b42 feature earlier|later|park|release` and
  `b42 milestone remove`, and `b42 feature "<text>"` gets `--milestone`.
- ASSUMPTION: fulfilled means every story that builds it is `shipped` or
  `satisfied`.
- ASSUMPTION: the chat's wait for a yes is an instruction, not enforced.
- ASSUMPTION: keys do everything; mouse clicks in herdr are unconfirmed.

The full list is in `feature.md`.

## Owner answers

- Note on the rerun: "replace the acceptance scenario "the chat plans" with one
  that runs as a plain test without an agent (ADR-0017), for example the same
  reordering through the b42 commands, plus a check that the plan chat is
  started with the commands and the instruction to change something only after
  the owner says yes. Leave everything else as it is."

## Next

For the owner, at T1:

- The cap of 2 is the main guess. With two features waiting for you, `next`
  stands still.
- Releasing an idea is a new owner action before T1. It is no Inbox item, so
  SYS-26 (two Inbox items from `idea` to `planned`) still holds.
- The drawing says clicks work. That is not confirmed for herdr panes.

For Design and Cut:

- Today `plan-chat` starts as bare `claude` (`crates/b42-herdr/src/layout.rs`).
  The "chat plans" scenario needs the commands and the rule to be part of that
  start command, where a test with a fake herdr can read them. It does not show
  that the chat obeys the rule.
- SYS-80 to SYS-83 and SYS-85 replace or narrow parts of SYS-17, SYS-51, SYS-55
  and SYS-60, as the section intro in `system.md` says. ADR-0019 (the tree, G4
  Q9 A) and the UI design's plan tab need a new ADR or a note.
- `b42 feature "<text>"` takes no milestone today. `b42 demo seed-milestone`
  already records its features itself (`crates/b42/src/demo.rs`), the same way
  the new option would.
- The refusal for accepted features is new: `add` and `move_to` in
  `crates/b42-feature/src/milestone.rs` refuse only dropped ones.
- "Started" cannot be read from the state `idea`: a send back at T1 returns a
  started feature to `idea` (SYS-20).
- The column and order need a migration (`crates/*/migrations/**` is an `ask`
  path, as is `bureau42.toml` if `feature_cap` is set there).
- The pane reads Postgres only, so requirement titles, texts and links must be
  loaded there. Stories carry `builds` already (SYS-58).
- Older SYS entries name no StR, so their windows have no link.
- Existing tests that expect Shape to start on intake will need to release the
  feature; a story must name those it changes.
- The demo path (`b42 demo seed-feature`) now needs a release before anything
  happens.
- The look test compares against `plan-tab.png`; the approved picture is
  `plan-roadmap.png` at 1x, so the reference must be exported anew from
  `PlanRoadmap.dc.html`.
