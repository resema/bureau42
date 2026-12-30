# Fix #232: the Codex API key in the run's home and shell

## State

- `CodexAgent::launch` gives every headless run a `.codex/config.toml` with
  `[features] shell_snapshot = false` and
  `[shell_environment_policy] exclude = ["CODEX_API_KEY"]`
  (`config_file` in `crates/b42-agent-codex/src/launch.rs`).
- **CI stays red on `b42-agent-codex::codex argv_golden`.** It asserts
  `l.files.is_empty()` (`tests/codex.rs:44`) for a headless launch, while
  `bug232.rs` requires the config in `launch.files` of a headless launch.
  The two launches differ only in prompt, model and effort. Passing both would
  need a launch that depends on those, which would be gaming the tests. The
  step forbids changing test files.
- After the failed CI run the code was checked again and not changed. The
  tests of `b42-agent-codex` and its dependents (`b42-agents`, `b42`,
  `b42-wire`, `b42d`, `b42-acceptance`) ran: 284 tests, 283 passed, only
  `argv_golden` failed. Both tests in `bug232.rs` pass.
- `cargo fmt --all --check` and clippy on `b42-agent-codex` are clean.
- The CI output given to this step shows only the database log and cleanup,
  so it does not name the failed test. `argv_golden` is the one failure seen
  here.
- The argv itself is unchanged.
- No Codex CLI ran. That the settings stop the snapshot and hide the key in
  `codex exec` is not verified.
- The contract test in `crates/b42-agent/src/contract.rs` (item 2 of the
  report) is not written. That suite only reads `Launch`; it cannot show what
  a run leaves in its home or what a command sees.
- Claude and the fake CLI are unchanged and not tested.
- `/proc/<pid>/environ` is not closed.

## Assumptions

- ASSUMPTION: `codex exec` 0.180.0 honors both settings from
  `.codex/config.toml` in `HOME`, as the spike saw for interactive mode.
- ASSUMPTION: a `.codex/config.toml` in the repository under `/work` does not
  override these two settings. Not tried.

## Owner answers

none

## Next

- Running the fix step again will not turn CI green. The assertion in
  `argv_golden` has to change first. The likely replacement for line 44 is
  `assert!(l.dirs.is_empty());` plus a check that the only file is
  `.codex/config.toml`.
- Before a step is routed to Codex, do one real `codex exec` run: check that
  no file in the run's home holds the key and that a command does not see it.
- Interactive mode does not exist in the adapter yet. When it is added, its
  launch must include `config_file()` too.
- QUESTION: May the assertion `l.files.is_empty()` in `argv_golden`
  (`crates/b42-agent-codex/tests/codex.rs:44`) be changed to allow the config
  file? Until then CI is red.
- QUESTION: Claude's commands seem to see `CLAUDE_CODE_OAUTH_TOKEN` (see
  `reproduce.md`). Must the fix of #232 close this too, or is it a bug of its
  own?
- QUESTION: Must `/proc/<pid>/environ` of the agent process be closed too, for
  example by passing the key in a file that is read once?
- QUESTION: The contract test of item 2 needs a run of a real or fake CLI.
  Should it be built under #232 or with #230?
