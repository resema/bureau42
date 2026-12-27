# Fix #182: a CI job that never started is not a judgment

## State

- Signal for "not started": every failed check run is an Actions job with
  conclusion `failure` and an empty step list. GitHub's failure annotation is
  only the reason shown, not the signal. A job with steps, a failing
  third-party check, or one real failure among them is judged as before.
- New `CiStatus::NotStarted` and `Report::NotStarted`. The story, bug and
  Accept lanes do not judge it: no rejection, no rerun used, and the
  `ci_timeout` clock starts over once CI runs.
- The merge queue keeps such an entry `queued` and goes on to the next one.
  The monitor, the scheduler and the milestone check treat it as not finished.
- One Inbox item (`exception`, option `ok`, subject `ci <owner/name>`) per
  repository and outage, with GitHub's reason.
- bureau42 asks GitHub to run the failed jobs again every 30 minutes
  (`rerun-failed-jobs`), so the steps go on without the owner.
- State is in the new column `repos.ci_outage` (migration 0044), module
  `b42_bug::ci_outage`. No new table: a schema test lists the tables.
- `b42-bug` now depends on `serde_json`.
- The merge queue had ended `Failed: conflict with main`. The head of
  `bug/182`, commit `298013e`, already merges `main` (parent `8301faa`). No
  conflict markers are left, and only one migration is numbered 0044.
- On 2026-12-27, on `298013e`: `b42-postgres`, then `cargo nextest run
  --workspace --profile ci --no-fail-fast`: 1126 passed, 1 skipped, the
  `bug182` test among them. `cargo fmt --all --check` and `cargo clippy
  --workspace --all-targets -- -D warnings` pass.
- This step changed only this handoff, no code and no test.
- Only the story lane's Test step is covered by a test (`bug182.rs`). No test
  covers the rerun, the merge queue, the bug or Accept lanes, the monitor, or
  CI running again after an outage.

## Assumptions

- ASSUMPTION: GitHub answers a job it never started with `steps: []`. This
  comes from the issue and the hand-written fake, not from a recorded answer.
- ASSUMPTION: a rerun every 30 minutes is wanted. GitHub allows 50 attempts of
  one run, so after about 25 hours the owner must start CI again.
- ASSUMPTION: a waiting commit that nothing looks at for one hour no longer
  counts, so a later outage is told again.
- ASSUMPTION: `cancelled` and other conclusions without steps are judged as
  before.
- ASSUMPTION: the Inbox item stays open until the owner answers it; it is not
  closed when CI runs again.
- ASSUMPTION: `8301faa` is still the head of `main`. It could not be checked:
  `git fetch origin main` failed for lack of GitHub credentials.

## Owner answers

none

## Next

- If the merge queue reports a conflict again, `main` has moved past
  `8301faa`; merge it where `main` can be read.
- The full test run takes about 11 minutes; a 10 minute limit is too short.
- The token `gh` uses needs the right to rerun workflows (`actions: write`);
  without it the refusal is only logged and the owner reruns CI by hand.
- Steps already stopped by the outage of 2026-12-27 (F149.10, F149
  planning-commands) are not repaired by this fix: answer their Inbox items
  with `retry` once CI runs.
