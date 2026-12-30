# Test chat-command of #188: handoff

## State

- One test in `crates/b42-herdr/tests/chat_bug_start.rs`:
  `f188_the_plan_chat_is_told_b42_bug_start_and_runs_it_only_after_a_yes`.
  It fails: `b42 bug start <issue>` is not in `plan_chat_command()`.
- No stub and no production code. No existing test was changed.
- Only `--test chat_bug_start` was run, and `cargo fmt --all -- --check` is
  clean. The other tests of `b42-herdr` and of its dependents were not run.
- No scenario of the feature's acceptance demo depends on this story.

## Assumptions

- ASSUMPTION: the command is named literally as `b42 bug start <issue>`, as
  the story's spec writes it.
- ASSUMPTION: "among the commands that change something" means it is named
  before the words `only after the owner says yes`, which stay in the prompt.

## Owner answers

none

## Next

- Add `b42 bug start <issue>` to `PLAN_CHAT_PROMPT` in
  `crates/b42-herdr/src/layout.rs`, in the list of commands, before the
  sentence with the rule.
- The prompt stays one line: the tests in `crates/b42-herdr/tests/herdr.rs`
  check this.
