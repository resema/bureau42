# Handoff: Test 149/requirements-daemon

## State

- Three tests in `crates/b42-wire/tests/requirements_pass.rs`:
  - `the_requirements_pass_runs_for_every_registered_repository`
  - `one_failing_repository_does_not_stop_the_requirements_pass_of_the_other`
  - `a_running_lane_step_does_not_hold_up_the_requirements_pass`
- One stub, in `crates/b42-wire/src/features.rs`:
  `FeatureLoop::requirements_pass(&self) -> anyhow::Result<()>` with `todo!()`.
- No test covers that `b42d` calls the method every 30 seconds. `b42d` uses the
  real GitHub client, and `crates/b42d/tests/**` is not a story path.

## Assumptions

- ASSUMPTION: the method is named `requirements_pass`, like `milestones_pass`.
- ASSUMPTION: it returns `Ok(())` when a repository fails, after logging the
  error, as `monitor_pass` does. The log line itself is not tested.
- ASSUMPTION: it returns when the pass is done, not when it was only started.
  The tests read Postgres right after the call.
- ASSUMPTION: it does not take the feature lane's lock and does not wait for
  lane or scheduler tasks.
- ASSUMPTION: it runs every 30 s, as the spec says.

## Owner answers

none

## Next

- Build the body of `requirements_pass`: read `id, name, github,
  default_branch` of every row of `repos`, call
  `b42_feature::requirements::pass(&self.pool, self.code.as_ref(), &repo)` and
  log each error.
- In `crates/b42d/src/main.rs` add an arm of its own to the `select!`, so that
  it holds up no other loop and no other loop holds it up.
