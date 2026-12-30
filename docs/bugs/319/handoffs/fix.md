# Bug #319: fix

## State

- The Accept lane now closes an `accepted` feature's issue with the comment
  `Accepted in #<pr> (<sha>).` (`AcceptLane::close_issue` in
  `crates/b42-feature/src/accept.rs`).
- New column `accepts.issue_closed` (migration 0055). While it is false, the
  scheduler also ticks the accepted feature, so a failed close is tried again
  on each pass until it succeeds. The feature is `accepted` in the meantime.
- An issue that `closed_as` reports closed is left as it is and marked done.
- New `IssueForge::close_once`. For GitHub it reads the issue's comments and,
  if the same text is there, only closes. So a failure between comment and
  close does not post a second comment.
- No test file is changed. Both `bug319` tests pass, and 1483 tests of the
  changed crates and their dependents passed (4 skipped).
- Checked with throwaway tests, removed before the commit: an issue closed by
  hand gets no call and no comment; `GitHub::close_once` with a fake `gh`
  skips the POST when the comment exists. No committed test covers either.
- The CI failure given to this step named `crates/b42-wire/tests/bug319.rs`
  as a changed test file. This commit does not have that file.

## Assumptions

- ASSUMPTION: the comment text is `Accepted in #<pr> (<sha>).`, with the
  accept pull request and the full merge commit.
- ASSUMPTION: features accepted before this fix get the same check on the
  first pass: an issue still open is commented and closed, a closed one (such
  as #141 and #149) is left alone.
- ASSUMPTION: once the issue was closed or found closed, it is not looked at
  again. A later reopening stays.
- ASSUMPTION: a close that can never succeed (a deleted issue) is retried and
  logged on every pass; there is no Inbox item.

## Owner answers

- From the bug text, 2026-12-30: «file this as a bug».

## Next

- QUESTION: Should the "shift left" rule be added (the feature spec template
  says what happens to the issue at each end state, with a test like
  `crates/b42-wire/tests/bug246.rs`)? It is not part of this fix.
- SYS-47 and SYS-48 in `docs/requirements/system.md` still do not name the
  issue's end state.
- Tests for the closed-by-hand case and for `GitHub::close_once` are worth
  adding in a change that may touch test files.
