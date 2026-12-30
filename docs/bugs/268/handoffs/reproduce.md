# Bug #268: reproduce handoff

## State

One test shows the bug and fails on the current code. No product code is
changed.

- `crates/b42-bug/tests/bug268.rs`,
  `bug268_the_test_step_may_add_the_minimal_manifest_of_a_new_crate`: a Test
  commit adds `Cargo.toml`, a `todo!()` stub in `src/lib.rs` and a test of a
  new crate. `check_story_test_commit` rejects it with
  "crates/b42-auto/Cargo.toml is not a `.rs` file."

Only this test was run, not the whole test command.

## Assumptions

- ASSUMPTION: the Test step adds the manifest itself. The other way the issue
  names (the lane adds it before Test) is not covered; if it is chosen, this
  test has to be replaced.
- ASSUMPTION: "the workspace keys" are `version`, `edition`, `license` and
  `publish`, each with `.workspace = true`, next to `name`, as in the other
  crates.
- ASSUMPTION: the new crate also needs a stub target (`src/lib.rs`), because
  Cargo refuses a package without any target.
- ASSUMPTION: the shift-left cut check is only needed if the Test step still
  cannot create a crate, so no test asks for it.

## Owner answers

none

## Next

- QUESTION: Who adds the manifest of a new crate: the Test step (assumed by
  the test) or the lane before Test? It touches your rule that only Build
  writes non-test code.
- QUESTION: The issue asks for a manifest without dependencies. Such a test
  cannot use `b42_testdb` or any other crate. May the Test step add
  `[dev-dependencies]` or `[dependencies]` with `.workspace = true`?
- The fix has to keep refusing other manifest edits. The unit test
  `sys68_stubs_need_the_key_and_only_add_lines_of_rust` expects "not a `.rs`
  file" for a `serde = 1` line in an existing `Cargo.toml`.
- `CommitInfo` does not say whether a file is new. The fix needs a way to tell
  a new manifest from added lines in an existing one.
- A new crate also changes `Cargo.lock`. Check that the red proof on CI runs
  with a lock file the Test commit did not update (not checked here).
- `crates/b42-bug/src/policy.rs` and `**/Cargo.toml` are protected paths, so
  the merge asks the owner.
- The branch `story/179/switch` (commit de46dda) was not looked at.
