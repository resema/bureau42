# Reproduce #232: the Codex API key in the run's home and shell

## State

- Two failing tests are in `crates/b42-agent-codex/tests/bug232.rs`:
  `a_run_takes_no_shell_snapshot` and
  `the_models_commands_do_not_get_the_key`.
- The whole suite ran 1279 tests: 1277 passed, 3 were skipped, and these 2
  failed. Both fail because the headless `launch` of the Codex adapter gives
  the run no `.codex/config.toml`.
- `cargo fmt --all --check` and clippy on `b42-agent-codex` are clean.
- The tests check what `launch` gives the run, not what a run leaves behind.
  No Codex CLI ran, so the snapshot and the key in the commands' environment
  are not reproduced here. They rest on the spike named in the bug report.
- The contract test in `crates/b42-agent/src/contract.rs` that the report
  asks for is not written: it is outside the test paths of this step.
- Claude: not tested, no test added. In the shell of this step
  `CLAUDE_CODE_OAUTH_TOKEN` is set (`test -v`, the value was not read). This
  suggests that Claude's commands do see the token.
- Fake CLI of #230: not tested.
- Nothing is fixed.

## Assumptions

- ASSUMPTION: the run's Codex config is `.codex/config.toml` in the run's
  home, because the runner sets `HOME` and no `CODEX_HOME`.
- ASSUMPTION: the fix uses a config file, as "a Codex config" in the report
  says. A fix with `-c` flags on the command line would leave these tests red.
- ASSUMPTION: Codex 0.180.0 `exec` honors both settings from that file, as the
  spike saw for interactive mode.
- ASSUMPTION: this step ran under the Claude adapter in a bureau42 container,
  so the token seen in the shell is the one the adapter passes.

## Owner answers

none

## Next

- The fix adds the config to `CodexAgent::launch`. `argv_golden` in
  `crates/b42-agent-codex/tests/codex.rs` asserts that `launch.files` and
  `launch.dirs` are empty, so that assertion has to change with the fix.
- Do not pass `--ignore-user-config`: by the design doc it would skip the
  config file.
- A contract check that only reads `Launch` cannot prove what a run leaves in
  its home or what a command sees. That needs a run of the real or a fake CLI.
- QUESTION: Claude's commands seem to see `CLAUDE_CODE_OAUTH_TOKEN`. Must the
  fix of #232 close this too (the report calls it a finding of this bug), or
  should it be a bug of its own?
- QUESTION: Must `/proc/<pid>/environ` of the agent process be closed too, for
  example by passing the key in a file that is read once?
