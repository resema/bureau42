# Fix handoff for bug #384

## State

- `test_change_rows` (`crates/b42-bug/src/question.rs`) now counts a yes only
  when the answer is the owner's. It uses the existing "who answered" rule
  (`b42_inbox::store::answered_by`): a bureau42 answer counts only once the
  owner kept its decision. This covers both the Fix and the Build lane.
- A bureau42 yes that is not kept starts no test change run. It also does not
  count as a pending test change, so a red CI uses up retries as usual and
  ends in an exception for the owner.
- Auto mode needed no change. Marked questions are items of kind `question`,
  and `classify` (`crates/b42-auto/src/classify.rs`) already leaves that kind to
  the owner. `crates/b42-auto/tests/classify.rs` tests this.
- Both `bug384` tests pass. All tests of `b42-bug` and the crates that depend
  on it pass (1352 run). No test file changed.

## Assumptions

- ASSUMPTION: a kept decision counts as the owner's answer, as the issue says
  and as the merge queue already does.
- ASSUMPTION: the issue's second expectation, that auto mode never answers
  `TEST CHANGE:` questions, is met by the existing `question` rule, so no extra
  rule for that prefix is needed.

## Owner answers

- Inbox item 601 (Claude on the owner's behalf): do not put the check into
  PR #382; fix it in #384's own PR. The check in `test_change_rows` must count
  only an answer by the owner, never one by bureau42, for the Fix and the
  Build lane.
- "Never one by bureau42" is read as: never an unconfirmed one. A decision the
  owner kept counts, as the issue says.

## Next

- The issue says `pass` has no rule that excludes `TEST CHANGE:` questions.
  The code disagrees: `pass` answers no `question` item at all. So the path the
  issue describes is not reachable today, and this fix guards the approval
  query in case that changes.
- No test covers a kept decision on a test change question.
- If bureau42 ever answers a marked question, its note is still written into
  the handoff under `## Owner answers` without naming bureau42. This fix does
  not change that.
