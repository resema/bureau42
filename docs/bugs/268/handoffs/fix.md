# Bug #268: fix handoff

## State

The Test step of a story may now add the manifest of a new crate.

- `crates/b42-bug/src/policy.rs`: `check_story_test_commit` accepts
  `crates/<name>/Cargo.toml` when the added lines are the whole minimal
  manifest: `[package]`, `name = "<name>"` and any of `version`, `edition`,
  `license`, `publish` with `.workspace = true`. Dependencies, other tables,
  comments, removed lines and `never` paths are still refused.
- A unit test there covers what is refused.
- `playbooks/test.md` tells the Test step to add the manifest and a stub
  target, and to name the manifest in `## State` (the lane rejects the commit
  otherwise).
- `docs/requirements/system.md`: SYS-68 has the exception, marked
  `ASSUMPTION`.
- The whole test command passed (1279 passed, 3 skipped). After a last
  wording change in `playbooks/test.md`, the tests of `b42-bug` and
  `b42-feature` passed again (416). Clippy and the format check passed.

Not done: the shift-left check in the Cut step.

## Assumptions

- ASSUMPTION: the Test step adds the manifest itself; the lane does not.
- ASSUMPTION: "the workspace keys" are `version`, `edition`, `license` and
  `publish`. None of them is required, only `name`.
- ASSUMPTION: the package name equals the folder name.
- ASSUMPTION: a crate is a folder `crates/<name>/`. Other layouts get no
  exception.
- ASSUMPTION: the check reads added lines only. A commit cannot pass an
  existing member's manifest off as new, because a second `[package]` does not
  load and CI fails.
- ASSUMPTION: the Cut check is not needed where `stubs` is set, now that Test
  can create a crate.

## Owner answers

none

## Next

- QUESTION: Is it right that the Test step writes a new crate's manifest,
  although only Build writes non-test code? The fix assumes yes; merging it
  accepts that.
- QUESTION: A new crate's tests cannot use `b42_testdb` or any other
  dependency, because the manifest may have none. Should the Test step also be
  allowed `[dev-dependencies]` with `.workspace = true`? Not allowed now.
- Story 179/switch may need such a dependency; its tests and the branch
  `story/179/switch` (commit de46dda) were not looked at.
- The manifest counts as a stub file, so the Build prompt lists it among the
  files Build may change.
- `Cargo.lock` changes with a new crate. CI does not run `--locked`, so it
  passes, but a story whose paths lack `Cargo.lock` cannot commit it.
- `policy.rs` and `playbooks/**` are protected paths, so the merge asks the
  owner.
