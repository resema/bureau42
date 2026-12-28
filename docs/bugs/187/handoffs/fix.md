# Handoff: fix of bug 187

## State

- The bug lane keeps the send-back note in `bugs.owner_note` (migration 0045)
  and adds it to every later fix prompt, also after a rejected fix or red CI.
- A note that asks for a test lets the fix add new test files, or add lines to
  existing ones. Files of the reproduce commit stay forbidden.
- Without such a note the fix may not change any test file, as before. A test
  file renamed away is now rejected too (also in the feature lane's Build).
- If no pushed fix adds a test, the pull request description says so at the
  top, so the merge queue's Inbox item shows it. The exception item and the
  closing comment on the issue say so too.
- Rerun after the merge queue ended with `markdown` and `ci / rust` failed:
  no code changed, and the cause was not reproduced here. On this branch,
  with the migration renumbered to 0045, these pass: 1131 tests (the two
  sys62 tests among them), doc tests, `cargo fmt --check`, clippy and
  `markdownlint-cli2` (under Node 20; it asks for 22).
- Not run to the end here: `b42-acceptance` and `b42::observer_supervise`.
  Their daemon scenarios were slow and I stopped them.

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

- If the queue fails again, read the logs of the two checks on GitHub. The
  input of this run named the checks only, not their errors.
- A pull request on no protected path merges without an Inbox item. There the
  "Not done" line is only in the description and in the issue's closing
  comment. A separate Inbox notice would be needed to cover it.
- The feature lane's Build has the same gap: a rejected Build overwrites the
  note, and a new test file is rejected. Seen in `story.rs`, not changed.
