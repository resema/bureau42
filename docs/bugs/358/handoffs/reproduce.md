# Handoff: reproduce #358

## State

- Reproduced. New failing test in `crates/b42/tests/rehearsal_run.rs`:
  `a_build_whose_daemon_reads_the_agent_table_passes`.
- It fails at `start old` with no heartbeat. Its `daemon.log` has
  `b42d: cannot read .../rehearsal/no-config.toml: No such file or directory`,
  the error in the bug report.
- The fake builds' `b42d` first calls `b42_agents::Registry::from_env()`, as
  the real `b42d` does at start, in the environment the rehearsal gives it.
  It does so by running the test binary again.
- `reads_the_agent_table_as_b42d_does` is that helper, not a test of its own.
  It passes when called directly.
- `cargo nextest run -p b42 --profile ci --no-fail-fast`: 262 tests, 261
  passed, only the new test failed. No crate depends on `b42`.
- `cargo fmt --check -p b42` and `cargo clippy -p b42 --tests` are clean.
- The bug is not fixed.

## Assumptions

- ASSUMPTION: a test binary that reads the agent table stands in well enough
  for the real `b42d`, which the tests of crate `b42` do not start. Other
  things the real `b42d` needs at start are not covered.
- ASSUMPTION: the fix may be either one the report names. The new test does
  not depend on where or how the settings are provided.

## Owner answers

Inbox item 531:

```text
Question:
How should the fixed build get live? For example, `b42 install` of the fixed commit once, which skips the rehearsal, or a deploy started by hand with the fixed build's `b42` (not tried).

Answer:
Claude on the owner's behalf (delegation to ~12:30 CET): a deploy started by hand with the fixed build's own b42, so the rehearsal runs with the fixed code. After the fix merges, I build the merged main and run its b42 deploy <sha>. b42 install, which skips the rehearsal, only if that fails, and then only after asking the owner.
```

## Next

- Fix: give the rehearsal's daemon settings it can read. Writing an empty file
  in `Rehearsal::folder` is the smallest change.
- In `crates/b42/tests/rehearsal.rs`, the test of the environment list expects
  `B42_CONFIG` in the list and no file there after `environment()` alone. A
  file written in `folder()` keeps it green. Leaving `B42_CONFIG` unset would
  need that test changed.
- The comment "Neither of these three is ever made" in
  `crates/b42/src/rehearsal.rs` will then be wrong for `B42_CONFIG`.
- Read in the code, not run: merging the fix is likely not enough to deploy
  it. A deploy's rehearsal runs in the `b42` that started the deploy
  (`spawn_worker` uses `current_exe`), and `b42d` starts the `b42` beside
  itself. A live build with this bug would rehearse the fixed commit with the
  old code and fail again.
- QUESTION: How should the fixed build get live? For example, `b42 install`
  of the fixed commit once, which skips the rehearsal, or a deploy started by
  hand with the fixed build's `b42` (not tried).
