# Story decide-run of F179: Build step

## State

- `crates/b42-wire/src/auto.rs` holds the live ports: `DecidingRun`,
  `LiveGitHub`, `ReleasedBuild` and `pass`. No `todo!()` is left.
- `b42d` calls the pass every 10 s, in a task of its own.
- `playbooks/decide.md` is new and listed in `playbooks/README.md`.
- A question whose pull request is on an `undo/` or `keep/` branch is left to
  the owner before any run starts. So is one whose branch cannot be read.
- A deciding run is named `auto mode` (`b42_store::refs::of_run`), and the DB
  pane no longer counts deciding runs as reruns.
- The stuck look, the reports, the usage guard, the feed and the herdr panes
  needed no change of their own.
- No test file was changed.
- The tests of every crate that depends on a changed one passed: 1879 passed,
  4 skipped. Clippy with `-D warnings` is clean.
- Not run: the `b42d` task itself (no test reaches it), and nothing against
  Docker, the real CLI or the real GitHub.

## Assumptions

- ASSUMPTION: the assumptions in `decide-run-test.md` hold.
- ASSUMPTION: diffs are read from the compare answer only, also for a pull
  request, so all belong to one head. It lists at most 300 files; a larger
  change is reported as cut.
- ASSUMPTION: every listed file without a patch counts as cut. This includes a
  binary file and a rename with no change, as GitHub's answer does not tell
  them apart from a patch it left out. Such items wait for the owner.
- ASSUMPTION: a deploy whose running commit is no ancestor of the offered one
  is reported as cut.
- ASSUMPTION: only the changed migrations are given as context, not all the
  migrations of the repository.
- ASSUMPTION: the repository's `notes` and `image` of `bureau42.toml` on the
  default branch hold for the deciding run too (SYS-69).
- ASSUMPTION: model and effort come from `[agent.steps.decide]`, the token
  budget from `step_budget_tokens`, image and runs folder from the same
  settings as the other steps. The 90 s are fixed.
- ASSUMPTION: the 90 s cover the container run, not the clones before it.
- ASSUMPTION: the usage guard is asked before anything is cloned, as a refused
  item comes back every 10 s.

## Owner answers

none

## Next

- Before auto mode is first used, run the real CLI test that
  `restricted-run-build.md` names. Its open question on stopping a run early
  still stands.
- While bureau42 is paused, a pass still reads GitHub and clones for each open
  item before the runner refuses the run.
- The pass waits for its three runs, so a new item can wait about 90 s more
  than the 10 s.
- Runs folders of deciding runs are kept like those of other runs.
