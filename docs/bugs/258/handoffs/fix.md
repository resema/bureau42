# Bug #258: fix

## State

- Fixed in `Slots::take` (`crates/b42-feature/src/sched.rs`). A slot is now held
  by a story with a run going on, or one whose CI is waited for: `testing`, or
  `building` with a green commit.
- A `building` story with no green commit and no run holds no slot. It also no
  longer skips the count of CI waits when it asks for its own next Build.
- Updated to match: the module doc of `sched.rs`,
  `docs/arc42/06-runtime-view.md`, `docs/arc42/08-crosscutting-concepts.md`
  and ADR-0055 (still `proposed`).
- `cargo nextest run --workspace --profile ci`: 1278 passed, 3 skipped.
  Clippy with `-D warnings` and `cargo fmt --check` are clean.
- No test file changed.
- Not done: the stuck-check line "story X has held a slot for N hours" that
  the issue lists under "Shift left".

## Assumptions

- ASSUMPTION: `testing`, and `building` with a green commit, are CI waits and
  keep their slot, also while CI has not started (#182).
- ASSUMPTION: a `building` story needs a free slot for its next Build like any
  other run. It may wait behind CI waits and behind `ready` stories started
  first.
- ASSUMPTION: the stuck-check line is left to a change of its own. It needs a
  stored start time of the slot and a limit, and it widens what F141 calls
  stuck.

## Owner answers

none

## Next

- QUESTION: Should the stuck check (F141) get the line "story X has held a slot
  for N hours", and after how many hours? A long run is already reported as a
  stuck step after 30 minutes; a long CI wait of a story is not covered by
  that line.
- QUESTION: Should a begun story (`building`, waiting for its Build) get a free
  slot before a `ready` story is started? Today the order of the pass and the
  timing of the tasks decide, so new stories can delay begun ones.
- SYS-37 says "at most 3 stories building at once". More stories than the cap
  can now be in `building`; the cap bounds runs and CI waits. The requirement
  text is unchanged.
- A failed run is still retried on the next pass with no delay, so a failing
  story takes a free slot again for each new run.
- Not examined: why the Build runs 508, 515 and 525 failed or timed out.
