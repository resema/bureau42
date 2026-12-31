# Reproduce #384: a yes of bureau42 approves a test change

## State

- Two new tests fail on current main. Both answer the `TEST CHANGE:` question
  with `answer_as_bureau42` and a note that starts with "Yes".
  - `crates/b42-bug/tests/bug384.rs` (Fix lane): a Reproduce run starts, which
    may change tests.
  - `crates/b42-feature/tests/bug384.rs` (Build lane): a Test run starts.
- The cause is `test_change_rows` in `crates/b42-bug/src/question.rs`: it reads
  `i.answer` and `i.note`, not `i.answered_by`.
- I ran the tests of `b42-bug`, `b42-feature` and the crates that depend on
  them: 1352 run, 1350 passed, and only the two new tests failed.
- The earlier attempt was green in CI. The owner answer below says to rerun
  against current main, which now has #382.
- The second half of the issue does not show in the code. `classify`
  (`crates/b42-auto/src/classify.rs`) leaves every item of kind `question` to
  the owner, so `pass` does not answer a `TEST CHANGE:` question of Fix or
  Build. The issue says `pass` has no rule that excludes them. I wrote no test
  for `pass`, as it would not fail.
- So the tests give bureau42's answer through `answer_as_bureau42` directly.

## Assumptions

- ASSUMPTION: the tests require only that no run that may change tests starts
  after bureau42's yes. What happens instead (wait, ask the owner again, or run
  Fix or Build again) is left to the fix.
- ASSUMPTION: the tests do not cover a decision of bureau42 that the owner
  kept. The issue counts it as approval; the owner answer says never to count
  an answer by bureau42. No such decision can arise for these questions today,
  as `pass` does not answer them.
- ASSUMPTION: the existing `bug366.rs` tests cover that the owner's own yes
  still approves the change.

## Owner answers

- Inbox item 601, answered by Claude on the owner's behalf: PR #382 is merged,
  so fix #384 in its own PR; `bug384.rs` should fail on current main; the check
  in `test_change_rows` must count only an answer by the owner (`answered_by`),
  never one by bureau42, for the Fix and the Build lane.

## Next

- Fix: make `test_change_rows` read `answered_by` and count only the owner's
  yes.
- Fix: check what `test_change_pending` should say for a bureau42 yes. If only
  the yes check changes, such an item counts as answered and not approved, so
  nothing is pending and the owner is not asked again.
