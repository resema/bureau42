# Handoff: 149/chat-prompt, Build

## State

- `layout::plan_chat_command()` returns `claude --append-system-prompt`
  with the text `PLAN_CHAT_PROMPT` as one `shell_quote`d word.
- `Kind::command` uses it for `PlanChat` only, and only with `claude` on
  `PATH`. `Kind::Chat` stays `claude`.
- `Kind::is_running` is unchanged.
- Changes are in `crates/b42-herdr/src/layout.rs`.

## Assumptions

- ASSUMPTION: the flag is `claude --append-system-prompt` (ADR-0029).
- ASSUMPTION: the wording of the prompt, which is English and one line.
- ASSUMPTION: `b42 feature list` is the only command in the prompt that
  needs no yes.
- ASSUMPTION: `b42 milestone list`, `rename` and `report` are left out, as
  the spec does not list them.

## Owner answers

none

## Next

- `b42 feature "<text>" --milestone M<n>` is named in the prompt but the
  command does not take `--milestone` on this branch. Story `new-idea` adds
  it. The cut handoff foresees this gap.
- The chat is told `M<n>` but not `b42 milestone list`, which shows the
  numbers. Adding it to the prompt may be worth it.
- A plan chat that is already running keeps its old start command; only a
  newly started one gets the prompt.
