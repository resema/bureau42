# Resolve handoff, feature 199, story install

## State

- `origin/main` (e0fe30f) was already part of the branch at 8f61d47, so
  `git merge origin/main` said "Already up to date". There was no conflict.
- The commit that adds this file is a merge commit built with
  `git commit-tree`, with 8f61d47 and `origin/main` as its parents, because
  `git commit` cannot make one here. It changes only this file.
- The merge queue reported `checks failed: markdown`. On this tree
  `npx markdownlint-cli2` found 0 issues in 307 files. 845ff6e had already
  fixed an MD033 error in `install-build.md`. No code was changed.
- `cargo nextest run -p b42 --profile ci` passed (232 tests). No crate depends
  on `b42`.

## Assumptions

- ASSUMPTION: the reported failure is the MD033 error that 845ff6e fixed. The
  queue's message names no file or commit, and no CI log was given.
- ASSUMPTION: the local linter run stands for CI's. It was
  `markdownlint-cli2` 0.25.0 on Node 20, which warns that it wants Node 22.

## Owner answers

none

## Next

- There is nothing of the default branch to review in this commit.
- If `markdown` fails again on this commit, the cause is not reproduced here;
  the CI log of that run is needed.
