# Handoff: Cut #149

## State

- Rerun after Design's rerun. `docs/features/149/stories.toml` still has 12
  stories with the same ids and numbers, F149.1 to F149.12. Every SYS-80 to
  SYS-89 is built by at least one.
- Changed against the earlier plan:
  - F149.1 and F149.2 cite ADR-0030, which replaces ADR-0028.
  - F149.6 ends claiming after any undone claim, with the lane test of arc42
    08.
  - F149.8: its plurals test could not pass as written, because the drawing's
    data has no count of one. The spec now says how to make one.
  - F149.10 asks for the `proposed` and `no story yet` tests by state.
  - F149.7 now depends on F149.4 only, so it can run beside F149.5. F149.8
    waits for both.
- Side by side: `milestone-rules` beside the first two; after `order-rules`
  the `requirements-pass` beside the command and pane chain; `new-idea`,
  `lane-order` and `chat-prompt` beside each other. The rest is chained
  because it shares `main.rs`, `layout.rs` or the board files.
- `roadmap-tab` is much larger than the others: the look test compares the
  whole tab, so roadmap, layout and reference have to change together.
- `release` ships as a command before the lane stops starting new ideas.
- Design expected the lane change to break tests that wait for Shape on
  intake. Reading the tests, none runs the feature loop (they call
  `FeatureLane::tick` directly), and `b42-acceptance` has no `f<n>.rs` yet.
  So F149.6 names no `changes_tests`.
- Decided from reading only. Nothing was run or tested; no spike.

## Assumptions

- ASSUMPTION: `b42 feature list` adds the column as a fifth field and lists
  done, now, next (owner's order), later, dropped.
- ASSUMPTION: `b42 up` rebuilds only a pane `plan` that sits in the tab
  `plan`, as arc42 06 says.
- ASSUMPTION: the split shares of the new tab are 0.72 and 0.6, read off the
  drawing and not measured.
- ASSUMPTION: the look bound of the plan tab is set to 40 % before anyone has
  measured it. It is far looser than today's 4 %.
- ASSUMPTION: where the Build run has no browser, the look reference is
  `plan-roadmap.png` scaled to 2x.
- ASSUMPTION: it is fine for the tab to be incomplete between merges. From
  F149.8 until F149.9 it has no planning keys (the commands work), and it
  lists no requirements until F149.12.
- ASSUMPTION: a feature started by the old lane after the migration and
  before F149.6, then sent back at T1, shows in `later` and needs a release.
- ASSUMPTION: between the merges of F149.7 and F149.5 the plan chat may be
  told `--milestone` before the command takes it.

## Owner answers

none

## Next

For the owner:

- The look reference should be a real export of the drawing. The agent image
  (`images/agent-rust/Dockerfile`) installs no browser, so F149.8 likely uses
  a scaled 1x picture. Export `plan-tab.png` again afterwards and lower the
  bound.
- F149.1 (migration) and F149.6 (`policy.rs`) touch protected paths, so their
  merges ask you.
- From F149.6 on, nothing new starts until you release it, also the demo
  ideas of `b42 demo seed-feature`.

For Test and Build:

- F149.8 names four tests. Its spec says which names to keep, so that they
  still compile on the Test commit.
