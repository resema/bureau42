# Build handoff: story chat-command of feature #188

## State

- `PLAN_CHAT_PROMPT` in `crates/b42-herdr/src/layout.rs` now names
  `b42 bug start <issue> (work on this bug next)`. It is the last entry of
  the command list, so the rule "run it only after the owner says yes" covers
  it.
- `cargo nextest run --profile ci` for `b42-herdr` and the crates that depend
  on it: 1308 passed, 3 skipped. The whole workspace was not run.

## Assumptions

- ASSUMPTION: the short description "(work on this bug next)" is enough for
  the chat. The spec gives no wording.
- ASSUMPTION: the optional `--repo` of `b42 bug start` is left out of the
  prompt, as the spec and the test name only `b42 bug start <issue>`.

## Owner answers

none

## Next

- Nothing is left to build for this story.
