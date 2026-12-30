# Fix handoff for bug #205

## State

- When the merge queue ends a bug's entry with "conflict with main", the bug
  is no longer queued again as it is. The bug stays `queued` without a queue
  entry, and the next tick runs the Fix step as a merge of `main` into
  `bug/<n>` (prompt: section `merge` of `playbooks/fix.md`).
- The result must be one merge commit that passes `policy::check_merge`. It
  is pushed, the pull request brief is rebuilt, CI must be green, and only
  then is it queued again. The handoff of that run is `handoffs/resolve.md`.
- After an agent error or a rejected result the merge is rerun once. If that
  fails too, on any other step failure, or on a second conflict in the queue,
  the Inbox gets "conflict with main not resolved" with the conflicting files.
  `retry` merges again.
- The files come from the new `CodeHost::conflict_files` (`git merge-tree` in
  a clone of the daemon's own).
- New migration `0045_bug_resume_queued.sql` lets a bug resume in `queued`.
- `QUEUE_CONFLICT` and `is_marker` moved from `b42-feature` to `b42-bug`.

Third Fix run (2026-12-28):

- No code, test or playbook changed; this commit changes only this handoff.
- The `markdown` check fails on `14a96cc`: MD012, two blank lines in a row in
  this file. This commit removes one. `npx markdownlint-cli2` found no other
  error in 149 files (run on Node 20, though it asks for Node 22).
- At `14a96cc` these pass locally: `b42-postgres`, then `cargo nextest run
  --workspace --profile ci --no-fail-fast` (1153 passed, 1 skipped, the bug205
  test among them; 662 s), `cargo test --workspace --doc`, `cargo clippy
  --workspace --all-targets -- -D warnings` and `cargo fmt --all --check`.
- The cause of the `ci / rust` failure is still not known.

Second Fix run (2026-12-28), after the merge queue ended `Failed` with
"checks failed: markdown, ci / rust":

- No code, test or playbook changed; this commit changes only this handoff.
- At `c8dfda1` (the branch with `main` merged in) these pass locally:
  `cargo nextest run --workspace --profile ci --no-fail-fast` (1153 passed,
  1 skipped, the bug205 test among them), `cargo test --workspace --doc`,
  `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check`.
- The `markdown` check was not run: the linter is not installed here and could
  not be fetched offline. A search for long lines in `docs/bugs`, `README.md`,
  `AGENTS.md` and `docs/design` showed only tables and diagrams.
- The cause of the failed checks is not known. Their logs were not available.

## Assumptions

- ASSUMPTION: the failed checks came from something outside this commit's
  content, for example CI jobs that did not start, or a `main` newer than the
  one merged here. Neither was checked.
- ASSUMPTION: the queue's detail text "conflict with main" is the whole
  contract; there is no separate failure code.
- ASSUMPTION: the merge and the other queue failures share one automatic
  attempt (`queue_retries`). A conflict after an earlier queue failure goes to
  the owner at once.
- ASSUMPTION: the merge runs as a Fix step, because the runner books a Resolve
  run to a feature.
- ASSUMPTION: CI that is red after the merge gets one Fix rerun.

## Owner answers

none

## Next

- If `ci / rust` fails again, read the job log on GitHub first. The local
  passes do not show that a new run will be green.
- The pull request touches protected (`ask`) paths, among them `lane.rs`,
  `policy.rs`, `playbooks/fix.md` and the new migration, so it needs the
  owner's word to merge.
- A bug that already waits in an Inbox item (Inbox 132) keeps its old resume
  state: `retry` runs Fix on the old branch, and the next conflict then takes
  the new path.
- Features and stories were not changed. Stories have Resolve and design pull
  requests have Rebase. The Accept lane still queues again unchanged after any
  queue failure (`crates/b42-feature/src/accept.rs`); that looks like the same
  fault and is worth its own bug.
- No test in `crates/*/tests/` covers the merge succeeding or the Inbox text.
  Both were run once with a temporary test that is not committed, since the
  Fix step may not change test files. `check_merge` and `conflict_files` have
  unit tests.
