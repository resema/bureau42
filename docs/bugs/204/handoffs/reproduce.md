# Bug #204: reproduce

## State

Two tests show the bug. Both fail now, for the reasons in the issue. No
product code changed.

- `issue204_a_test_run_starts_at_35_percent_of_a_window_measured_as_35_pu`
  in `crates/b42-store/tests/usage.rs`: the readings rise from 4 % to 35 %
  while runs use 10.85 pu (a 35 pu window). With a `build` in flight (p75
  1.2 pu), a `test` (p75 1.0 pu) is held: `window_pu: 2.5`,
  `reserved: 0.88`.
- `issue204_the_story_lane_logs_why_a_story_waits` in
  `crates/b42-feature/tests/sched.rs`: the runner refuses with `window held`,
  and the log has only `b42d: story 1/a: waits for the plan window`. The test
  runs itself as a child process to read that stderr.

The other 35 tests in those two files pass. `cargo fmt --all --check` and
clippy on the two test targets are clean. The full workspace test command was
not run: the previous attempt at this step ran over its 1200 s limit.

Expected behaviour 2 (a large step must not wait for ever while cheaper steps
keep starting) has no test of its own.

## Assumptions

- ASSUMPTION: a fix may get the window size by measuring it or from a setting
  (the issue allows both). The store test takes `window_pu_from_env()`, as the
  daemon does, and expects `B42_PLAN_WINDOW_PU` to be unset.
- ASSUMPTION: a measuring fix can derive 35 pu from one pair of readings 70
  minutes apart in the same window, and from the `plan_usage` of the runs
  that started and ended between them.
- ASSUMPTION: the starvation in expected behaviour 2 comes from the too small
  window, so it needs no separate test until a rule for it (for example a
  priority for waiting steps) is chosen.

## Owner answers

- Owner, 2026-12-25 (from the issue and the module doc of `usage.rs`):
  counting runs in flight is intended. The store test keeps a run in flight.

## Next

- Fix the window size in `crates/b42-store/src/usage.rs` and log the error
  text for `PlanWindowHeld` in `tick()` of `crates/b42-feature/src/sched.rs`.
  `drive_accept` in the same file drops the reason in the same way.
- If the fix measures the window and needs more data than the store test
  seeds (several intervals, a minimum rise), adapt the seeded data and keep
  the figures: 35 % read, 1.2 pu in flight, a 1.0 pu `test`, 35 pu window.
- Decide whether expected behaviour 2 needs its own rule. With a correct
  window, a large step can still be held near the limit while smaller steps
  start.
