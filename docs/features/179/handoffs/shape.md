# Handoff: Shape #179

## State

- Wrote `docs/features/179/feature.md` (vision, assumptions, five demo
  scenarios).
- Added StR-21 to StR-23, and SYS-90 to SYS-99.
- Reused SYS-9, SYS-10, SYS-12, SYS-20, SYS-30, SYS-38, SYS-62, SYS-66 and
  SYS-82.
- Read the issue, the requirements, several ADRs, `bureau42.toml`, the decision
  sync and part of the protected-path code. No code, test or ADR changed.
  Nothing was run or tested.

## Assumptions

- ASSUMPTION: auto mode answers T1, T2, open questions, retries, permission
  prompts (always `deny`) and most protected-path merges.
- ASSUMPTION: `drop`, `go on without`, deploys, stuck notices, releasing a
  feature and merging a `decision` pull request wait for the owner.
- ASSUMPTION: protected merges that touch the policy, CI, agent rules,
  playbooks or migrations wait too.
- ASSUMPTION: no new money limit; one retry per thing and one send back per
  step each time auto mode is on.
- ASSUMPTION: critical means an approval or send back of T1, T2 or a protected
  merge, an answered question, or a decision reported as unsure or not fully
  undoable.
- ASSUMPTION: it ends by itself only when a time was set with `--for`.
- ASSUMPTION: an agent run per item decides; undo reverts by one pull request
  and asks the owner again.

The full list is in `feature.md`.

## Owner answers

none

## Next

For the owner, at T1:

- The largest choice: auto mode approves protected-path merges, including
  isolation, merge queue, proof rules and deploy code. That loosens ADR-0021.
  Such code does not run before a deploy, which still waits, but the next
  deploy you approve carries it, reviewed or not. To keep all protected paths
  waiting, strike SYS-94 and its table row.
- An agent judges text that agents wrote. A run that was misled can write an
  item that argues for its own approval.
- Undo after later work built on a decision can conflict and end by hand.

For Design and Cut:

- A new ADR is needed: it narrows ADR-0021 and SYS-62, and touches ADR-0006
  (who answers T1 and T2) and ADR-0010 ("no code answers `allow` by itself"
  still holds).
- A migration is needed for the switch and the record, an `ask` path.
- The daemon is the only writer of this state (SYS-12).
- The deciding run must not itself raise items that it then answers.
- Merges of `decision` pull requests happen outside the merge queue today
  (`crates/b42-wire/src/decisions.rs`: the pull request is never merged there).
- Undo of an answered question needs the document's `Decided:` mark removed
  again (`crates/b42-inbox/src/decision.rs` has no such rewrite).
