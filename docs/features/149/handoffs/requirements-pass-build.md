# Handoff: Build 149/requirements-pass

## State

- `crates/b42-feature/src/requirements.rs` has `pass`, `read` and the `Display`
  of `Status`. No stub is left. `lib.rs` and `fakes.rs` are unchanged.
- The workspace test command passed: 1094 passed, 1 skipped. Clippy on
  `b42-feature` with `-D warnings` was clean. `cargo fmt --all` ran after
  these two, and changed line breaks only.
- The CI output given to this step is the Postgres log at the end of a job. It
  names no failing test.
- Nothing calls `pass` yet; `b42d` running it is a later story.
- A merged feature is marked in `requirement_heads` with `merged #<pr>` in
  place of a commit. Such a feature causes no further call to the code host.
- A pass tries every feature even after a failure and returns the first error.

## Assumptions

- ASSUMPTION: a `dropped` story still counts as one that builds its
  requirement, also with `left_out`, so the requirement is not `fulfilled`.
  arc42 08 asks for all to be `shipped` or `satisfied`.
- ASSUMPTION: the stories of a dropped feature count in the same way.
- ASSUMPTION: a SYS entry may name several StR, as in `(StR-11, StR-12.)` in
  this repository. `requirements.str_id` then holds `StR-11,StR-12`.
- ASSUMPTION: the note that names the StR is the last `(StR-` of the entry.
- ASSUMPTION: a merged design pull request is read only in a pass that could
  read the default branch, so its branch rows do not go before that.
- ASSUMPTION: after the merge, `feature.md` and the SYS of the reserved block
  are both read from the default branch.
- ASSUMPTION: a file that a ref does not have counts as empty.
- ASSUMPTION: a failed pull request read does not stop the other features.

## Owner answers

none

## Next

- The story that runs the pass in `b42d` should log the returned error.
- Read `str_id` as a comma separated list, or use `requirements::read`.
- Please confirm how dropped stories should count; no test or document says.
- A pass asks for the merge state of each unmerged design pull request every
  time, also while no head moved. Only file reads are skipped.
