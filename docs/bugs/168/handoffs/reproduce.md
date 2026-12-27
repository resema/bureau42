# Handoff: reproduce #168

## State

- Added two tests in `crates/b42-runner/tests/background.rs`. The bug is
  not fixed; no product code changed.
- `bug168_a_step_waits_for_the_background_command_and_gets_the_commit`
  fails: the step has no commit (expected `agent commit`).
- `bug168_a_background_command_that_never_ends_stops_at_the_step_limit`
  fails: the step is `succeeded` (expected `failed`, `timeout`).
- Full workspace run: 992 tests, 990 passed, these 2 failed, 1 skipped.
- With the idle grace in the tests raised to 5 s for one trial run, both
  passed, so the fakes can pass. The value is back at 400 ms.
- Cause in the code: an interactive run stops the container once the last
  turn ended and the idle grace passed (`crates/b42-runner/src/runner.rs`,
  `turn_ended && last_new.elapsed() >= spec.idle_grace`). Nothing there
  tracks background commands.
- Expected point 3 (nothing running ends the step at once) is covered by
  `u8_an_interactive_run_ends_after_the_idle_grace_and_copies_the_session`.
- A step with no commit being reported is covered in
  `crates/b42-feature/tests/story.rs`.

## Assumptions

- ASSUMPTION: run 198 was interactive, since the issue says the runner
  stopped the container. The tests cover the interactive path only.
- ASSUMPTION: the session lines in the tests match what Claude Code writes:
  a tool result with `toolUseResult.backgroundTaskId` when the command
  starts, and a `user` entry holding `<task-notification>` with
  `origin.kind` = `task-notification` when it ends. They were written by
  hand, not copied from a real session (not from run 198 either).
- ASSUMPTION: the fix makes the runner wait. The issue also allows
  forbidding background commands in a step; the fakes start one anyway, so
  that fix alone would not turn these tests green.

## Owner answers

none

## Next

- Before the fix relies on the line shapes, compare them with a real session
  file (for example the one of run 198). If they differ, correct the tests.
- Seen while reading, not tested: with the assumed notification line,
  `crates/b42-agent-claude/src/session.rs` would take it for text the owner
  typed, mark the run `typed_into` and add it to the next run's prompt.
  Check this against the real line.
- Not checked: whether a headless `claude -p` run kills or waits for its
  background commands when it ends its turn. A fake cannot show that.
- A fix should also handle a command that ends by failing or being killed,
  not only `completed`.
