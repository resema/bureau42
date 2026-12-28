# Reproduce #182: a CI job that never started rejects the Test step

## State

- Added one failing test, `crates/b42-wire/tests/bug182.rs`:
  `bug182_a_ci_job_that_never_started_rejects_no_test_and_tells_the_owner_once`.
  No other code changed.
- It runs the real `GitHub` adapter against a fake `gh` and the real
  `StoryLane` on a story in `testing`. The fake reports a failed check run
  with the billing annotation, a job with `steps: []`, no JUnit artifact and
  no log.
- It ticks three times. After each tick it wants the story in `testing` with
  `retries` 0. At the end it wants no agent run and exactly one Inbox item
  whose title or body holds GitHub's sentence.
- It fails today on the first tick: the story is `ready` with `retries` 1, and
  the input is "CI failed on the Test commit but no test failed in the JUnit
  report."
- `b42-postgres`, then `cargo nextest run --workspace --profile ci
  --no-fail-fast`: 1068 tests, 1067 passed, this 1 failed, 1 skipped.

## Assumptions

- ASSUMPTION: the fake's answers are shaped like GitHub's. They are written by
  hand from the issue's description, not recorded from the failed runs.
- ASSUMPTION: the fix reads the reason or the steps through one of the calls
  the fake answers: the check run's annotations, the jobs of run 555, or job
  777 (the check run and the job share the id). Annotations and jobs answer
  with no query or `?per_page=100`. Any other call gets HTTP 404; a fix that
  uses one adds the route to the test.
- ASSUMPTION: the Inbox item is raised through the lane's `FeatureInbox` port.
  A notice raised elsewhere, for example by the daemon directly into the
  database, is not seen by this test.
- ASSUMPTION: "tells the owner once" means one item over several daemon passes
  for one story. One item across several waiting stories is not tested.
- ASSUMPTION: the story stays in `testing`; it does not move to `exception`.

## Owner answers

none

## Next

- The fix must tell "not started" from "failed" before `check_red` judges:
  `GitHub::ci` in `crates/b42-wire/src/github.rs` returns `Failure` with no
  failed tests today. The draft states which signal it uses.
- Keep: a run whose tests ran and failed, or did not compile, is judged as
  today. A run that did not compile has steps.
- Not covered by the test:
  - Expected 3, the checks running again once CI runs. The issue does not say
    whether bureau42 reruns the CI jobs or waits for someone else to.
  - The `ci_timeout` of a waiting step: a long outage must not turn into "CI
    did not finish". This is an inference, not stated in the issue.
  - Other places that read CI: the Build check, the bug lane, the Accept and
    main checks, and the merge queue (`parse_check_runs`). They were not run
    against a job that never started.
