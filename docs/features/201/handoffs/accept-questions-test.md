# Handoff: accept-questions, Test step (feature #201)

## State

Wrote 6 tests in `crates/b42-feature/tests/question_accept.rs`. No stubs and
no production code.

- `an_accept_question_holds_the_queue_until_the_answer_is_committed`
- `two_accept_questions_hold_the_queue_until_both_are_answered`
- `an_accept_question_does_not_stop_the_ci_wait`
- `an_accept_question_lets_the_bugs_go_on_and_holds_the_next_accept_run`
- `a_rerun_of_accept_gets_the_answers_of_the_acceptance_and_the_feature`
- `only_an_accepted_accept_handoff_raises_its_question`

All 6 fail because the Accept lane records no question and holds nothing. The
other 315 tests of `b42-feature` pass. `cargo fmt --all --check` passes, and
so does clippy on the new test. Crates that depend on `b42-feature` were not
run: only a test file was added.

Of the acceptance demo, the tests cover for Accept: a question reaches the
Inbox, the next step waits, the answer reaches the next step, two questions.
"No question" already holds today, so it has no test of its own. "Shape asks
nothing" and "one story asks" belong to other stories.

## Assumptions

- ASSUMPTION: the lane calls `toast` once for each new item, in the order of
  the questions.
- ASSUMPTION: a held lane returns `Waiting` and stays in `ready` (before the
  step) or `green` (before queueing).
- ASSUMPTION: the pull request is still opened while the question is open. Only
  queueing and the Accept step are gated.
- ASSUMPTION: an answer given while CI is pending is committed only after CI is
  judged, at the gate before queueing.
- ASSUMPTION: the answers are in some file of the context pack; the tests do
  not fix its name, nor whether the prompt has them too.
- ASSUMPTION: an accepted handoff is one that passed the paths check and the
  handoff check. The tests do not fix what a later CI rejection does with its
  question.

## Owner answers

none

## Next

- Call `question::record` with `Work::Acceptance`, step Accept, branch
  `accept/<n>` and the handoff path, in the transaction that saves the row and
  the stored handoff. Then call `toast` for each id.
- Gate both places that queue: state `green`, and `queued` with no entry, which
  goes through `enqueue` too.
- A commit by `gate` moves the branch head, and `head_sha` keeps the old one.
  No test fixes whether the lane reads it again.
- When `gate` says `wrote`, rebuild the description of an open pull request.
