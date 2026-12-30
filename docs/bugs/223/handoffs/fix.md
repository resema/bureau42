# Fix #223: a refused CI job counts as red code

## State

- A job with no step that concluded `cancelled` now counts as never started,
  like a `failure` one (#182). The lanes, the queue and the main watch get
  `NotStarted` with GitHub's annotation instead of an empty error text.
- The rerun of failed jobs now also covers runs that concluded `cancelled`.
- A refused commit that is not yet waiting is now asked to run again at once,
  then every 30 minutes. Before, the first rerun came after 30 minutes, so a
  `retry` only read the old check. This holds for the lanes and the queue.
- The text of the CI Inbox item says "at once and then every 30 minutes".
- Expected 3 was already in place from #182: one Inbox item per repository.
- On 2026-12-30 `cargo nextest run --workspace --profile ci --no-fail-fast`
  ran 1158 tests: all passed, 1 skipped. Both #223 tests are among them.
  `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo fmt --all --check` pass. No test file changed.
- The tests took 656 s here, without the build. The CI output given to this
  step said only "the step ran longer than 1200 s". Why was not looked into.

## Assumptions

- ASSUMPTION: GitHub's `rerun-failed-jobs` also runs cancelled jobs again.
  The fake accepts the call; it was not tried against GitHub.
- ASSUMPTION: a `cancelled` job with no step was never started, also when a
  person or a newer push cancelled it. If bureau42 still looks at that commit,
  it now asks for the job to run again.
- ASSUMPTION: a rerun at once is right also while GitHub still refuses jobs. It
  uses one of the 50 attempts of a run.
- ASSUMPTION: one Inbox item per repository is enough for Expected 3. A billing
  refusal that hits several repositories raises one item for each.

## Owner answers

none

## Next

- QUESTION: Should a job that has steps, but an annotation saying it was not
  started, also count as never started? Expected 1 says "or". It is not built:
  no such answer from GitHub is known, and a job with steps is judged as before.
- A commit that was seen refused in the last hour is not rerun by a new queue
  entry at once; it waits for the 30 minute turn.
- Old Inbox items from before this fix are not changed. Their `retry` gets the
  rerun only when it reads the refused check through a lane or the queue.
- The #182 question stays open: which build ran on 2026-12-28 was not checked.
