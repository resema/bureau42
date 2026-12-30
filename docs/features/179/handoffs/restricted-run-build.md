# Handoff: Build 179/restricted-run

## State

- Built the restricted deciding run (ADR-0035 point 6, ADR-0036).
  - `b42-agent`: `restricted_launch` refuses by default. A new method,
    `restricted_start_ok`, judges the first output line; the default says no.
  - `b42-agent-claude`: the golden command line and the check of the init
    line.
  - `b42-runner`: step `decide` with its own footer, null owner, headless, no
    typed input, no repository `allow`, and `StepOutcome::proposal()`.
  - `b42-agents`: `route("decide")` is always Claude, with a unit test.
- `proposal()` is `None` when the run failed, the first line does not pass,
  the proposal holds the token, or there is no plain file to read.
- A `.b42/decide.json` that the branch already holds is removed before the
  run, and a link or file named `.b42` too. Only the run's own proposal
  counts.
- `cargo nextest run --workspace --profile ci`: 1234 passed, 4 skipped.
  Clippy with `-D warnings` is clean.
- The ignored test with the real CLI was not run. That the CLI keeps the
  restriction is not shown yet.
- The output given to this step was the CI job's Postgres log. I saw no test
  failure in the lines I read.

## Assumptions

- ASSUMPTION: the CLI's first output line is its `system` / `init` line with
  `tools` and `permissionMode`. Fewer tools than the four listed pass.
- ASSUMPTION: a failed run (timeout, budget, usage limit, agent error) gives
  no proposal (ADR-0035 point 5).
- ASSUMPTION: a run whose first line does not pass goes on to its end; only
  its proposal is dropped.
- ASSUMPTION: an `[agent.steps.decide]` entry that names another agent is
  ignored, not refused. Its model and effort are kept only when the agent in
  force for the entry is Claude.
- ASSUMPTION: Claude's adapter is now always built, whatever `[agent]` names.
- ASSUMPTION: the wording of `DECIDE_FOOTER` in
  `crates/b42-runner/src/spec.rs`.

## Owner answers

none

## Next

- The caller of `decide` must pass the default branch as `base_branch`, never
  the pull request's, and no `merge_branch`. The runner does not check this.
- Read the proposal only through `proposal()`, not from `work_dir`: a refused
  one stays on disk in `runs/<id>/work`.
- Ownerless runs have no unique input index, so the same input is not refused
  twice. "One deciding run per item" is the caller's to hold.
- `proposal()` returns the file's text as is. Parsing and the allowed answers
  are the caller's.
- Run the ignored test by hand before auto mode is first used:
  `cargo nextest run -p b42-runner --run-ignored only -E 'test(real_cli)'`.
- QUESTION: should a deciding run be stopped at once when its first line lists
  another tool or mode? Today it runs to its end, possibly with a shell and
  the Claude token, and only its proposal is dropped.
