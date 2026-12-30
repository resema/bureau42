# Handoff: Build of story `roadmap-tab` (#149)

## State

- `b42 plan` draws the roadmap: a row per milestone, `no milestone` last and
  only with a feature, the columns done, now, next and later, a card per
  feature with its stories. It scrolls to the selected card.
- `b42 plan-selected` (also `--demo`) draws the selected feature. `j`/`k` and
  `h`/`l` select in either pane, through the row of `plan_view`.
- The layout is `roadmap` (0.72) over `plan-selected` (0.6) and `plan-chat`.
  `b42 up` replaces a pane `plan` in the tab `plan`, with its `plan-chat`.
- The old tree, fold, mark, grab and new milestone are gone, with the
  `plan::Writer` trait and `MilestoneWriter`. `b42 milestone` is unchanged.
- The unit tests of the old tree in `plan.rs` and `tui.rs` are replaced.
- The full test command passed (1147 tests, 1 skipped). After it came
  `cargo fmt` and the wrapping of the demo sentence; see `## Next`.
- `plan-tab.png` is the scaled `plan-roadmap.png`. Plan look mismatch: 35.43 %,
  bound 40. The scaler was a throwaway program outside the repository.

## Assumptions

- ASSUMPTION: "the old tree, fold, mark and grab go" includes `n` (new
  milestone), which worked on the marks. Until a later story, a milestone is
  made and filled with `b42 milestone` only.
- ASSUMPTION: with no stored selection, or one that is not shown, the first
  card in `now` is selected, else the first card.
- ASSUMPTION: `h`/`l` skip columns without a card in the row; `j`/`k` walk the
  column through all rows. There is no wrapping around.
- ASSUMPTION: cards name `F<n>`; with features of several repositories they
  name `<repo> F<n>`.
- ASSUMPTION: a card `waits for you` in the states `shaped` (approve the
  draft), `cut` (approve the stories) and `exception`.
- ASSUMPTION: the first line of the issue body is its first line with text,
  Markdown marks included.
- ASSUMPTION: the hint is `j/k h/l select · nothing here is estimated`. The
  drawing's `every key above` goes too, as those keys do not exist yet.
- ASSUMPTION: `--demo` panes do not share a selection (there is no database).
- ASSUMPTION: the look reference and the bound of 40, see `look-test.md`.
- ASSUMPTION: `b42 up` splits a new first pane off the old `plan` pane before
  it closes the old ones, so the tab stays. It does so after the restarts, so
  that no command is typed twice.

## Owner answers

none

## Next

- The requirements and the key actions of the `selected` pane in the drawing
  are not built.
- `b42 plan-selected` and the shared selection in `main.rs` have no test of
  their own (`crates/b42/tests` is not a story path).
- Only a running `b42 up` replaces the old pane; the daemon's pass does not.
- The tests of `b42-board` and `b42-herdr` and clippy were run again on the
  final code, not the whole workspace.
