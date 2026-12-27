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
- Second run, after the Check step's three findings: more protected files
  wait (build and CI files, and every protected merge outside bureau42's own
  repository), auto mode's answers are marked as bureau42's and unconfirmed,
  and the send back limit covers bugs. Changed SYS-92, SYS-94 and SYS-95.

## Assumptions

- ASSUMPTION: auto mode answers T1, T2, open questions, retries, permission
  prompts (always `deny`) and, in bureau42's own repository only,
  protected-path merges of Rust source.
- ASSUMPTION: `drop`, `go on without`, deploys, stuck notices, releasing a
  feature and merging a `decision` pull request wait for the owner.
- ASSUMPTION: protected merges that touch the policy, CI, the build, scripts,
  agent rules, playbooks or migrations wait too.
- ASSUMPTION: no new money limit; one retry per thing and one send back per
  step of a feature or bug each time auto mode is on.
- ASSUMPTION: what auto mode decides is named as bureau42's and unconfirmed
  until the owner keeps it.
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
  CI and agent runs build and test such code once merged; the running
  bureau42 takes it only with a deploy, which still waits, but the next deploy
  you approve carries it, reviewed or not. To keep all protected paths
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
- Today's texts name the owner and must not for auto mode's answers: the
  commit message in `decisions.rs`, `Owner's note` in `decision.rs`, "The
  owner sent the pull request back" in `crates/b42-bug/src/lane.rs` and "sent
  back by the owner" in `crates/b42-queue/src/engine.rs`. Other lanes may
  have more; Design should search.
- The list of files that wait (SYS-94) must be kept in step with the `ask`
  list in `bureau42.toml`; a new protected file that acts before a deploy has
  to go on both.
- Undo of an answered question needs the document's `Decided:` mark removed
  again (`crates/b42-inbox/src/decision.rs` has no such rewrite).
