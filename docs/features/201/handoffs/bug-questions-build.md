# Handoff: bug-questions, Build step (feature #201)

## State

Built, but one of the 12 new tests fails and CI will stay red on it:
`the_bug_its_handoff_and_the_questions_are_saved_together`. I think the test
is wrong. Line 693 expects the stored handoff of a bug that saved nothing to
be `None`. `bugs.handoff` is `text not null default ''` (migration 0020), so
it reads `Some("")`. A fix needs the test or a migration, both outside this
step, so another Build attempt cannot turn CI green.

A second and a third Build attempt reproduced that failure and changed no
code. The third ran `question_lane.rs` again: 11 passed, 1 failed. In a
scratch clone with only that expectation changed to `Some(String::new())`,
all 12 passed.

A fourth attempt ran `question_lane.rs` again on 2026-12-30: 11 passed, and
the same one failed at line 693. It changed no code.

The owner's note asks to store the handoff and the questions in one
transaction, or nothing. `accept` in `lane.rs` already does that. The empty
string after a refused save is not a stored handoff: it is the column's
default, there since the bug was recorded.

- `lane.rs`: Reproduce, Fix, the merge of main (a Fix run), and opening and
  queueing the pull request ask `gate`. CI waits and queue polls do not.
- An accepted handoff is pushed, then bug, handoff and questions are saved in
  one transaction, then the toasts are asked for.
- Reproduce, Fix and merge runs get `answers()` as `owner-answers.md`.
- After `gate` wrote, the description of an open pull request is rebuilt.
- `store.rs`: `save` and `set_handoff` take any `PgExecutor`.
- `prompts.rs` is unchanged.

Checks of the first attempt, with `-p` for `b42-bug` and the crates that
depend on it: 1036 tests passed, the one above failed.
`cargo clippy --all-targets -- -D warnings` for the same crates and
`cargo fmt --all --check` passed. Of these, only `question_lane.rs` is
reported as rerun since: no code changed.

## Assumptions

- ASSUMPTION: the merge of main is gated, and its handoff is recorded as step
  `resolve`, the step its stored copy has, so the answers reach that copy.
- ASSUMPTION: the stored handoff ends with a line end. A text taken from the
  commits' added lines has lost it.
- ASSUMPTION: a failed toast is logged and does not fail the tick.
- ASSUMPTION: a failed rebuild of the description after `gate` wrote is logged
  and does not stop the step. It is not tried again for those answers.

## Owner answers

- Note answered for the owner (delegated, 2026-12-30): the real failure is
  line 693 of `question_lane.rs` in CI run 52737460789; "store the handoff and
  the questions in one transaction, or store nothing". The code already does
  so (see State), so the note led to no code change. It does not say whether
  the test or the column may change, so the question below is still open.

## Next

- QUESTION: Line 693 of `question_lane.rs` expects `None` for a column that
  cannot be null, so no change in this story's source files meets it. May the
  Test step change it to expect `Some("")` (my recommendation), or should
  `bugs.handoff` become nullable by a migration?
- A rerun of Reproduce force-pushes the bug branch, so an answer commit made
  before it leaves the branch. The rerun still gets the answer in its pack.
- A commit by `gate` moves the branch head past `green_sha`. The "Green proof"
  line of the description still names `green_sha`.
- The `merge` section of `playbooks/fix.md` does not tell the step the
  `QUESTION:` marker. That file is outside this story's paths.
