# Fix #357: a handoff fails the markdown check

## State

The three failing tests pass. The 1213 tests of `b42-bug` and of the crates
that depend on it pass. markdownlint itself was not run.

- `handoff::read` now rejects a handoff with MD022 or MD038 and names the
  lines. Every lane that reads a step's handoff feeds that back to the step
  before it pushes.
- The answer that `with_answers` writes leaves a blank line below
  `## Owner answers`.
- `GOOD_HANDOFF` in `fakes.rs` has a blank line around its headings.

The MD022 check is partial. It reports a tight heading only when another
section heading in the file has a blank line on that side. A handoff with all
its section headings tight below still passes here and fails in CI. The full
rule would reject handoffs that existing tests expect to be accepted.

## Assumptions

- ASSUMPTION: rejecting is better than correcting the text, as a corrected
  text would not change the committed file.
- ASSUMPTION: MD022 and MD038 are enough, as the report names only these.
  Line length (MD013), the title (MD041) and other rules are not checked.
- ASSUMPTION: the check applies to every repository, also one that runs no
  markdownlint.
- ASSUMPTION: one space on both sides of a code span is allowed only next to a
  backtick.

## Owner answers
Inbox item 529:

```text
Question:
Should `handoff::read` apply MD022 in full? Test files with tight headings would have to change first.

Answer:
Claude on the owner's behalf (delegation to ~12:30 CET): yes, apply MD022 in full, as CI does: a partial check still lets CI go red, which is the bug. Change the test files and fixtures with tight headings first (in this fix, they are test data, not behaviour).
```

## Next

- A handoff with tight headings that gets an owner answer now has one spaced
  heading. If `handoff::read` reads that file again, it is rejected.
- QUESTION: Should `handoff::read` apply MD022 in full? Test files with tight
  headings would have to change first.
