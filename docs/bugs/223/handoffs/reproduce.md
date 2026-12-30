# Reproduce #223: a refused CI job counts as red code

## State

- Added two failing tests in `crates/b42-wire/tests/bug223.rs`. No other code
  changed.
- Part of the issue is already fixed in this tree by #182. A failed check
  whose job has no step and concluded `failure` is "not started": no lane
  judges it, one Inbox item per repository quotes the annotation, and the
  queue keeps the entry `queued`. `bug182.rs` covers the Test step.
- `bug223_the_queue_reruns_a_refused_job_instead_of_waiting_on_its_old_check`
  runs the merge queue with the real `GhCli` on a commit whose old check is the
  billing refusal. It fails today: the entry is `queued` with "CI does not
  run", and no rerun is asked for. `ci_outage::waits` asks only 30 minutes
  after it first sees a commit, so a `retry` reads the old check and waits.
- `bug223_a_cancelled_job_without_a_step_did_not_start` asks `GitHub` for the
  CI status of a job with no step that concluded `cancelled`. It fails today:
  the answer is `Failure` with no failed test and an empty log, which is the
  empty error text of the issue.
- On 2026-12-28: `b42-postgres`, then `cargo nextest run -p b42-wire
  --profile ci --test bug223 --no-fail-fast`: 2 run, 2 failed.
  `cargo fmt --all --check` and clippy on this test pass. The rest of the
  workspace was not run.

## Assumptions

- ASSUMPTION: the fake's answers are shaped like GitHub's. They are written by
  hand, not recorded from run 52254851906.
- ASSUMPTION: the queue is where `retry` must ask for the rerun. The test
  queues the pull request as a `retry` would, but answers no Inbox item. A fix
  that reruns only in a lane's `retry` handler does not turn it green.
- ASSUMPTION: asking for the rerun in the first queue pass that sees the
  refusal is right, also while GitHub still refuses jobs.
- ASSUMPTION: a `cancelled` job with no step counts as never started. The issue
  says "0 steps", but #182 left `cancelled` judged as before (its own
  assumption). This also covers a run cancelled by hand or by a newer push.
- ASSUMPTION: the runner outage annotation in the test is example text.
- ASSUMPTION: Inbox 180 to 184 and 168 came from a daemon without the #182
  fix, or from a check that #182 does not match. Neither was checked.

## Owner answers

none

## Next

- The owner should know that the issue and the code disagree: Expected 1 and 3
  are partly in place (#182). Check which build ran on 2026-12-28.
- `restart_ci` reruns only workflow runs that concluded `failure`. A cancelled
  run is skipped, so detecting it is not enough to get its CI running again.
  No test covers that rerun.
- Keep: a job with steps is judged as today.
- Not covered by a test:
  - A job that has steps but an annotation saying it was not started
    (Expected 1, "or"). No such answer from GitHub is known.
  - `retry` of a lane's own exception item raised before the fix, outside the
    merge queue.
  - One Inbox item across several lanes (Expected 3).
