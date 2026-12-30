# Handoff: story-questions, Build step (feature #201)

## State

Built. The 14 tests of `question_story.rs` pass.

- `story.rs`: an accepted Test (also `satisfied`), Build or Resolve saves the
  story, its handoff and its questions in one transaction, after the push, then
  shows the toasts. Test, Build, Resolve and queueing call the gate first. Runs
  get the answers as `15-owner-answers.md` in their pack. When the gate wrote,
  the description of an open pull request is rebuilt.
- `sched.rs`: `StoryStepper::gate` (default: not held) is asked before a run
  gets a slot, and for each `satisfied` story. A story with an unsettled
  question is not counted against the story cap.

Ran `cargo nextest run --profile ci` for `b42-feature`, `b42`, `b42-board`,
`b42-wire`, `b42d` and `b42-acceptance` (847 passed), `cargo clippy -p
b42-feature --all-targets -- -D warnings` and `cargo fmt --all --check`.

## Assumptions

- ASSUMPTION: a held story is one with an unsettled question, also when it is
  answered but not yet written.
- ASSUMPTION: a `satisfied` story is taken as unsettled while its task has not
  ended, or when the gate returns an error.
- ASSUMPTION: a feature with a dropped story does not ask how to go on while a
  `satisfied` story is unsettled.
- ASSUMPTION: a description rebuilt for an answer after Resolve says that the
  default branch was merged in, without the sha, which is not stored.

## Owner answers

none

## Next

- A crash between the gate's write and the rebuild of the description leaves
  the description without the answer until a later rebuild.
- No test covers a failing answer commit, the rebuilt description after
  Resolve, or a dropped story next to an unsettled `satisfied` one.
