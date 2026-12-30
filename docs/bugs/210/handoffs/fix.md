# Handoff: fix #210

## State

**The four named tests pass, but two older tests now fail, so CI stays red.
#210 is not fully fixed; do not close it.**

Failing, both in `crates/b42-wire/tests/forge.rs`:

- `sys1_open_bugs_lists_issues_not_pull_requests`
- `sys16_open_features_asks_for_the_feature_label_and_skips_pull_requests`

Their issues have neither `user` nor `node_id`, and they expect them to be
taken. #210 says such an issue is not the owner's. No honest rule passes both
these and the new tests, and test files were not to be changed.

Done:

- `crates/b42-wire/src/github.rs`: an issue labelled `bug` or `feature` is
  taken only when `user.login` is the repository owner and `node_id` is there.
  Before, every such issue was taken, whoever wrote it.
- `crates/b42-wire/src/decisions.rs` (first fix run): every page of open pull
  requests is read, and no answer is committed when the head repository is
  `null` or another repository.

Not done:

- No edit check exists here, so body and title edits by others are not seen.
  `node_id` is only required to be present.
- The queue (`crates/b42-queue/src/gh.rs`) has no fork check.
- An answer whose PR has no `head.repo` key at all is still committed; the
  `u10_*` tests in `decisions.rs` leave the key out and expect a commit.

Tests run (2026-12-30): `cargo nextest run -p b42-wire -p b42d
-p b42-acceptance --profile ci --no-fail-fast`, after `cargo build -p b42`:
91 run, 89 passed, 2 failed (the two above). `cargo fmt --check` and clippy on
`b42-wire` pass.

## Assumptions

- ASSUMPTION: the owner of `o/r` is the user with login `o`, compared without
  regard to case. In a repository owned by an organisation no issue is taken.
- ASSUMPTION: bureau42 files its own issues with the owner's login. Under a
  bot account it would not see them again and could file duplicates.
- ASSUMPTION: an issue that is not the owner's is left out without an error.
- ASSUMPTION: GitHub always sends `head.repo`, as `null` for a deleted fork.
- ASSUMPTION: the page loop needs no upper limit, since a limit would let
  outsiders' PRs hide the owner's again.

## Owner answers

none

## Next

- QUESTION: May the next run change the existing tests (recommended)? The two
  issue tests in `forge.rs` need `user` and `node_id` in their issues. To
  require `head.repo` too, the PRs in `decisions.rs` need it.
- QUESTION: Should PR #207 be brought into this branch for the edit check and
  the queue fork check (recommended)? The other choice is to build them anew
  here, which would likely conflict with #207.
- Still untested: the refusal of a head in another, existing repository, and a
  failing edits query.
