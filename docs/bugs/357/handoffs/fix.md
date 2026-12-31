# Fix #357: a handoff fails the markdown check

## State

The three failing tests pass. The 1271 tests of `b42-bug` and of the crates
that depend on it pass. This run changed no code and no test file, only this
handoff. markdownlint-cli2 0.25.0 found no issue in the repository's 370
Markdown files, run before this last sentence was added.

- `handoff::read` rejects a handoff with MD038, and with the MD022 cases below,
  and names the lines. The lane feeds that back to the step.
- The answer that `with_answers` writes leaves a blank line below
  `## Owner answers`.
- `GOOD_HANDOFF` in `fakes.rs` has a blank line around its headings.

**The answer to inbox item 529 is not applied.** It says to apply MD022 in full
and to change the test files with tight headings first. This step may not change
test files, and the attempt that did was refused for it. Without those changes,
tests that expect tight handoffs to be accepted would fail.

So the MD022 check stays partial. It reports a tight heading only when another
section heading in the file has a blank line on that side. A handoff with all
its section headings tight below still passes here and fails in CI.

## Assumptions

- ASSUMPTION: the rule that this step changes no test file comes before the
  answer to inbox item 529.
- ASSUMPTION: rejecting is better than correcting the text, as a corrected text
  would not change the committed file.
- ASSUMPTION: MD022 and MD038 are enough, as the report names only these. Line
  length (MD013), the title (MD041) and other rules are not checked.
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

Inbox item 559:

```text
Question:
The yes to full MD022 (inbox item 529) cannot be applied here, as the fix step may not change test files. Should this fix merge with the partial check, and a separate change space the test headings and apply MD022 in full?

Answer:
Claude on the owner's behalf (delegation to ~17:40 CET): yes, merge this fix with the partial check; it already fixes the most common case (the blank line below '## Owner answers'). The full MD022 check and the spaced test headings follow in a separate change once #366 (approved test changes made by a step) lets a step change those tests.
```

## Next

- The refused attempt changed `question_lane.rs` in `b42-bug`, and
  `question_accept.rs`, `question_feature.rs`, `question_story.rs` and
  `story.rs` in `b42-feature`.
- QUESTION: The yes to full MD022 (inbox item 529) cannot be applied here, as
  the fix step may not change test files. Should this fix merge with the partial
  check, and a separate change space the test headings and apply MD022 in full?
