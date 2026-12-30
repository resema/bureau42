# Reproduce #183: outsiders' issues and fork pull requests are acted on

## State

- Added three failing tests in `crates/b42-wire/tests/outsiders.rs`. No other
  code changed.
- `bug183_only_issues_by_the_owner_start_work`: `open_bugs` and
  `open_features` return `[7, 8]`; issue 8 is by `mallory`. Expected `[7]`.
- `bug183_decision_sync_skips_a_pull_request_from_a_fork`: items are raised for
  `PR #29` (own) and `PR #31` (fork). After the answers, sync sends a `PUT` with
  `branch=main` to `o/r`, because the fork's head branch is named `main`.
- `bug183_the_merge_queue_skips_a_pull_request_from_a_fork`: a queued fork pull
  request is merged (`PUT repos/o/r/pulls/31/merge`).
- `cargo nextest run --workspace --profile ci --no-fail-fast`: 1081 tests,
  1078 passed, these 3 failed, 1 skipped.
- `cargo fmt --all -- --check` passes.
- The commit to `main` is shown against the fake `gh` only, not real GitHub.
- Not tested: expected point 2 (a body edited after the label was set), and
  the one Inbox message to the owner about a skipped issue.

## Assumptions

- ASSUMPTION: the owner is the owner part of `owner/name`, and bureau42 runs as
  that account. The fake answers `o` to `GET user` and to `GET repos/o/r`, and
  each issue has `user.login` and `author_association`.
- ASSUMPTION: the fix keeps the issue list request
  (`issues?labels=...&state=open&per_page=100`) and filters its answer. A
  `creator=` filter would miss the fake route and would also hide the issues
  the owner must be told about.
- ASSUMPTION: a fork is told by `head.repo.full_name` differing from the
  registered repository (or `base.repo.full_name`).
- ASSUMPTION: the queue may give a skipped entry any state. The test only
  requires that nothing is updated or merged.
- ASSUMPTION: GitHub's REST issue events do not record body edits, so the
  issue's own assumption in point 2 does not hold. GraphQL
  `userContentEdits` (with `editor`) or `lastEditedAt` and `editor` should.
  This is from memory and was not checked against GitHub.

## Owner answers

none

## Next

- Check how GitHub shows a body edit before fixing point 2, then add a test
  for it: an edit by another account after the label, and one by the owner.
- Add a test for the one-time Inbox message once its place is designed.
- Decision sync needs the fork check in two places: listing pull requests, and
  `commit_one`, for items raised before the fix.
- The queue's `PrInfo` has no head repository yet; `FakeForge` will need it too.
- Older fixtures lack the new fields: `ISSUES` in
  `crates/b42-wire/tests/forge.rs` has no `user`, and the pull requests in
  `tests/decisions.rs` have no `head.repo`. A strict fix must add them there.
