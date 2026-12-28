# Handoff: fix #210

## State

**#210 is only partly fixed. Do not close it, and CI stays red.**

Fixed, in `crates/b42-wire/src/decisions.rs`:

- Decision sync reads every page of open pull requests.
- An answer is not committed when the PR's head repository is `null`
  (deleted fork) or is not the registered repository.

Not fixed:

- `bug210_an_issue_without_a_user_is_not_the_owners` still fails.
- `bug210_an_issue_without_a_node_id_is_not_the_owners` still fails.
- Title edits by others are not checked.
- The queue (`crates/b42-queue/src/gh.rs`) has no fork check.

Test run (`cargo nextest run --workspace --profile ci --no-fail-fast`):
1149 passed, 2 failed (the two above), 1 skipped. `cargo fmt --check` and
clippy on `b42-wire` pass.

Why the two issue tests are left failing:

- They contradict existing tests. `sys1_open_bugs_lists_issues_not_pull_requests`
  and `sys16_open_features_*` in `forge.rs` expect issues with neither `user`
  nor `node_id` to be taken. The new tests expect an issue lacking either one
  to be dropped. Only a rule written around the fixtures satisfies both.
- This branch has no author or edit check to repair. Those are #183 work in
  PR #207, which is not in this checkout.

The fork guard does not fully fail closed: an answer with no `repo` key at all
is still accepted. `u10_an_answer_is_committed_*` and
`u10_a_failed_commit_is_reported_and_retried` leave the key out and expect a
commit.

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

- Bring PR #207 into this branch, or base the fix on its head.
- Then make the author and edit checks fail closed, and add the title check
  and the queue fork check.
- The owner needs to allow test changes: add `user`, `node_id` and
  `author_association` to the issues in `forge.rs`, and `head.repo` to the PRs
  in `decisions.rs`. After that the guard can require `head.repo`.
- Still untested: the refusal of a head in another, existing repository, and a
  failing edits query.
