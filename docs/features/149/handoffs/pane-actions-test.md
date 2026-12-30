# Handoff: Test of story `pane-actions` (#149)

## State

- 21 tests in `crates/b42-board/tests/plan_keys.rs`. All fail on the stubs'
  `todo!()`.
- Stubs, in `crates/b42-board/src/plan.rs` only: the trait `Writer`,
  `PlanApp::with_writer` and `idea_repo(pool, feature)`.
- The demos `release`, `regroup` and `park` run the keys against Postgres with
  a test writer that calls `roadmap` and `milestone`.
- No test reaches `main.rs`: its writer and `b42 plan --demo` are untested.

## Assumptions

- ASSUMPTION: `Writer` has one method per function a command calls. `m` calls
  `add`, `move_to` or `remove` according to the feature's milestone.
- ASSUMPTION: the writer resolves the repository of `i`, through
  `idea_repo`: the feature's `owner/name`, else the only registered one.
- ASSUMPTION: the actions read as in the drawing: `K earlier`, `J later in the
  order`, `p park: put it in later`, `p release: put it in next`, `m move to
  M<n>` or `m move to no milestone`, `n new milestone`, `i new idea`. Each is
  on one line at 105 columns. Dim is the colour of the hint line.
- ASSUMPTION: the prompts of `n` contain `name`, then `demo sentence`. Prompt,
  typed text and refusal show in the pane where the key was pressed (both
  renderers draw them).
- ASSUMPTION: a submitted prompt ends, also when the writer refuses.
- ASSUMPTION: `K` on the first and `J` on the last of `next` are not tested.
  The drawing dims them; the story speaks of the column only.

## Owner answers

none

## Next

- `map_key` turns `J`/`K` into page keys unless they are pane letters, so
  `letters` needs `KJpmni` besides `hl`.
- `SelectedPane` must forward `editing`.
- A refresh (`set_data`) clears the message but must keep an open prompt.
- Not tested, but wanted: after a write, `Pane::sync` returns `true`, so the
  pane reloads at once. Else a second `m` within 2 s acts on stale data.
- The writer in `main.rs` calls `roadmap::*`, `milestone::*` and, for `i`,
  `b42::feature::new_idea` with the repository from `idea_repo`.
