# Handoff: question-items, Build step (feature #201)

## State

Built. No lane calls `record` yet, so no question item is raised in use.
The code was already on the branch when this attempt started (an earlier
attempt ran longer than 1200 s); this attempt checked it and changed only
this handoff.

- Migration `0045_questions.sql`: table `questions`.
- `b42-bug/src/question.rs`: `parse` and `record`. `b42-inbox` is now a normal
  dependency of `b42-bug`.
- The Inbox store refuses `answer` on a `question` item without a note.
- `refs::of_item` names a question item by the work that asked.
- `toast` is on `Inbox` and `FeatureInbox`, does nothing by default, and is
  implemented in `DbInbox`.

Checks in this attempt:

- `cargo clippy --all-targets -- -D warnings` passes. The lint the earlier
  handoff reported in the test file was fixed by hand, as the last commit says.
- `cargo fmt --all --check` passes.
- Tests of `b42-bug`, `b42-inbox`, `b42-store`, `b42-feature` and `b42-wire`:
  567 passed, 1 skipped.
- Full workspace run: not finished when this was written; no failure printed
  up to then. CI has to give the full result.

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

- The body says the answers are written into the handoff and the work waits.
  That is true only once the gate and the lanes of the later stories exist.
- A lane calls `record` in the transaction that saves its result, then `toast`
  for each returned id.
- No test covers the `DbInbox` toast or the `FeatureInbox` default.
- The board's note hint still says `needed for send back`
  (`crates/b42-board/src/inbox_render.rs`), outside this story's paths.
- The `b42-acceptance` `f141` tests run for minutes. ASSUMPTION: they are why
  a step that runs the whole workspace can pass 1200 s.
