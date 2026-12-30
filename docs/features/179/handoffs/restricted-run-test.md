# Handoff: Test 179/restricted-run

## State

- Added 11 tests that fail now, and 1 ignored test with the real CLI.
  - `crates/b42-agent/tests/restricted.rs`: an adapter without the command
    refuses.
  - `crates/b42-agent-claude/tests/decide.rs`: golden command line, with
    `tests/fixtures/golden/decide.argv.json`.
  - `crates/b42-runner/tests/decide.rs`: restricted run and proposal, usage
    guard, another tool, another mode, unreadable first line, token in the
    proposal, adapter without the command, no `allow`, headless with no
    session id, and the ignored real-CLI test.
- Stubs, `todo!()` only:
  - `crates/b42-agent/src/lib.rs`: `AgentCli::restricted_launch`, a default
    method.
  - `crates/b42-runner/src/runner.rs`: `StepOutcome::proposal`.
- Ran `cargo nextest run -p b42-agent -p b42-agent-claude -p b42-runner`:
  97 passed, 11 failed (the new ones), 1 skipped. The other crates were not
  run; CI is the full proof.
- The ignored test was compiled, never run.
- Not tested: "`[agent]` cannot route `decide` elsewhere". The code is in
  `crates/b42-agents/src/lib.rs`, and this story has no test path that reaches
  it.

## Assumptions

- ASSUMPTION: the step is parsed from `decide`. The tests build its spec with
  `StepSpec::new(step, 0, ..)`, and the runner stores null for `bug_id` and
  `feature_id`.
- ASSUMPTION: the adapter method is `restricted_launch(&StepRequest)`, and its
  default returns an error.
- ASSUMPTION: `StepOutcome::proposal()` returns the text of
  `/work/.b42/decide.json` unchanged, or `None` when a check refuses it.
- ASSUMPTION: a refused check is not an error of `run_step`: it returns an
  outcome with no proposal.
- ASSUMPTION: the argument order and spelling in `decide.argv.json`. `/work` is
  the working directory, so only `/context` is added by `--add-dir`.
- ASSUMPTION: the restricted home holds `.claude.json` and no other file.
- ASSUMPTION: the first output line of the CLI names `tools` and
  `permissionMode`. A first line without them gives no proposal.
- ASSUMPTION: the real-CLI test uses the image `B42_AGENT_IMAGE`, default
  `b42-agent:dev`.

## Owner answers

- The test step ran past 1800 s: write only the tests this story names, run
  only the touched crates' tests, and commit early.

## Next

- Build `[agent]` routing too: `Registry::route("decide")` must give Claude,
  also with `default = "codex"` or an `[agent.steps.decide]` entry, and then
  no model or effort of another adapter. A unit test in
  `crates/b42-agents/src/lib.rs` can cover it. `from_table` must then still
  have the Claude adapter built.
- Every step's footer asks for a commit except Check's. `decide` needs its own
  footer: it writes `.b42/decide.json` and commits nothing.
- `run_step` must force headless for `decide` before it makes a session id,
  and must not call `allow_tools` for it.
- Run the ignored test by hand before auto mode is first used:
  `cargo nextest run -p b42-runner --run-ignored only -E 'test(real_cli)'`.
