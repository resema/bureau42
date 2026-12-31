# Handoff: Test 179/permission-author

## State

- Two tests in `crates/b42-runner/tests/permission_author.rs`. They drive
  `PermissionWatch` on a `TestSchema` and read the answer file.
  - `f179_a_run_permission_deny_of_bureau42_is_named_as_bureau42s`
  - `f179_the_owners_run_permission_answer_is_written_as_before_beside_bureau42s`
- Both fail now, because bureau42's answer file holds `deny` and the note
  only, without the author.
- The owner's cases are already true today, so they sit in the second test
  before a bureau42 case that fails.
- No stubs, and no production code.

## Assumptions

- ASSUMPTION: the answer file keeps its form: the first line is `deny`, and the
  following lines are the message of the hook.
- ASSUMPTION: the separator between the author words and the note is free. The
  tests ask only that the note comes after the words of `author_words`.
- ASSUMPTION: a bureau42 message never holds the text `the owner` when the note
  does not.
- ASSUMPTION: a decision the owner already kept is not tested for a run
  `permission` item. The spec names no such case.
- ASSUMPTION: no acceptance scenario of the feature is made to pass by this
  story alone, so none has a test here.

## Owner answers

none

## Next

- In `crates/b42-runner/src/permission.rs`, `poll` reads only `answer` and
  `note`. `b42_inbox::store::answered_by` gives `words` and `unconfirmed`,
  with the decision number from the record.
- The record is written in the same transaction as the answer, so it is there
  when the answer is read.
- The hook joins the message lines with spaces, so the words and the note may
  stand on one line or on two.
