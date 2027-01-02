# #471 reproduce: a satisfied story looks unfinished in the Plan tab

## State

The bug is reproduced by three failing tests in
`crates/b42-board/tests/bug471.rs`. No product code changed.

- `bug471_a_satisfied_story_is_marked_and_counted_as_done`: the satisfied
  story gets the dim `·`, not the mark of a shipped one. The card reads
  "1 of 2 stories shipped".
- `bug471_the_plan_and_feature_panes_agree_on_every_story_state`: goes over
  all ten story states. Only `satisfied` disagrees, in the mark and the count.
- `bug471_the_requirement_window_marks_a_satisfied_story_as_done`: the
  requirement window uses the same `story_mark` and shows the dim `·` too.
  The issue does not name this place.

Test runs:

- `b42-board`: the three new tests fail, the other 288 tests pass.
- `b42` and `b42-acceptance`: 384 of 384 pass after `cargo build --workspace`.
  Without that build, tests fail for lack of the `b42d` binary.
- `cargo fmt -p b42-board --check` is clean. Clippy was not run.
- `/home/claude/.cargo` was not writable, so cargo ran with
  `CARGO_HOME=/tmp/cargo-home`.

## Assumptions

- ASSUMPTION: "shown as done" means the same mark as a shipped story (`■`,
  green).
- ASSUMPTION: the card's count includes satisfied stories in its first number
  ("2 of 2 stories ..."). The tests do not fix the words after it.
- ASSUMPTION: the story states are the ten of migration 0025.

## Owner answers

none

## Next

- Fix `story_mark` in `plan_render.rs` and `Feature::shipped` in `plan.rs`.
- The issue asks for one shared "is this state done" function. Besides the
  Plan tab, `StoryLine::color` and `FeatureView::spec_stories` in `feature.rs`
  each list `shipped` and `satisfied` themselves.
- The feature pane header and the running pane note count satisfied stories
  apart ("N of M shipped", then "K satisfied"). The new tests do not require
  a change there.
