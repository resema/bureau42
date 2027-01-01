# Reproduce bug #393

## State

- Added two regression tests in
  `crates/b42-feature/tests/question_story.rs`. A queue failure runs Resolve,
  which asks the owner to send the story back. The tests answer the Inbox
  question and expect Test or Build to run before the pull request is queued
  again. They check that the run receives the answer, starts from the story
  branch, and preserves its history.
- Both tests failed at the next-run assertion. No step ran after the answer,
  and the pull request had two queue submissions. Product code is unchanged.
- Started Postgres with `b42-postgres` and ran `cargo nextest run --profile ci`
  for `b42-feature`, `b42`, `b42-board`, `b42-wire`, `b42d`, and
  `b42-acceptance`. Of 1,175 tests, 1,173 passed and only the two new tests
  failed.

## Assumptions

- ASSUMPTION: The Test case uses the existing `TEST CHANGE:` question format
  as a fixture for an approved edit requested by Resolve.

## Owner answers

- The issue says the owner approved a return to Test followed by Build for
  F234.10 and supplied the changes for both steps.
- The owner expects an approved return to run the requested step with the
  answer as input, to keep the branch, and to count an approved test change.

## Next

- Route the answered Resolve question before requeueing. The existing
  approved-test-change path works on the story branch, but its question
  lookup only considers Build and Fix. A reset to `ready` starts Test from
  the default branch and replaces the story branch.
