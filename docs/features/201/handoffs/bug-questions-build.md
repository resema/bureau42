# Handoff: bug-questions, Build step (feature #201)

## State

Built. All 12 `question_lane.rs` tests pass. Commit `265a872` changed the one
wrong assertion: a bug whose handoff was not saved reads `Some("")`, the
column's default, not `None`. This attempt changed no code.

- `lane.rs`: Reproduce, Fix, the merge of main (a Fix run), and opening and
  queueing the pull request ask `gate`. CI waits and queue polls do not.
- An accepted handoff is pushed, then bug, handoff and questions are saved in
  one transaction, then the toasts are asked for.
- Reproduce, Fix and merge runs get `answers()` as `owner-answers.md`.
- After `gate` wrote, the description of an open pull request is rebuilt.
- `store.rs`: `save` and `set_handoff` take any `PgExecutor`.
- `prompts.rs` is unchanged.

Checks of this attempt:

- `cargo nextest run --profile ci` for `b42-bug` and the crates that depend on
  it: 1037 tests run, 1037 passed.
- `cargo fmt --all --check` passed.
- `cargo clippy -p b42-bug --all-targets -- -D warnings` passed.

## Assumptions

- ASSUMPTION: the merge of main is gated, and its handoff is recorded as step
  `resolve`, the step its stored copy has, so the answers reach that copy.
- ASSUMPTION: the stored handoff ends with a line end. A text taken from the
  commits' added lines has lost it.
- ASSUMPTION: a failed toast is logged and does not fail the tick.
- ASSUMPTION: a failed rebuild of the description after `gate` wrote is logged
  and does not stop the step. It is not tried again for those answers.

## Owner answers

- Note answered for the owner (delegated, 2026-12-30): "The test was wrong,
  not the code". "Keep 265a872; do not change the lane code for this test."
  Both are followed. This settles the earlier question about line 693 of
  `question_lane.rs`; no migration is needed.

## Next

- A rerun of Reproduce force-pushes the bug branch, so an answer commit made
  before it leaves the branch. The rerun still gets the answer in its pack.
- A commit by `gate` moves the branch head past `green_sha`. The "Green proof"
  line of the description still names `green_sha`.
- The `merge` section of `playbooks/fix.md` does not tell the step the
  `QUESTION:` marker. That file is outside this story's paths.
