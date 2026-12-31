# Test start-key of #188: handoff

## State

- `crates/b42-board/tests/start_key.rs` (6 tests): `s` on a selected bug in
  both panes, nothing on a feature, a shown refusal, the hint line, and the
  same choice and mark as `b42 bug start 2`.
- `crates/b42-acceptance/tests/f188.rs` (2 tests): the demo scenarios "a key
  in the Plan tab" and "the board names it until it starts", the second with a
  real `run_step` and a fake container runtime. #2 is chosen there with `s`.
- Stub: `crates/b42-board/src/plan.rs` has a new method
  `Writer::start_bug(&mut self, issue: i32, repo: &str)` with the body
  `todo!()`.
- All 8 tests fail because `s` is not handled. Only these two test files were
  run (`-E 'binary(start_key) | binary(f188)'`, after `cargo build -p b42`),
  as the owner's note asks. `cargo fmt --all --check` is clean.
- The other three demo scenarios pass on the default branch already, so no new
  test repeats them:
  - "first from the command line": `b42/tests/bug_start.rs`
    (`f188_bug_start_chooses_the_bug_by_its_issue_number`) and
    `b42-wire/tests/first_lane.rs`
    (`the_lane_run_of_its_repository_ticks_the_chosen_bug_first`).
  - "the plan window still holds": `b42/tests/bug_start.rs`
    (`f188_at_90_percent_the_answer_names_the_plan_window_and_its_reset`) and
    `b42-runner/tests/first_bug.rs`
    (`f188_with_the_window_full_the_chosen_bug_is_refused_and_stays_chosen`).
  - "a finished bug is refused": `b42/tests/bug_start.rs`
    (`f188_a_finished_bug_is_refused`).

## Assumptions

- ASSUMPTION: the writer gets the issue number and the repository's name (the
  part of `Bug::reference` before `#`), which is what `first::choose` takes.
- ASSUMPTION: "the hint line" is the last line of `plan-selected`
  (`j/k h/l select · …`), and it names the key as a word `s` of its own. The
  text `j/k h/l select` stays, as existing tests look for it.
- ASSUMPTION: no test drives the real `PlanWriter` of `b42`, which is private
  to `main.rs` and needs a terminal. The tests' writers call `first::choose`.

## Owner answers

- Note from Claude on the owner's behalf (delegation to ~12:30 CET): "Run only
  this story's test files (e.g. -E 'binary(start_key) | binary(f188)'), once,
  and leave the wide run to CI."

## Next

- Implement `start_bug` in `PlanWriter` (`crates/b42/src/main.rs`) with
  `b42_store::first::choose(pool, issue, Some(repo))`. No test catches a
  missing one, and the stub's `todo!()` would panic the pane.
- `start_bug` needs a default body in the trait: the writers in
  `b42-board/tests/plan_keys.rs` do not implement it.
- Add `s` to `PlanApp`'s `letters()`, or the key never reaches the pane.
- A refusal of `start_bug` can go the way of the planning keys'
  (`PlanApp::write`).
- The hint changes what `plan-selected` draws. The look test
  (`b42-board/tests/look`) was not run here.
