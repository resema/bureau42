# Story decide-run of F179: Test step

## State

- New tests, all failing now:
  - `crates/b42-wire/tests/auto_run.rs`: the deciding run, the pass with the
    live ports and GitHub's files and diffs. The ports fail at `todo!()`; the
    playbook test fails because `playbooks/decide.md` is missing.
  - `crates/b42/tests/decide_rows.rs`: a deciding run has no name on the board
    and the cost pane, and two of them count as a rerun on the DB pane.
  - `crates/b42-herdr/tests/decide.rs`: the run token names no work.
- Stubs: `crates/b42-wire/src/auto.rs` (new) with `DecidingRun`, `LiveGitHub`
  and `pass`, and one `mod` line in `crates/b42-wire/src/lib.rs`.
- The stuck look and the feature report already cope with such a run. They are
  checked inside the failing board test. So are the usage guard (by the refused
  run) and the follow pane (in the herdr test).
- Not tested: the 10 s task in `b42d` and the daemon's feed. Both are in the
  `b42d` binary, and no test path of this story reaches them. The feed reads a
  run without a reference today, and prints nothing in its place.

## Assumptions

- ASSUMPTION: every reader names a deciding run. The board's reference, the
  cost pane's task and herdr's reference are not empty. The wording is free.
- ASSUMPTION: two deciding runs on one day are no rerun.
- ASSUMPTION: every context file that holds the item, the diff or a migration
  says `material to judge`. The prompt is the text of `playbooks/decide.md` and
  names every field of the proposal.
- ASSUMPTION: the `decide` playbook has a `prompt` section and no handoff, and
  `playbooks/README.md` lists it.
- ASSUMPTION: the 90 s are the `timeout` that `DecidingRun::from_env` sets.
- ASSUMPTION: GitHub is read through `gh api` only, by the paths of pulls,
  pull files, compare, contents or git blobs.
- ASSUMPTION: a cut list or an omitted patch gives `Ok` with `complete` false,
  not an error. A head that moves during a read may also give an error.
- ASSUMPTION: a question of an `undo/` or `keep/` branch gets an `auto_left`
  row. Whether its run starts is free.
- ASSUMPTION: `self_repo` decides `own_repository` and where `compare` reads.

## Owner answers

none

## Next

- `b42-auto` is not in the story paths, and `pass` reads no pull request for an
  open question. So do the `undo/` and `keep/` check in `b42-wire`, in
  `auto::pass` or in the deciding run.
- A generic `impl Decider` over any runtime cannot be shown to be `Send`, as
  `run_step` is generic. The stub's generic impl may be replaced by one for
  `DecidingRun<DockerCli, Keychain>` and one for
  `DecidingRun<FakeRuntime, FakeToken>`. The tests use only those types.
- `b42d` still has to call `b42_wire::auto::pass` every 10 s, in a task of its
  own, with a running build from `b42_store::heartbeat::running_sha`.
- The restricted-run handoff asks: pass the default branch as `base_branch`,
  no `merge_branch`, and read the proposal only through `proposal()`.
