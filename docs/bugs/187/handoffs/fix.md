# Handoff: fix of bug 187

## State

- The bug lane keeps the send-back note in `bugs.owner_note` (migration 0044)
  and adds it to every later fix prompt, also after a rejected fix or red CI.
- A note that asks for a test lets the fix add new test files, or add lines to
  existing ones. Files of the reproduce commit stay forbidden.
- Without such a note the fix may not change any test file, as before. A test
  file renamed away is now rejected too (also in the feature lane's Build).
- If no pushed fix adds a test, the pull request description says so at the
  top, so the merge queue's Inbox item shows it. The exception item and the
  closing comment on the issue say so too.

## Assumptions

- ASSUMPTION: a note asks for a test when it has the word `test` or `tests`.
  "No test needed" counts too: it allows added tests and, if none is added,
  shows the "Not done" line.
- ASSUMPTION: adding a test to an existing test file is allowed. Added lines
  can also weaken a test (for example `#[ignore]`); this is not checked.
- ASSUMPTION: "a test was added" means a pushed fix added lines to a test file.
  Whether they are the test the owner meant is not checked, and tests written
  inside source files (`#[cfg(test)]`) do not count.

## Owner answers

none

## Next

- A pull request on no protected path merges without an Inbox item. There the
  "Not done" line is only in the description and in the issue's closing
  comment. A separate Inbox notice would be needed to cover it.
- The feature lane's Build has the same gap: a rejected Build overwrites the
  note, and a new test file is rejected. Seen in `story.rs`, not changed.
