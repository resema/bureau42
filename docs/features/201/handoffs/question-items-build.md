# Handoff: question-items, Build step (feature #201)

## State

Built. No lane calls `record` yet, so no question item is raised in use.

- Migration `0045_questions.sql`: table `questions`.
- `b42-bug/src/question.rs`: `parse` and `record`. `b42-inbox` is now a normal
  dependency of `b42-bug`; `Cargo.lock` did not change.
- The Inbox store refuses `answer` on a `question` item without a note. The
  refusal texts of the CLI and the panes did not say `send back` and are
  unchanged.
- `refs::of_item` names a question item by the work that asked.
- `toast` is on `Inbox` and `FeatureInbox`, does nothing by default, and is
  implemented in `DbInbox`.

Checks:

- **CI will fail at clippy.** `cargo clippy --all-targets -- -D warnings`
  reports `type_complexity` at `crates/b42-bug/tests/question.rs:352`. The Test
  step wrote that file, so I did not change it. The fix is a `type` alias for
  the row, as the test at line 227 has, or an `allow`. With only that lint
  allowed, clippy passes on the workspace.
- `cargo fmt --all --check` passes.
- Full test run: 1173 passed, 2 failed, 1 skipped. Both failures pass when
  rerun by name:
  `b42::observer_supervise scenario_a_waiting_question_raises_no_second_item`
  and `b42-acceptance::f141 the_observer_shows_that_it_is_alive`. Both depend
  on timing; I take load or clock jumps to be the cause, which I did not prove.

## Assumptions

- ASSUMPTION: a question item carries `repo_id`, so `b42 demo reset` removes it.
  Its row in `questions` goes with its item, bug or feature (cascade).
- ASSUMPTION: the title is the question, cut after 200 characters. The body has
  it whole and first, so a body over the size limit still holds it.
- ASSUMPTION: a heading of level 3 or deeper ends a question but not `## Next`.
- ASSUMPTION: `1)` and `+` do not start a list item; the marker rules name only
  `-`, `*` and `1.`.
- ASSUMPTION: `questions.seq` starts at 1.
- ASSUMPTION: `answer` is refused without a note on any open `question` item
  that offers it, also one added by hand with more options.

## Owner answers

none

## Next

- Fix the clippy error above before this story can pass CI.
- The body says the answers are written into the handoff and the work waits.
  That is true only once the gate and the lanes of the later stories exist.
- A lane calls `record` in the transaction that saves its result, then `toast`
  for each returned id.
- No test covers the `DbInbox` toast or the `FeatureInbox` default.
- The board's note hint still says `needed for send back`
  (`crates/b42-board/src/inbox_render.rs`), outside this story's paths.
