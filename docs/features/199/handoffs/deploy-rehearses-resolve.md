# Resolve handoff, feature 199, story deploy-rehearses

## State

- `origin/main` (b947e08) was already merged into the branch: `git merge`
  said "Already up to date", with no conflict. The merge commit that carries
  this file was made with `git commit-tree`, so that `origin/main` is its
  second parent. It brings in nothing from `origin/main`.
- The red `markdown` check was one error, MD033 (inline HTML) on `<step>` in
  `deploy-rehearses-test.md`. The text is now in backticks. No code changed.
- `markdownlint-cli2` 0.25.0 passes on all Markdown files. It ran from a
  temporary folder on Node 20, though it asks for Node 22.
- `cargo nextest run --workspace --profile ci`: 1677 passed, 4 skipped. The
  whole workspace, as nearly every crate depends on `b42-store`.
- There is no Docker and no `herdr` here, so the real-builds test passed
  without running its real part.

## Assumptions

- ASSUMPTION: the handoff files under `docs/features/199/handoffs/` may be
  edited here, although the story paths do not list them. The error was in
  this story's own handoff, and no listed file could turn the check green.

## Owner answers

none

## Next

- The only changes are one line of the test handoff and this file.
