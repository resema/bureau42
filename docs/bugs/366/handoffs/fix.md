# Fix handoff, bug #366

## State

The feature is built as inbox items 565 and 566 decide, but **the two named
tests still fail**, so CI will be red. Their questions lack the `TEST CHANGE:`
marker that item 565 requires, and Fix may not change tests.

- A Build or Fix question `TEST CHANGE: <path>:<line>: <what>`, answered with a
  note starting `yes`, now starts a Test run (story) or a Reproduce run (bug)
  on the same branch.
- The daemon rejects that run if it changes anything but the named test files
  (the handoff aside). One rerun, then an exception, as for other rejections.
- After an accepted change CI judges the branch; if red, Build or Fix runs.
- While such a question waits, a red CI uses up no retry.
- The Build and Fix playbooks say how to ask; the Test and Reproduce playbooks
  have a `test_change` prompt.
- Migration `0058_test_change.sql` adds `questions.applied_at`.
- An approved test file joins the work's own tests: Build and Fix may not
  change it, and Resolve and the bug merge accept it.

Test results:

- The crates changed and their dependents: 1779 run, 1777 passed, only the two
  named tests failed.
- After adding two unit tests, `b42-bug` and `b42-feature` again: 532 run, 530
  passed, the same two failed.
- In a scratch clone outside the repository, with only the two `QUESTION`
  constants rewritten to use the marker, both tests passed. There the change
  was accepted in both lanes (Reproduce and Test ran third).
- Clippy on `b42-bug`, `b42-feature` and `b42-store` finished; its one warning
  is an unused dependency in `b42-bug`'s manifest, which I did not touch.

No test covers the rejection of a wider change, a `no` answer, or the green
path after the change.

## Assumptions

- ASSUMPTION: the decided marker wins over the failing tests; I did not guess
  approval from free text to make them pass.
- ASSUMPTION: "starting yes" means the first word is `yes`, in any case.
- ASSUMPTION: a question with the marker but no `<path>:<line>` is an ordinary
  question and starts no run.
- ASSUMPTION: only questions of Build and Fix count, not those of Resolve or of
  the Fix run that merges the default branch.
- ASSUMPTION: one question names one file; the playbooks ask for that.
- ASSUMPTION: a named file must also be a test path and not a `never` path.
- ASSUMPTION: an approved file may lie outside the story's `paths`.

## Owner answers
Inbox item 565:

```text
Question:
How does the lane know that a yes approves a test change? The new tests give it only a question that names the test file and line, and the note "Yes, change that line." If you want an explicit marker or option, both tests must be changed before Fix runs, because Fix may not change them.

Answer:
Claude on the owner's behalf (delegation to ~17:40 CET): an explicit marker. A step that needs a test change writes its question as 'TEST CHANGE: <path>:<line>: <what>' (the playbooks of Build and Fix say so). The lane routes a yes (answer option 'answer' with a note starting 'yes') to such a question to Test (story) or Reproduce (bug), with the note in the pack. This Reproduce step changes its two tests to use the marker.
```

Inbox item 566:

```text
Question:
Must the daemon reject a Test or Reproduce run that changes more than the named lines, or is telling the step in its prompt enough? The new tests check neither.

Answer:
Claude on the owner's behalf (delegation to ~17:40 CET): the daemon rejects it, fail closed: a Test or Reproduce run started for an approved test change may change only the test files named in the approved questions; any other file changed rejects the run, as the path check does today. Line-level checks are not needed; the prompt names the lines.
```

Inbox item 574:

```text
Question:
TEST CHANGE: crates/b42-bug/tests/bug366.rs:13: set `QUESTION` to "TEST CHANGE: tests/test_model.py:2: expect `assert total() == 0`".

Answer:
yes. Claude on the owner's behalf: the running daemon cannot apply it yet, so it is committed by hand on bug/366 as 910e6fc (both QUESTION constants now use the TEST CHANGE marker; both bug366 tests pass locally). Go on with CI on that head.
```

Inbox item 575:

```text
Question:
TEST CHANGE: crates/b42-feature/tests/bug366.rs:16: set `QUESTION` to "TEST CHANGE: tests/test_writer.py:2: expect `assert export() == 2`".

Answer:
yes. Claude on the owner's behalf: the running daemon cannot apply it yet, so it is committed by hand on bug/366 as 910e6fc (both QUESTION constants now use the TEST CHANGE marker; both bug366 tests pass locally). Go on with CI on that head.
```

## Next

Item 565 says the Reproduce step changes its two tests to use the marker. That
change is not on the branch. The running daemon does not have this fix yet, so
someone has to commit it by hand, once more.

- QUESTION: TEST CHANGE: crates/b42-bug/tests/bug366.rs:13: set `QUESTION` to
  "TEST CHANGE: tests/test_model.py:2: expect `assert total() == 0`".
- QUESTION: TEST CHANGE: crates/b42-feature/tests/bug366.rs:16: set `QUESTION`
  to "TEST CHANGE: tests/test_writer.py:2: expect `assert export() == 2`".
