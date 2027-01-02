# Bug #480: reproduce

## State

- Added one test to `crates/b42-auto/tests/rules.rs`:
  `f179_the_launch_and_permission_files_of_every_adapter_are_protected`.
- It asks whether a change to `src/launch.rs` or `src/permission.rs` of the
  adapters `claude`, `codex`, `kimi` and a not yet existing `new` is held by
  `Rule::ProtectedFile`.
- It fails now: both paths of `codex`, `kimi` and `new` are not held.
- Ran `b42-auto` and the crates that depend on it: 1706 tests, 1705 passed,
  only the new test failed. `cargo fmt -p b42-auto --check` is clean.
- The tests ran with `CARGO_HOME=/tmp/cargo-home`, because the default cargo
  home was not writable in this run.
- The bug is not fixed.

## Assumptions

- ASSUMPTION: one test over the rules is enough for `bureau42.toml` too,
  because `f179_the_rule_lists_differ_from_ask_only_as_intended` fails when
  only one of the two lists is globbed.
- ASSUMPTION: a path the globs name is to be protected even when the file
  does not exist yet (Codex and Kimi have no `src/permission.rs` today).

## Owner answers

- Owner, 2027-01-02, relayed by Claude in the issue: "Glob it in a bug PR".

## Next

- Fix: in `crates/b42-auto/src/rules.rs` (`PROTECTED_FILES`) and in `ask` of
  `bureau42.toml`, replace the two `b42-agent-claude` entries by
  `crates/b42-agent-*/src/launch.rs` and
  `crates/b42-agent-*/src/permission.rs`.
- `sys62_the_repositorys_own_policy_parses_and_every_glob_matches` in
  `crates/b42-bug/tests/repo_policy.rs` wants every glob of `ask` to match a
  file; both new globs match files of today.
- Both changed files are protected paths: the merge waits for the owner.
- F230's name-check, named in the issue, was not run here.
