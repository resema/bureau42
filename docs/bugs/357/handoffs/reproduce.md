# Reproduce #357: a handoff fails the markdown check

## State

Three tests were added and all three fail on the current code. Nothing is
fixed.

- `crates/b42-bug/tests/handoff_markdown.rs`: `handoff::read` accepts a
  step's handoff with an MD022 violation, and one with an MD038 violation,
  and returns the text unchanged.
  - `bug357_a_heading_followed_by_text_is_not_taken_as_it_is`
  - `bug357_a_space_inside_a_code_span_is_not_taken_as_it_is`
- `crates/b42-bug/tests/question_lane.rs`:
  `bug357_the_written_answer_leaves_a_blank_line_after_the_heading`. The
  daemon itself breaks a clean handoff: `with_answers` in
  `crates/b42-bug/src/question.rs` writes the answer block directly under
  `## Owner answers`, with no blank line (MD022).

I ran `cargo nextest run --profile ci --no-fail-fast` for `b42-bug`, `b42`,
`b42-board`, `b42-acceptance`, `b42-feature`, `b42-wire`, `b42d` and
`b42-queue`: 1213 tests, 1210 passed, and the three above failed.

In an earlier run of the same crates,
`b42::install an_install_that_died_while_checking_or_rolling_back_is_finished`
timed out after 60 seconds. It did not fail in the second run.

## Assumptions

- ASSUMPTION: the two tests on `handoff::read` allow either fix there: an
  error that goes back to the step, or a corrected text. A fix that corrects
  the file only somewhere else would need these tests moved.
- ASSUMPTION: only MD022 and MD038 are tested, as those are the rules the
  report names. The check in CI has more rules.
- ASSUMPTION: the MD022 failure in `inbox-cli-resolve.md` line 25 came from
  `with_answers`. The pattern matches, but I did not see that file.

## Owner answers

none

## Next

- A corrected text returned by `handoff::read` does not change the committed
  file. A fix that corrects the text must also get it into the commit, or CI
  stays red. The tests do not check this.
- `GOOD_HANDOFF` in `crates/b42-bug/src/fakes.rs` has headings followed
  directly by text. So do handoff texts in several tests. A check that
  rejects MD022 would reject them too.
- markdownlint was not run here, on this file or on any other.
