# Handoff: Test 209/s5

## State

- Wrote 7 tests in `crates/b42-bug/tests/text_taken.rs`:
  - `a_stored_text_replaced_before_the_prompt_is_built_is_in_the_prompt`
  - `the_mark_is_set_when_the_runner_is_called`
  - `a_text_written_to_the_row_during_the_run_survives_the_save`
  - `a_run_refused_by_a_held_plan_window_clears_the_mark`
  - `a_run_refused_by_a_failed_clone_clears_the_mark`
  - `a_run_that_fails_with_a_step_runs_row_keeps_the_mark`
  - `a_failed_step_keeps_the_mark`
- No stubs, and no change to `tests/common/mod.rs`.
- Ran `b42-postgres`, then
  `cargo nextest run -p b42-bug --test text_taken`: 7 run, 7 failed. The
  failures shown say no mark was set at the runner call, or, in the prompt
  test, that the prompt still holds the earlier text.
- No test for "a tick that carries out an undo leaves title, body and mark as
  they were". The bug lane on this branch has no undo:
  `crates/b42-auto/src/undo.rs` holds only its doc comment, and nothing in
  `b42-bug` reads `auto_undos`. So story `undo-bug` of feature 179 is not
  here, though the spec says s5 starts after 179 is merged.
- No test covers a scenario of the acceptance demo in `feature.md`: each needs
  intake (`s3`) or the command (`s4`).

## Assumptions

- ASSUMPTION: `undo-bug` of 179 is not merged, so its tick cannot be tested
  here. Whoever builds it after s5 keeps that tick from writing title, body or
  mark.
- ASSUMPTION: the lane may set the mark at any point of the tick before the
  prompt is built. The prompt test accepts that, as long as the prompt holds
  what the row holds afterwards.
- ASSUMPTION: a failed step (`StepStatus::Failed`) keeps the mark even with no
  `step_runs` row. Only an `Err` of the run clears it, as the spec says "fails
  with an error".
- ASSUMPTION: any row of this bug in `step_runs` keeps the mark, also one of an
  earlier run. Rows of other bugs do not count.

## Owner answers

Inbox item 427:

```text
Question:
the undo part of the spec has nothing to build on, as `undo-bug` of 179 is not on this branch. Should s5 be built now and `undo-bug` take over that rule, or should s5 wait for 179?

Answer:
Claude on the owner's behalf (delegation to 02:30 CET): build s5 now without the undo part; F179 story undo-bug takes over the rule 'a tick that carries out an undo leaves title, body and mark as they were' and its test.
```

## Next

- The tests use only existing interfaces. The column `bugs.text_taken_at` is
  already there (`0052_adoptions.sql`).
- The tests wrap `StepRunner` and `CodeHost` of the fake inside the test file,
  so `fakes.rs` needs no change for them.
- A held plan window and a failed clone both reach the lane as an `Err` of
  `StepRunner::run`. The lane must clear the mark and still return that error
  (the held case is downcast to `PlanWindowHeld`).
- `store::save` writes neither title, body nor mark today; keep it so.
- QUESTION: the undo part of the spec has nothing to build on, as `undo-bug`
  of 179 is not on this branch. Should s5 be built now and `undo-bug` take
  over that rule, or should s5 wait for 179?
