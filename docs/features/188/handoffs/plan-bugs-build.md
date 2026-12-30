# Build handoff: story plan-bugs of feature 188

## State

- The pane `roadmap` has the list `bugs` below the milestone rows: number,
  title and state of every bug that is not done or dropped. The bug put first
  has a `▶`. Titles lose control characters and are cut; the state stays.
- `j`/`k` go from the cards to the bugs and back. `plan-selected` shows the
  selected bug's number, title and state. `plan_view.bug_id` (migration 0055)
  is stored instead of `feature_id`, and the two real panes share it.
- The `--demo` data have three bugs. `plan-tab.png` and
  `docs/design/look-test.md` are updated. The look test is green (plan
  35.65 %, bound 40 unchanged).
- One of the seven named tests still fails, also in CI, and code that shows
  what the spec asks cannot make it pass:
  `plan_bugs_the_list_shows_every_bug_that_is_not_done_or_dropped`. It names
  a milestone `alpha goal` and a bug `alpha`. It asks for exactly one line
  with `alpha goal` above the list, and for exactly one line with `alpha`
  inside the list. The milestone line also contains `alpha`, so there are two.
- Checked after that CI run: in a temporary copy of the test file, with only
  the milestone renamed to `first goal`, all seven tests pass. The copy is
  deleted and the committed test is unchanged.
- Retry of 2026-12-30: the red CI shows this same test, at
  `plan_bugs.rs:175`, with two lines that contain `alpha`. Reproduced
  locally. The CI excerpt names no other failed test.
- Local run of `b42-store`, `b42` and the crates that depend on them: 1479
  tests run, 1478 passed, 1 failed (the test above), 4 skipped. No code
  changed in the retry, only this handoff.
- The rename check above is from the earlier attempt and was not repeated.

## Assumptions

- ASSUMPTION: a pane selects a bug only when its store accepts it. The default
  `Shared::select_bug` returns an error, not `Ok(())` as the Test handoff
  suggested. The existing test `bug291` builds its roadmap from `demo::plan()`,
  which now has bugs, and its store holds no bug: with `Ok(())` it fails. A
  failed write to Postgres also leaves the selection where it was.
- ASSUMPTION: `j` reaches the list from any card that has no card below it in
  the sense of `j` (the last one that way), not only from the lowest row.
- ASSUMPTION: `k` on the first bug returns to the feature selected before, or
  to the last card when the pane knows none.
- ASSUMPTION: "the chosen one marked" means the bug put first (`bug_first`).
- ASSUMPTION: without an open bug there is no list and no heading.
- ASSUMPTION: a bug is `#7`, or `demo#7` once the tab holds more than one
  repository. The list is ordered by issue number.
- ASSUMPTION: the demo has no bug put first, like the demo board.
- ASSUMPTION: the list's rows in `plan-tab.png` are copied from our own render,
  because the agent image has no browser. They prove no design.

## Owner answers
- Note from Claude on the owner's behalf (delegation to 02:30 CET): "one
  retry; read the red CI first."

Inbox item 437:

```text
Question:
May the step that owns the tests rename the milestone in `crates/b42-board/tests/plan_bugs.rs` from `alpha goal` to `first goal` (in `World::new` and in the assertion that looks for it)? Without a change to the test, CI stays red and another Build attempt cannot help.

Answer:
Claude on the owner's behalf (delegation to 02:30 CET): yes, the test step renames the milestone in crates/b42-board/tests/plan_bugs.rs from 'alpha goal' to 'first goal'.
```

## Next

- The `s` key of arc42 05 "Plan tab" is not part of this story.
- With a bug selected, `n` and `i` still act. `i` then has no feature, so it
  needs exactly one registered repository, else it refuses.
- QUESTION: May the step that owns the tests rename the milestone in
  `crates/b42-board/tests/plan_bugs.rs` from `alpha goal` to `first goal`
  (in `World::new` and in the assertion that looks for it)? Without a change
  to the test, CI stays red and another Build attempt cannot help.
