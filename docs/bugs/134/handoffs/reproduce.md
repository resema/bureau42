# Reproduce #134: singular for a count of one

## State

Added `crates/b42-board/tests/plurals.rs` with two tests. Both fail on the
current code for the reason in the bug. No product code changed.

- `bug134_the_plan_pane_writes_the_singular_for_one`: the frame shows
  `1 milestones · 1 features · 1 stories` in the header, `1 features` on the
  `no milestone` line and `1 stories · 0 shipped` on the feature line.
- `bug134_the_cost_pane_writes_the_singular_for_one`: the "since reset" box
  shows `1 runs · 1 features`.

The text is formatted in `crates/b42-board/src/plan_render.rs` (header,
`milestone_line`, `feature_line`) and `crates/b42-board/src/cost_render.rs`
(`totals`). The tests need no database.

Full run (`cargo nextest run --workspace --profile ci --no-fail-fast`): 937
tests, 934 passed, 3 failed, 1 skipped. Two failures are the new tests. The
third is `b42-store::rotate sys67_rotation_replaces_the_password`, which also
fails when the `rotate` tests run alone, at `rotate.rs:95`
(`assertion failed: !role.logs_in("old").await`). It was left as it is.

## Assumptions

- ASSUMPTION: the `rotate` failure comes from the local test database accepting
  any password (trust authentication). This was not checked. It has no visible
  link to this bug.
- ASSUMPTION: "its header line" in the bug means the Plan pane's header.
- ASSUMPTION: the bug covers the Plan and Cost panes only. Other messages with
  a count, such as `cut into {n} stories` in `crates/b42-feature/src/cut.rs`,
  are not tested.
- ASSUMPTION: the tests check singulars only. The bug says other counts, 0
  included, keep the plural, which the code already does.

## Owner answers

none

## Next

Fix the four format strings named under State so that a count of exactly one
takes the singular, and every other count keeps the plural. A full run may
still show the `rotate` failure described above.
