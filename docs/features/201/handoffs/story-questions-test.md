# Handoff: story-questions, Test step (feature #201)

## State

Wrote 14 tests in `crates/b42-feature/tests/question_story.rs`. All fail on an
assertion about the missing behaviour. No stubs and no production code.

- Recording: Test (also after a rejected run), Build, Resolve and a
  `satisfied` Test step, each with its toast.
- Gate: Test rerun, Build, Resolve and queueing are held; CI waits are not.
  Later runs get the answers in their pack.
- Scheduler: demo scenario 6, four cases of a held story under a cap of one,
  and a `satisfied` story that blocks its successors and `built`.

Ran `-p b42-feature`: 315 passed, the 14 new ones failed. The crates that
depend on it (`b42`, `b42-board`, `b42-wire`, `b42d`, `b42-acceptance`):
518 passed. `cargo clippy -p b42-feature --tests -- -D warnings` passes and
`cargo fmt -p b42-feature` was applied.

## Assumptions

- ASSUMPTION: the story lane shows one toast per question through
  `FeatureInbox::toast` (arc42 06 step 2, SYS-11).
- ASSUMPTION: a held story opens its pull request and rests `green`; only
  queueing is gated (arc42 06 "Where the gate is").
- ASSUMPTION: a held `ready` story stays `ready`, and a held story's tick
  returns `Waiting`.
- ASSUMPTION: after the gate wrote, the description of an open pull request is
  rebuilt (arc42 06 step 5).
- ASSUMPTION: "their pack" is any entry of the run's `context_pack`; no file
  name is fixed. It includes the feature's own answers, as `answers()` does.
- ASSUMPTION: queue polls are not gated, but no test covers it: it holds
  today, so a test of it could not fail.

## Owner answers

none

## Next

- Record in the same transaction as the story row and its stored handoff
  (arc42 06 step 2). No test checks the crash case.
- A held story must not take a slot even briefly: the scheduler starts `ready`
  stories in plan order and stops at the first refused one. The cap tests put
  the held story first.
- The scheduler must still tick a held story, or run the gate for it, so that
  an answer is written and the story goes on.
- No lane ticks a `satisfied` story: the scheduler calls the gate for it.
- The tests answer with `b42_inbox::store::answer`; the gate reads the
  database, not the fake Inbox.
