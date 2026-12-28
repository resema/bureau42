# Handoff: Design #230

## State

- Added to arc42 sections 3, 5, 6, 7 and 8 what feature #230 changes.
  Section 4 does not exist and section 9 holds only the ADRs.
- New: ADR-0068 (what an adapter declares, the registry, who may name it) and
  ADR-0069 (fallbacks; amends ADR-0009). Both are `proposed`.
- Docs only. No code, requirement or `feature.md` changed. Nothing was run or
  tested.
- Differences between documents and code (the code is the fact):
  - ADR-0016 says `step_runs` and the usage tables get an `agent` column and
    the guard reads a window per agent. The clone has neither.
  - ADR-0016 says a third CLI is one crate and one registry line. Today
    `b42`, the runner and the daemon also hold Claude facts.
  - arc42 describes #184 (proxy, scan, `api_hosts`, `Logins`); the clone has
    none of it.

## Assumptions

- ASSUMPTION: #229 and F190 (ADR-0053, ADR-0054) land first. Their columns
  and names win over the ones in this design.
- ASSUMPTION: "usage readings" means the adapter has a `usage_query`; a window
  fed only by status line reports could expire and never be read again.
- ASSUMPTION: the run's mode gets its own column, since a session id no longer
  means interactive.
- ASSUMPTION: a run row without an agent reads as Claude; an unknown name
  shows raw lines and no plan figures.
- ASSUMPTION: the fake sits behind the Cargo feature `fake` of `b42-agents`;
  `b42 deploy` enables no feature.
- ASSUMPTION: the CI check is a Rust test in the job `rust`, so no workflow
  changes.
- ASSUMPTION: the end-to-end test runs the fake's script as a local process,
  without Docker.
- ASSUMPTION: earlier Codex rows keep their 0 pu; the cost pane goes by the
  adapter's capability.
- ASSUMPTION: milestone and feature reports are not changed beyond what null
  plan usage does to them (an "unknown" count).
- ASSUMPTION: the Codex spike's result is not used; Codex stays headless here.

## Owner answers

The issue's words, owner, 2026-12-28: "I also want to be able to extend with a
third or forth cli like codex, claude. There shall be an easy way to expand
b42." And: "I also do not want a vendor lock in!" Proof with a fake CLI (owner,
2026-12-28).

## Next

For the owner, at T2:

- A CLI without usage readings has no spending bound of bureau42's but the
  step budget and timeout of each run (ADR-0069). This holds for Codex too.
- A CLI without permission prompts never asks you.

For Cut:

- First check what #229, F190 and #184 built.
- The fake must satisfy the Reproduce lane (a test that fails, the handoff),
  not only write any file. Its script reads that from its prompt.
- `RoutedRunner` is fixed to Docker and the Keychain today; the end-to-end
  test needs it generic.
- "No Claude or Codex code changes" is about adding the fake. Making the
  places neutral does change both adapters (`defaults`, `api_hosts`,
  `login_forms`, contract fixtures, the Codex session id).
- The fake's commit should touch only the guide's places, so the neutral work
  must be merged before it.
- Protected paths likely touched: `images/**`, `**/Cargo.toml`, `Cargo.lock`,
  migrations, `runtime.rs`, `agent.rs` in `b42-wire`, Claude's `launch.rs`.
