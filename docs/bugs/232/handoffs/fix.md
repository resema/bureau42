# Fix #232: the Codex API key in the run's home and shell

## State

- `CodexAgent::launch` gives every headless run a `.codex/config.toml` with
  `[features] shell_snapshot = false` and
  `[shell_environment_policy] exclude = ["CODEX_API_KEY"]`
  (`config_file` in `crates/b42-agent-codex/src/launch.rs`).
- `argv_golden` in `crates/b42-agent-codex/tests/codex.rs` now expects that
  config as the only file. It was changed in commit `63ba53a` with the owner's
  go-ahead, not by the fix step, which changed no test file.
- The tests of `b42-agent-codex` and its dependents (`b42-agents`, `b42`,
  `b42-wire`, `b42d`, `b42-acceptance`) ran: 284 tests, 284 passed, none
  skipped. Both tests in `bug232.rs` and `argv_golden` pass.
- `cargo fmt --all --check` and clippy on `b42-agent-codex` are clean.
- The CI output given to this step shows only the database log and cleanup,
  so it does not name a failed test.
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

- Go-ahead of 2026-12-30 (Inbox 326) to change the assertion in `argv_golden`,
  as recorded in the message of commit `63ba53a`.

## Next

- Before a step is routed to Codex, do one real `codex exec` run: check that
  no file in the run's home holds the key and that a command does not see it.
- Interactive mode does not exist in the adapter yet. When it is added, its
  launch must include `config_file()` too.
- QUESTION: Claude's commands seem to see `CLAUDE_CODE_OAUTH_TOKEN` (see
  `reproduce.md`). Must the fix of #232 close this too, or is it a bug of its
  own?
- QUESTION: Must `/proc/<pid>/environ` of the agent process be closed too, for
  example by passing the key in a file that is read once?
- QUESTION: The contract test of item 2 needs a run of a real or fake CLI.
  Should it be built under #232 or with #230?
