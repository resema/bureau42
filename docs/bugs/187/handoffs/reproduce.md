# Handoff: reproduce #187

## State

Two tests in `crates/b42-bug/tests/lane.rs` show the bug. Both fail now.
The other 96 tests of `b42-bug` pass. The rest of the workspace was not run.
No product code changed.

- `sys62_a_send_back_that_asks_for_a_test_lets_the_fix_add_one`: after the
  send-back the fix adds `tests/test_negative.py`. The lane rejects it and
  runs `fix` again (4 runs, 3 expected).
- `sys62_the_rerun_of_a_rejected_fix_still_has_the_owners_note`: after the
  send-back the fix edits the reproduce test. It is rejected, as it should
  be, but the rerun's prompt holds only the rejection, not the owner's note.

The rule that a fix without such a note may not change test files is already
covered by `sys4_fix_rules_never_repro_files_and_test_paths`.

## Assumptions

- ASSUMPTION: the note in the tests, "add one test: a negative subtotal keeps
  its sign", counts as a note that asks for a test. How the lane decides that
  is left to the fix.
- ASSUMPTION: an accepted new test needs no rerun and no Inbox item.
- ASSUMPTION: the rerun's prompt holds the note word for word.

## Owner answers

none

## Next

- Expected point 3 (the Inbox item says the request was not met) has no test.
  In the observed case the rerun changed only the handoff and went to the
  queue. How the lane learns that the request was not met, and where the
  Inbox shows it, is a design choice: the queue port takes no text today.
  The fix step should handle it and say how.
- The first test only shows that a new test file is accepted. It does not show
  that a reproduce test stays protected after the send-back; the second does.
- A new test file and a changed existing test are different things. The issue
  allows new tests only; no test here covers an edit to an older test that the
  reproduce commit did not touch.
- ASSUMPTION (from the issue, still not checked): the feature lane's Build has
  the same gap. No test covers it.
