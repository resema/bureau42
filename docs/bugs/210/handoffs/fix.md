# Handoff: fix #210

## State

**#210 is only partly fixed. Do not close it, and CI stays red.**

**This checkout has no author or edit check.** `open_issues` in
`crates/b42-wire/src/github.rs` takes every open issue labelled `bug` or
`feature`, whoever wrote it. `SECURITY.md` says bureau42 will act only on the
owner's issues.

Fixed by the first fix run, in `crates/b42-wire/src/decisions.rs`:

- Decision sync reads every page of open pull requests.
- An answer is not committed when the PR's head repository is `null`
  (deleted fork) or is not the registered repository.

Not fixed:

- `bug210_an_issue_without_a_user_is_not_the_owners` still fails.
- `bug210_an_issue_without_a_node_id_is_not_the_owners` still fails.
- Title edits by others are not checked.
- The queue (`crates/b42-queue/src/gh.rs`) has no fork check.

The later fix runs changed no product code, only this handoff. The latest run
of `cargo nextest run -p b42-wire --profile ci --no-fail-fast` (2026-12-30):
70 run, 68 passed, 2 failed (the two above). I did not run the tests of `b42d`
or `b42-acceptance`, as no code changed.

Why the two issue tests are left failing:

- They contradict existing tests. `sys1_open_bugs_lists_issues_not_pull_requests`
  and
  `sys16_open_features_asks_for_the_feature_label_and_skips_pull_requests` in
  `crates/b42-wire/tests/forge.rs` expect issues with neither `user` nor
  `node_id` to be taken. The new tests expect an issue lacking either one to be
  dropped.
- A rule such as "drop only when exactly one of the two is missing" would pass
  all of them, but an issue lacking both would still be taken. That is the
  fail-open defect, so I did not write it.
- The checks to repair are #183 work in PR #207, which is not in this checkout.

The fork guard does not fully fail closed: an answer with no `repo` key at all
is still accepted. The `u10_*` tests in `decisions.rs` leave the key out and
expect a commit.

## Assumptions

- ASSUMPTION: GitHub always sends `head.repo`, as `null` for a deleted fork,
  so accepting an absent key has no effect against the real API.
- ASSUMPTION: a head repository other than the registered one gets no commit.
  The answer stays pending and each pass reports an error.
- ASSUMPTION: repository names compare without regard to case.
- ASSUMPTION: the page loop needs no upper limit, since a limit would let
  outsiders' PRs hide the owner's again.

## Owner answers

none

## Next

- QUESTION: May the next run change existing tests? The issues in `forge.rs`
  need `user`, `node_id` and `author_association`, and the PRs in
  `decisions.rs` need `head.repo`. Without this the two failing tests cannot
  pass honestly, and another run will end the same way.
- QUESTION: Should PR #207 be brought into this branch first (recommended)? The
  other choice is to build the checks of #183 anew here, which would likely
  conflict with #207.
- After both, make the author and edit checks fail closed, require
  `head.repo`, and add the title check and the queue fork check.
- Still untested: the refusal of a head in another, existing repository, and a
  failing edits query.
- The CI log given to the fix runs holds database messages and runner cleanup,
  not the test failures. The results above are from the local run.
