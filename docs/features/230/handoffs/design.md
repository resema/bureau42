# Handoff: Design #230

## State

- arc42 sections 3, 5, 6, 7 and 8 hold what feature #230 changes. Section 4
  does not exist and section 9 holds only the ADRs.
- ADRs, all `proposed`: ADR-0068 (what an adapter declares, the registry, who
  may name it), ADR-0069 (fallbacks; amends ADR-0009) and, new in this rerun,
  ADR-0070 (a billed CLI keeps its money budget). ADR-0070 replaces parts of
  ADR-0069, amends ADR-0054 and extends ADR-0068. Neither older ADR is edited.
- Fixed from the design check: the limit is now picked by billed per token or
  not (money budget, plan window, neither), and the Codex budget, dollars and
  cost pane figures of feature #190 stay.
- Docs only. No code, requirement, `feature.md` or `stories.toml` changed.
  Nothing was run or tested.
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
- ASSUMPTION: ADR-0054, SYS-124, SYS-125 and SYS-127 are as the design check
  quoted or summed them up; they are not in the clone.
- ASSUMPTION: a billed CLI is limited by its budget even if it also had usage
  readings.
- ASSUMPTION: a billed CLI declares the price of its tokens in its adapter,
  unless F190 takes it from the settings; its budget is in its settings entry,
  keyed by agent id.
- ASSUMPTION: "usage readings" means the adapter has a `usage_query`; a window
  fed only by status line reports could expire and never be read again.
- ASSUMPTION: the run's mode gets its own column, since a session id no longer
  means interactive.
- ASSUMPTION: a run row without an agent reads as Claude; an unknown name
  shows raw lines and no plan figures.
- ASSUMPTION: the fake sits behind the Cargo feature `fake` of `b42-agents`;
  `b42 deploy` enables no feature. It is not billed and has no readings.
- ASSUMPTION: the CI check is a Rust test in the job `rust`, so no workflow
  changes.
- ASSUMPTION: the end-to-end test runs the fake's script as a local process,
  without Docker.
- ASSUMPTION: earlier Codex rows keep their 0 pu; the cost pane goes by the
  adapter's facts.
- ASSUMPTION: milestone and feature reports are not changed beyond what null
  plan usage does to them (an "unknown" count).
- ASSUMPTION: the Codex spike's result is not used in this design.

## Owner answers

The issue's words, owner, 2026-12-28: "I also want to be able to extend with a
third or forth cli like codex, claude. There shall be an easy way to expand
b42." And: "I also do not want a vendor lock in!" Proof with a fake CLI (owner,
2026-12-28).

The rerun note: the design check's findings, and that an existing ADR is not
changed but replaced by a new one.

## Next

- QUESTION: SYS-166 leaves every CLI without usage readings out of the dollar
  and budget figures, Codex too, against SYS-124, SYS-125 and SYS-127. Shall
  it be narrowed to CLIs that are also not billed per token? The design
  assumes yes (ADR-0070); Design may not edit requirements.
- For the owner: a CLI that is neither billed per token nor read for plan
  usage has no spending bound of bureau42's but each run's step budget and
  timeout. A CLI without permission prompts never asks you.
- For Cut: `stories.toml` predates ADR-0070. The story `cost-pane` must keep
  F190's dollars and Codex budget figures and say only pu and budget share are
  missing for a billed CLI. The story `limits` must keep the money budget for
  billed CLIs and key it by agent id. F190's tests of both stay green. The
  story `guide` must name the price and budget of a billed CLI. The story
  `run-mode` edits ADR-0069; a change to an ADR may need a new one instead.
- For Cut: `stories.toml` records the owner's words of 2026-12-28 that the
  live chat is the rule for every agent and headless only a fallback. They win
  over this design where the two differ.
- For Build: first check what #229, F190 and #184 built.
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
