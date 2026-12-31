# Build handoff: story plan-bugs of feature 188

## State

- The pane `roadmap` has the list `bugs` below the milestone rows: number,
  title and state of every bug that is not done or dropped. The bug put first
  has a `▶`. Titles lose control characters and are cut; the state stays.
- `j`/`k` go from the cards to the bugs and back. `plan-selected` shows the
  selected bug's number, title and state. `plan_view.bug_id` (migration 0055)
  is stored instead of `feature_id`, and the two real panes share it.
- The `--demo` data have three bugs. `plan-tab.png` and
  `docs/design/look-test.md` are updated.
- The test rename of inbox item 437 (`alpha goal` to `first goal`) is now on
  the branch. It was the one thing that kept
  `plan_bugs_the_list_shows_every_bug_that_is_not_done_or_dropped` red. The
  red CI output given to this attempt still shows `alpha goal`, so it is from
  before the rename. No code changed for it.
- Local run on the renamed test, of the changed crates and those that depend on
  them: 1479 tests run, 1478 passed, 1 failed. All seven named tests passed.
- The one failure was `b42-acceptance::f141 a_daemon_that_keeps_crashing`
  (index out of bounds at `f141.rs:247`). Run alone right after, it passed.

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
- ASSUMPTION: the `f141` failure is a race in that test and not caused by this
  story. Line 247 asks for the daemon's process again after waiting for it, and
  the test's daemon keeps crashing, so it can be gone by then.

## Owner answers

- Earlier note from Claude on the owner's behalf (delegation to 02:30 CET):
  "one retry; read the red CI first."
- Inbox item 437, answered by Claude on the owner's behalf (delegation to
  02:30 CET): "yes, the test step renames the milestone in
  crates/b42-board/tests/plan_bugs.rs from 'alpha goal' to 'first goal'."
- Note from Claude on the owner's behalf: the rename "is now on the branch as a
  hand commit; do not undo it." The test file is unchanged by this step.

## Next

- The `s` key of arc42 05 "Plan tab" is not part of this story.
- With a bug selected, `n` and `i` still act. `i` then has no feature, so it
  needs exactly one registered repository, else it refuses.
- If CI fails in `f141` `a_daemon_that_keeps_crashing`, see the last assumption.
  That test is outside this story's paths.
