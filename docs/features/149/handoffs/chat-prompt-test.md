# Handoff: 149/chat-prompt, Test

## State

- Stub added: `layout::plan_chat_command()` (`todo!()`) in
  `crates/b42-herdr/src/layout.rs`.
- Tests are in `crates/b42-herdr/tests/herdr.rs`, module `u7`:
  - `layout_fresh_idempotent_and_restart` (changed): expects
    `plan_chat_command()` for `plan-chat` when built, restarted and added
    by `up`; a running one is left alone; without `claude` both chats get
    no command; the board's `chat` stays `claude`.
  - `f149_the_chat_plans_the_plan_chat_command_names_the_planning_commands`
    (new): the commands and the rule, for the demo "the chat plans".
  - `f149_plan_chat_a_running_claude_with_the_prompt_is_still_recognised`
    (new).
- These three fail on the `todo!()`; the other `b42-herdr` tests pass.
  With a temporary implementation, since removed, all 94 passed.
- Only `-p b42-herdr` was run, not the whole workspace.
- The ordering half of the demo "the chat plans" is already covered by
  `f149_demo_the_chat_plans_earlier_shows_f25_before_f24_in_next` in
  `crates/b42/tests/roadmap_cli.rs`.

## Assumptions

- ASSUMPTION: the flag is `claude --append-system-prompt` (ADR-0029).
- ASSUMPTION: the command is exactly three shell words (`claude`, the flag,
  the text) and holds no newline, as it is typed into a pane.
- ASSUMPTION: the text writes each command in full: `b42 feature list`,
  `b42 feature earlier`, `... later`, `... park`, `... release`,
  `b42 feature "<text>" --milestone`, `b42 milestone new`, `... add`,
  `... move`, `... remove`. A shorthand like `new|add` is not enough.
- ASSUMPTION: the rule contains the words "only after the owner says yes"
  (any letter case).
- ASSUMPTION: tests run under nextest (one process each), as they change
  `PATH`.

## Owner answers

none

## Next

- Make `plan_chat_command()` return the command, quoted with `shell_quote`.
- `Kind::command` must use it for `PlanChat` only, and only with `claude`
  on `PATH`. `Kind::Chat` stays `claude`.
- The fake herdr logs with `sh` `echo`: keep backslashes out of the text.
