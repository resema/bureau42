# Handoff: Test 149/plan-columns

## State

- The tests are in `crates/b42-store/tests/schema.rs`. No stubs, no other code.
- Changed: `sys12_migrations_create_all_tables` now lists `plan_view`,
  `requirements`, `feature_requirements` and `requirement_heads`.
- New, each named `f149_...`:
  - `a_feature_recorded_afterwards_has_no_rank_and_no_start`
  - `the_switch_starts_what_has_left_idea_has_a_pr_or_a_shape_run`
  - `a_sequence_gives_the_ranks_in_rising_order`
  - `plan_view_is_one_row_of_selection_link_and_window`
  - `requirements_are_kept_for_the_default_branch_and_per_feature`
  - `rows_of_a_feature_go_with_the_feature`
- Ran `cargo nextest run -p b42-store --profile ci --no-fail-fast`: 48 passed,
  7 failed (the six new tests and the changed one), 1 skipped. They fail on the
  missing tables, columns and sequence. The other crates were not run.
- No scenario of the acceptance demo in `feature.md` passes with this story
  alone, so there is no test for one here.

## Assumptions

- ASSUMPTION: the spec and arc42 05 name no columns for the new tables. The
  tests fix these names, and Build has to use them:
  - `requirements`: `repo_id`, `feature_id`, `id`, `title`, `text`, `file`,
    `str_id`. `id` is text such as `SYS-1`; `str_id` is text or null.
  - `feature_requirements`: `feature_id`, `requirement_id` (text).
  - `requirement_heads`: `repo_id`, `feature_id`, `head` (text).
  - `plan_view`: `feature_id`, `link`, `open_window`, all nullable.
- ASSUMPTION: `insert into plan_view default values` is how a row is made, so
  every other column of `plan_view` needs a default or allows null. The
  migration may insert the row itself. A second row is refused.
- ASSUMPTION: the same requirement ID may be stored for the default branch and
  for several features at once, because each holds its own copy of the files.
- ASSUMPTION: `next_rank` is `integer` or `bigint`, `started_at` is
  `timestamptz`, and the value the switch puts in `started_at` is free.
- ASSUMPTION: the rank sequence is the only new sequence that is neither an
  identity nor a serial key. It may be `owned by features.next_rank`. Its name
  is free.
- ASSUMPTION: the switch counts `dropped` and `exception` as having left
  `idea`, as the words "left `idea`" say.

## Owner answers

none

## Next

- The migration takes the next free number, 0042 today, and its file name
  holds `roadmap` (the story's paths).
- The switch test applies the migrations up to 41, inserts rows and then
  migrates. If another migration takes 42 first, the test still holds.
- A composite primary key with `feature_id` cannot be used in `requirements`
  or `requirement_heads`, since `feature_id` is null for the default branch.
- The tests delete a feature that has rows in `requirements`,
  `feature_requirements` and `requirement_heads`; those rows must cascade.
  What a deleted feature does to `plan_view` is not tested.
