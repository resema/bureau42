# Resolve handoff for bug #386

## State

Merged `origin/main` at `967a234` into `bug/386`. The scheduler keeps the
F190 per-step gate and #386's refusal tracking. A step held by the gate
records its reason before the slot check, clears any prior slot wait, and
takes no slot. The scheduler still retries refused stories after others
have had their turn. `b42 stuck` uses the recorded reason. The daemon
still checks Codex prices at startup. Both branches' tests are intact.

After `b42-postgres`, `cargo nextest run --workspace --profile ci` reported
2,008 passed and 4 skipped. `cargo fmt --all --check` passed.

## Assumptions

- ASSUMPTION #386's refusal tracking and retry order also apply to
  reasons supplied by F190's per-step gate for either CLI.
- ASSUMPTION reloading agent routes during daemon operation is outside
  the scope of #386.

## Owner answers

- F190 Inbox item 555 confirmed the existing slot count for `building`
  stories without a green commit and without an active run. The merge
  preserves that count.

## Next

Review the ordering of the gate and slot checks in the scheduler. A gate
refusal takes precedence even after an earlier story reaches the cap.
