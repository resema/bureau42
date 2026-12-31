# Test handoff: story plan-bugs of feature 188

## State

- New tests: `crates/b42-board/tests/plan_bugs.rs`, seven tests, all named
  `plan_bugs_*`. All seven fail now because the list `bugs`, the selected bug
  and `plan_view.bug_id` do not exist.
- Stubs with `todo!()` bodies, to be replaced by Build:
  - `crates/b42-board/src/plan.rs`: `Shared::selected_bug` and
    `Shared::select_bug`, as default methods.
  - `crates/b42-board/src/db.rs`: `load_selected_bug` and `save_selected_bug`.
- Ran `-p b42-board`, `-p b42` and `-p b42-acceptance`. Only the seven new
  tests fail. The acceptance tests need `cargo build --workspace` first; after
  it all tests of `b42` and `b42-acceptance` pass.
- No test reads `docs/design/look-test.md` or `plan-tab.png`. The existing
  look test covers the image and passes today.

## Assumptions

- ASSUMPTION: "the chosen one marked" means the bug put first (`bug_first`),
  not the selected bug. The mark may be a glyph or a style: the test only asks
  that the row of the chosen bug looks different, and the others do not.
- ASSUMPTION: each bug is one line with `#<issue>` (`demo#7` is fine), the
  title and the state as stored (`recorded`, `red`, `exception` and so on).
- ASSUMPTION: the list has a heading line that starts with `bugs`, below the
  milestone rows. It is not cut into the roadmap columns, so a title of five
  letters or more shows next to its state at 80 columns.
- ASSUMPTION: a dropped bug is stored as `Bug::dropped` in `b42-bug` reads it.
  An exception that is not dropped stays listed.
- ASSUMPTION: `j` from the last feature reaches the first bug of the list, and
  `k` from the first bug returns to the feature. A short pane scrolls to the
  selected bug.
- ASSUMPTION: while a bug is selected no feature is, so `K`, `J`, `p` and `m`
  do nothing.
- ASSUMPTION: the demo data has at least two sample bugs.
- ASSUMPTION: the names of the four stubbed functions.

## Owner answers

none

## Next

- Migration: the next free number is 0055 on this branch. Add the nullable
  `plan_view.bug_id`. Make it `on delete set null` like `feature_id`, or
  `b42 demo reset` fails when it deletes a selected bug (no test checks this).
- `save_selected_bug` must clear `feature_id`, and `save_selected` must clear
  `bug_id`.
- The default bodies of the two new `Shared` methods must not panic once the
  pane calls them: the fakes in `roadmap_pane.rs` and `plan_keys.rs` do not
  override them. Return `Ok(None)` and `Ok(())`.
- `PlanSelection` in `crates/b42/src/main.rs` must override both methods with
  the `db` functions. No test can see this wiring, and without it the real
  panes share no selected bug.
- `PlanApp::sync` must also take the other pane's change of the selected bug,
  and a change back to the same feature as before the bug.
- The demo data changes the look test's Plan tab. Update `plan-tab.png`, the
  ratchet if needed, and say in `docs/design/look-test.md` that the approved
  drawing has no list `bugs`.
