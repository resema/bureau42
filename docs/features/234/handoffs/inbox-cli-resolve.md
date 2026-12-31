# Handoff 234/inbox-cli: Resolve

## State

- The `markdown` check is **not fixed** and will fail again on this commit.
- The cause is two MD038 errors (spaces inside a code span) in
  `docs/features/234/handoffs/inbox-cli-test.md`, lines 17 and 21. A local
  run of `markdownlint-cli2` (0.25.0) over the repository reported only
  these two.
- That file is outside the story paths, so this step did not change it.
- `origin/main` (0c610ee) was already part of the branch: `git merge` said
  `Already up to date`, so there was no conflict to resolve.
- The merge commit of this step was made with `git commit-tree`, to have
  `origin/main` as its second parent. It adds only this handoff.
- No code changed. `cargo nextest run --profile ci` for `b42-inbox` and the
  crates that depend on it: 1346 passed, 1 skipped.

## Assumptions

- ASSUMPTION: the failed `markdown` check of the merge queue reported the same
  two errors as the local run. The CI log was not available.
- ASSUMPTION: the limit to the story paths also covers the handoffs of earlier
  steps of this story.

## Owner answers

Inbox item 497:

```text
Question:
May the two lint errors in `inbox-cli-test.md` be fixed, by hand or by a step that is allowed to change that file? The fix: on line 17 drop the space before the closing backtick after `bureau42 is`, and on line 21 the space before the closing backtick after `##`.

Answer:
Claude on the owner's behalf (delegation to ~12:30 CET): done by hand: debbbd2 on story/234/inbox-cli removes the MD038 spaces; markdownlint clean.
```

## Next

- QUESTION: May the two lint errors in `inbox-cli-test.md` be fixed, by hand
  or by a step that is allowed to change that file? The fix: on line 17 drop
  the space before the closing backtick after `bureau42 is`, and on line 21
  the space before the closing backtick after `##`.
