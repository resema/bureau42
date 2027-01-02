# Handoff: fix of #438

## State

- `IssueForge` has a new call, `reopen`. The GitHub forge sets the issue
  to `open`, the fake forge drops its record of the close. The default
  returns an error, so a forge without it does not silently do nothing.
- The feature lane calls it when an undo rewinds an `accepted` feature.
  The call comes before the new state is saved, so a failed call is tried
  again on the next tick.
- The bug lane's undo port in `b42-wire` now uses the same call. Its
  behaviour is unchanged.
- `bug438_undo_that_takes_a_feature_out_of_accepted_reopens_its_issue`
  passes. No test file changed.
- All 1512 tests of `b42-bug`, `b42-feature`, `b42-wire` and the crates
  that depend on them passed. `cargo fmt --check` is clean, and so is
  clippy on the three changed crates.

## Assumptions

- ASSUMPTION: reopening posts no comment on the issue.
- ASSUMPTION: every undo that takes a feature out of `accepted` reopens
  the issue, whichever decision is undone (a `retry` too).
- ASSUMPTION: the issue is reopened when the feature is rewound, that is
  after the revert is merged, not when the undo is requested.

## Owner answers

none

## Next

- The GitHub call is not covered by a test and has not run against GitHub
  here.
- The issue suggests that Shape checks that every decision of a story is
  reachable within its paths. This fix does not do that; it would be a
  separate item.
