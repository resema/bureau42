# Story pass of F179: Test step

## State

- `crates/b42-auto/tests/decide.rs` has 35 tests of one pass of auto mode.
  All fail at the `todo!()` of `pass`.
- Stubs are in `crates/b42-auto/src/decide.rs`: `Request`, `Diff`, `Pull`,
  `Outcome`, the ports `Decider`, `GitHub` and `RunningBuild`, and `pass`.
- Tests of `b42-auto` and the crates that depend on it: 1289 pass, and only
  the 35 new ones fail.

## Assumptions

- ASSUMPTION: the ports are generic traits with `impl Future + Send` methods.
  A run that failed, or that the runner gives no proposal for, is an `Err` of
  `Decider::decide`. A refusal by the usage guard or usage limit is
  `Outcome::Refused`.
- ASSUMPTION: the port gives the proposal as the raw text of
  `.b42/decide.json`, so that the pass parses it.
- ASSUMPTION: the port says whether a pull request is in bureau42's own
  repository. A deploy's diff is `compare(running build, offered commit)`.
- ASSUMPTION: the fingerprint in the record is
  `b42_inbox::diff_fingerprint` of `Diff::blobs`, as the queue computes it.
- ASSUMPTION: `pass` returns `Ok` when a run fails, is refused or proposes
  nothing usable. When the record cannot be written it may return either.
- ASSUMPTION: a proposal that is not allowed, unreadable or gated by
  `data_loss` or `changes_adr_or_str` gets an `auto_left` row, like a failed
  run. A run that ends after auto mode ended, or after the owner answered,
  writes nothing.
- ASSUMPTION: `data_loss` gates a deploy and a protected path, approve and
  send back alike. `changes_adr_or_str` other than `no` leaves the item; the
  tests show it for intent, cut, protected path and open question.
- ASSUMPTION: the step of a send back limit is the pair of case and thing, so
  an intent sent back does not block the cut of the same feature.
- ASSUMPTION: a deploy with no known running build cannot be rated and is left
  without a run.
- ASSUMPTION: "cut" for `why` and `note` has no given length. The test only
  asks that 1,000,000 characters are not kept whole. Newline and tab may stay.
- ASSUMPTION: when the head of an intent or cut moved, nothing is answered.
  The tests do not say whether an `auto_left` row is written.
- ASSUMPTION: the wording that code adds to `undo`, and the texts of
  `item_case`, `thing` and `asked`, are free. `asked` holds the item's title
  and body.

## Owner answers

none

## Next

- Implement `pass` in `decide.rs`; keep the signatures of the stubs.
- Take items so that left ones never block newer ones. The tests accept a
  limit of 3 items or of 3 runs per pass, run in turn or side by side.
- The once-only limits are checked before the run: after one send back of a
  step, its next item is left without a run, whatever the agent would say.
- `b42-auto` must not depend on `b42-bug`, `b42-queue` or `b42-wire`. The
  live ports belong to story `decide-run`.
