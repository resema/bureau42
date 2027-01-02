# Handoff: Test of story `name-check`, feature #230

## State

- New: `crates/b42-agents/tests/names.rs`. It holds the check itself and one
  test, `the_lock_in_check_names_file_and_crate_and_passes_on_the_workspace`.
  No stubs, no manifest change.
- The test runs the check on made-up trees (these parts hold today), then on
  the workspace.
- It fails today on the workspace only:
  `crates/b42-auto/src/rules.rs:113` and `:114` name `b42-agent-claude`, in
  the list of protected paths.
- `b42-auto` is not in this story's paths. Build cannot make the test pass
  inside `crates/b42-agents/tests/names.rs` without changing the test.
- The spec asks for a second test (adapter without a contract test). All
  three adapters have one today, so a separate test would pass today and the
  step would be rejected. Both checks are therefore in the one test.
- `cargo nextest run -p b42-agents --profile ci`: 19 passed, 1 failed (the new
  one). `cargo clippy -p b42-agents --all-targets -- -D warnings` passed.
- `CARGO_HOME=/tmp/cargo-home` was needed, as the set cargo home is not
  writable.

## Assumptions

- ASSUMPTION: the two lines in `rules.rs` are a real violation. The spec lets
  only adapters and `b42-agents` name an adapter, so the test has no exemption.
- ASSUMPTION: "an adapter crate" is a directory `crates/b42-agent-<name>` that
  exists. So the image name `b42-agent-rust` is not a naming.
- ASSUMPTION: both spellings count (`b42-agent-x`, `b42_agent_x`), and the
  report gives the hyphen one, as `file:line: crate`.
- ASSUMPTION: "comments too" also holds for comment lines inside a dependency
  table of a `Cargo.toml`. Other tables, such as `[features]`, are not read.
- ASSUMPTION: a contract test is an `.rs` file under the crate's `tests/` that
  calls `assert_adapter(`.

## Owner answers

Inbox item 757:

```text
Question:
May this story also change `crates/b42-auto/src/rules.rs`? The check fails on its lines 113 and 114, which protect two Claude adapter files. Proposed: write them as `crates/b42-agent-*/src/launch.rs` and `crates/b42-agent-*/src/permission.rs`. That names no crate and also protects these files of the other adapters. It changes auto mode's own rules. The other way is an exemption for `rules.rs` in the check, which departs from the spec and changes the new test.

Answer:
Owner (relayed by Claude), 2027-01-02: 'Glob it in a bug PR'. This story does NOT change rules.rs (an answer cannot add paths to a story). Bug #480 changes rules.rs and bureau42.toml's ask to crates/b42-agent-*/src/launch.rs and permission.rs; the owner approves that merge. Keep the spec and the test as they are: the test stays red on rules.rs:113-114 until #480 is on main, then it passes without a change here.
```

## Next

- QUESTION: May this story also change `crates/b42-auto/src/rules.rs`? The
  check fails on its lines 113 and 114, which protect two Claude adapter files.
  Proposed: write them as `crates/b42-agent-*/src/launch.rs` and
  `crates/b42-agent-*/src/permission.rs`. That names no crate and also protects
  these files of the other adapters. It changes auto mode's own rules. The
  other way is an exemption for `rules.rs` in the check, which departs from the
  spec and changes the new test.
- The proposed globs were not tried. `crates/b42-auto/tests/rules.rs:341` uses
  the Claude `launch.rs` path and should still match; run `b42-auto`'s tests.
- Nothing else in the workspace is reported: once those two lines are settled,
  the test should pass.
