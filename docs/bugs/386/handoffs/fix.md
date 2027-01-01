# Fix handoff, bug #386

## State

All three expected behaviours are fixed. No test file changed.

- `b42d` refuses to start when a step is routed to Codex with no model, or
  with a model that has no `[codex_price]` entry. The error names each such
  step and the missing key. The check is `check_prices` in
  `crates/b42d/src/main.rs`; it uses the same rule as `budget::judge`.
- A refused story keeps its reason in `stories.refusal` (migration 0060). The
  scheduler asks it again only after every other story of the repository had
  its turn at a slot, the longest not asked first.
- `b42 stuck` shows that reason instead of "story waiting for a slot".

I ran `cargo nextest run --workspace --profile ci`, since `b42-store` changed:
1943 passed, 4 skipped. Clippy with `-D warnings` is clean.

## Assumptions

- ASSUMPTION: refusing to start is preferred to one Inbox item. The issue
  allows either.
- ASSUMPTION: a refused story may be overtaken by younger ones, although
  SYS-37 starts the oldest first.
- ASSUMPTION: `b42 stuck` lists a refused story after one hour of refusals,
  the same limit as a slot wait.
- ASSUMPTION: a refusal during a pause, deploy hold, bug put first or held
  plan window is not the story's own and is not recorded. Every other
  `PlanWindowHeld` is, including the usage guard's refusal for runs in flight.
- ASSUMPTION: reading `[agent]` again without a restart is not part of this
  bug, as in the Reproduce handoff.

## Owner answers

none

## Next

- Before deploying, check the host's `config.toml`: with an unpriced Codex
  step the new daemon does not start. `default = "codex"` under `[agent]`
  needs a model for every step except `decide`.
- A price removed while the daemon runs does not stop it. Such stories are
  refused, give up their slot and show in `b42 stuck`.
- `b42 stuck` names refusals of stories only. Refused bug runs and Accept
  runs are not listed.
