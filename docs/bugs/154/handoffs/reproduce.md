# Reproduce #154: `gh` and `git` calls have no time limit

## State

- Added three failing tests. No product code changed.
  - `crates/b42-gh/tests/limit.rs`: a fake `gh` starts a child `sleep` and
    waits. `bug154_a_hung_gh_call_is_killed_with_its_children` (`output`) and
    `bug154_a_hung_blocking_gh_call_is_killed_with_its_children`
    (`output_blocking`).
  - `crates/b42-runner/tests/limit.rs`: a fake `git` on `PATH` makes part of a
    clone and hangs.
    `bug154_a_hung_clone_is_killed_and_leaves_no_half_made_clone`
    (`workspace::prepare`).
- Each expects: an error within 20 s that holds the command and the word
  `limit`; the script and its child gone. The clone test also expects a
  missing or empty destination.
- All three fail because the call does not return. The tests then kill the
  fake processes themselves.
- Full run (`cargo nextest run --workspace --profile ci`, after
  `b42-postgres`): 973 tests, 970 passed, these 3 failed, 1 skipped.
- `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` are
  clean.
- The rejected attempt called `Gh::with_limit`, which does not exist, so the
  test did not compile. These tests use only the API of today.

## Assumptions

- ASSUMPTION: the fix lets the environment override the limits, in seconds:
  `B42_GH_TIMEOUT_S` for `gh`, `B42_GIT_TIMEOUT_S` for `git` (named like
  `B42_STEP_TIMEOUT_S`). The tests set 2. The issue names no such setting.
- ASSUMPTION: the error for a killed call contains the word `limit`. For `gh`
  it also contains the arguments (`api repos/o/r`), for the clone `clone`.
- ASSUMPTION: the clone test stands for fetch and push; they have no test of
  their own.
- ASSUMPTION: `ps` and `kill` exist where the tests run.

## Owner answers

none

## Next

- The fix must read the two variables when it makes a call, from the process
  environment. Without that the tests stay red. To use another mechanism, the
  tests have to change with it.
- To kill the child of the script, killing only the started process is not
  enough; a process group does it.
- Not covered by a test: `workspace::git` (used for push), `fetch_merge_head`,
  and the retry of a killed write (the issue says not to repeat it).
- `crates/b42-runner/src/workspace.rs` is a protected path in `bureau42.toml`,
  so the fix will need the owner's word to merge.
