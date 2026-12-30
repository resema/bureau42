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
- Migration `0047_bug_resume_queued.sql` lets a bug resume in `queued`.
- `QUEUE_CONFLICT` and `is_marker` moved from `b42-feature` to `b42-bug`.

Fourth Fix run (2026-12-30), after "the step ran longer than 1200 s":

- No code, test or playbook changed; this commit changes only this handoff.
- At `457f425` (the branch with `main` merged in) these pass locally:
  `cargo nextest run --workspace --profile ci --no-fail-fast` (1208 passed,
  3 skipped), `cargo nextest run -p b42-bug --profile ci` (101 passed, the
  bug205 test among them), `cargo test --workspace --doc`, `cargo clippy
  --workspace --all-targets -- -D warnings` and `cargo fmt --all --check`.
- The `markdown` check was not run in this run.
- The workspace tests themselves took 114 s here, after the build.

## Assumptions

- ASSUMPTION: the 1200 s limit was hit by something other than a fault in
  this branch's code. Which step it was, and why it ran that long, is not
  known; the only output available was that one line.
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

- If the 1200 s limit is hit again, find out which command was running. The
  local passes do not show that a new run will be green or fast enough.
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
  An earlier run tried both once with a temporary test that is not committed,
  since the Fix step may not change test files. `check_merge` and
  `conflict_files` have unit tests.
