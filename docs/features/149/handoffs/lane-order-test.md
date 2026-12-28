# Handoff: lane-order, Test (feature #149)

## State

- `crates/b42-wire/tests/lane_order.rs` has 13 tests. They drive
  `b42_wire::features::run_lane` on a `TestSchema` with fake ports.
- All 13 compile and fail today on an assertion: the lane ticks every `idea`
  in id order and sets no `started_at`.
- No stub and no production code was added. No existing test was changed.
- `cargo clippy -p b42-wire --all-targets -- -D warnings` was clean, and
  `cargo fmt --all` was applied afterwards.
- Only the new test file was run, not the whole workspace suite.
- Demos covered at the lane: "a new idea waits", "release" (the start),
  "the owner's order, not the issue number" and "park".

## Assumptions

- ASSUMPTION: "has a Shape run" means a `step_runs` row with the feature's id
  and `step = 'shape'`. The real runner writes it; the fake runner does not,
  so one test inserts the row itself before it fails.
- ASSUMPTION: a start that fails after its Shape run keeps its claim. The
  test does not say whether that lane run claims further features.
- ASSUMPTION: with an unreadable or invalid `bureau42.toml`, a feature that
  has started is still ticked; only claiming stops.
- ASSUMPTION: `feature_cap = 0` makes `bureau42.toml` invalid, like
  `story_cap = 0`.
- ASSUMPTION: `dropped` and `accepted` features take no place of the cap, and
  neither do features of another repository.
- ASSUMPTION: the log line that says why nothing is claimed is not asserted,
  because a test cannot read the daemon's standard error.
- ASSUMPTION: the cap is tested through `run_lane` only, not as a field of
  `Policy`, so Build may name it as it likes.

## Owner answers

none

## Next

- Build changes `lane_locked` in `crates/b42-wire/src/features.rs` and reads
  `feature_cap` in `crates/b42-bug/src/policy.rs`.
- `roadmap::claim` and `roadmap::unclaim` exist in `b42-feature`.
- The tests read `bureau42.toml` through the lane's `CodeHost`
  (`lane.ports().code`), at the repository's default branch.
- The test runner fails or refuses the Shape run itself, so the error reaches
  `tick` from `StepRunner::run`.
