# Handoff: bug-questions, Test step (feature #201)

## State

Added 12 tests in `crates/b42-bug/tests/question_lane.rs`. No stubs, no
production code. All 12 fail, because the bug lane calls neither `record` nor
`gate` nor `answers`.

- Scenario 1: `a_question_reaches_the_inbox`.
- Scenario 2: `the_next_step_waits_while_the_question_is_open`.
- Scenario 3: `the_answer_reaches_the_next_step`.
- Scenario 4: `two_questions_hold_until_both_are_answered`.
- Scenario 7, then a Fix question:
  `notes_only_go_on_and_a_fix_question_holds_the_pull_request`.
- CI pending: `no_answer_is_committed_while_ci_is_pending`.
- Queueing, description, queue poll and CI on main:
  `a_question_holds_the_requeue_and_the_description_is_rebuilt`.
- Merge of main:
  `a_merge_run_gets_the_answers_and_its_question_holds_the_queue`.
- Reproduce gated: `a_rerun_of_reproduce_waits_and_gets_the_answer`.
- Rejected runs: `only_an_accepted_handoff_records_its_questions`.
- One transaction: `the_bug_its_handoff_and_the_questions_are_saved_together`.
- `close_if_green`:
  `a_bug_with_an_open_question_still_closes_when_its_test_is_green`.

Checks: `cargo nextest run -p b42-bug --profile ci` (156 passed, the 12 new
tests failed), `cargo clippy -p b42-bug --all-targets -- -D warnings` and
`cargo fmt --all --check` pass. The crates that depend on `b42-bug` were not
run: only a test file of `b42-bug` changed.

## Assumptions

- ASSUMPTION: the Fix run that merges main is an accepted Fix handoff too
  (SYS-141). Its questions are recorded and hold the queueing, their answers
  are written to `resolve.md`, and its pack has the earlier answers.
- ASSUMPTION: a rejected fix is one the lane does not accept, also for a
  handoff that lacks sections; it records nothing.
- ASSUMPTION: the gate writes and the gated step goes on without a `Waiting`
  tick between them.
- ASSUMPTION: a held tick returns `Outcome::Waiting`.
- ASSUMPTION: one pack entry holds the question and its note, as the string of
  `answers()` does. Its file name is free.
- ASSUMPTION: the toast is asked for once per item, through `Inbox::toast`,
  after the transaction is committed.
- ASSUMPTION: no test passes a transaction to `save` or `set_handoff` itself,
  as that would not compile today. The one transaction is tested by making the
  insert into `questions` fail.

## Owner answers

none

## Next

- `save` and `set_handoff` can take `impl sqlx::PgExecutor<'_>`, so that
  callers with `&PgPool` stay as they are.
- `open_pr` saves the bug right after it opens the pull request; the gate has
  to come before that.
- With a pull request already open and no send-back, `describe_again` returns
  early. The rebuild after `gate` wrote cannot rely on it.
- The `merge` section of `playbooks/fix.md` does not tell the step the
  `QUESTION:` marker. That file is outside this story's paths, so a merge run
  is not asked to mark questions.
