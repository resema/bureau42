# Handoff: lane-order, Build (feature #149)

## State

- `run_lane` (`crates/b42-wire/src/features.rs`) no longer ticks an `idea`
  that has not started. After the ticks it claims the first of `next` while
  fewer features than `feature_cap` are in `now`, and ticks each one.
- A failed tick of a claimed feature without a Shape run undoes the claim and
  ends the lane run.
- `Policy` has `feature_cap` (default 2, at least 1).
- `cargo nextest run -p b42-wire -p b42-bug`: 161 passed, the 13 tests of
  `lane_order.rs` among them.
- `cargo clippy -p b42-wire -p b42-bug --all-targets -- -D warnings` is clean.
- The whole workspace suite was not run, as the owner's note asks.

## Assumptions

- ASSUMPTION: the default of `feature_cap` is 2 and 0 is invalid.
- ASSUMPTION: "has a Shape run" means a `step_runs` row with the feature's id
  and `step = 'shape'`. The runner writes none when its guard refuses a run.
- ASSUMPTION: when a claimed feature fails after its Shape run, it stays
  claimed and the same lane run goes on claiming while there is room.
- ASSUMPTION: with an unreadable or invalid `bureau42.toml`, features that have
  started are still ticked; only claiming stops.

## Owner answers

- Run only the tests of the changed crates, and commit the handoff as soon as
  the build is green.

## Next

- `bureau42.toml` is read on every lane run of every repository, also when
  `next` is empty, so an invalid file is logged on every pass.
- If the daemon stops between a claim and its undo, the claim stays and the
  feature is ticked as a started `idea` by the next lane run.
- The `now` condition in `claim_next` repeats `roadmap::column` in SQL;
  `roadmap.rs` is outside the paths of this story.
