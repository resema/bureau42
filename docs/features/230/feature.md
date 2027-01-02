# Add an agent CLI in one place

A third or fourth agent CLI is added to bureau42 by following one guide, in a
few known places. No step run depends on a particular CLI, so no step ties the
owner to one vendor. A CLI that can do less than Claude Code still runs. A fake
third CLI, added by the guide alone, proves it. The owner's two chat panes stay
on Claude Code (see the assumptions).

Serves: StR-91, StR-92
Reuses: SYS-15, SYS-29, SYS-38, SYS-44, SYS-45

## Assumptions

What the clone does not show:

- ASSUMPTION: #229 (record the agent of a run) and F190 with ADR-0053 and
  ADR-0054 (limits per CLI) are built first. The clone (`7878d5d`) has none of
  them, and not the issue's `b899f41`. This feature uses what they build and
  adds no second mechanism.
- ASSUMPTION: the spike on interactive Codex runs is not in the clone either.
  Its result does not change the fallbacks below. Whether Codex runs
  interactively after this feature is not promised here.
- ASSUMPTION: the step containers' proxy and allowed list (feature 184) are
  not yet in the code. If they are, the hosts of a CLI come from its adapter.
  (F184 dropped by the owner, 2026-12-30; not built.)

What "adding a CLI" touches:

- ASSUMPTION: the dependency line of the adapter in the registry's
  `Cargo.toml` is part of "one registry arm". The workspace needs no edit
  (`members = ["crates/*"]`).
- ASSUMPTION: the hosts a CLI must reach and the forms of its secret are
  declared by its adapter, so they are no further place to edit.
- ASSUMPTION: the image install step is one step in each agent image a
  repository uses (`images/agent`, `images/agent-rust`).
- ASSUMPTION: "the host's config" is the host's settings file
  (`~/.config/bureau42/config.toml` or `$B42_CONFIG`), as the code has it, not
  a repository's `bureau42.toml`, as the Codex design of 2026-12-24 had it.
- ASSUMPTION: the template adapter is a real workspace crate that compiles and
  passes the contract tests, so that it cannot go stale. It is not shipped.

The fake CLI:

- ASSUMPTION: the fake CLI lives with the tests and is not in the release; its
  name `fake` is a placeholder (both from the issue).
- ASSUMPTION: its registry arm exists only in a build made for tests (a Cargo
  feature), and its script is only in a test image built on the agent image.
- ASSUMPTION: its credential is a dummy value. Tests on Linux take it from a
  test token source, as there is no Keychain.
- ASSUMPTION: it also writes the handoff file, as a step without one fails
  (SYS-32), and it prints token usage.
- ASSUMPTION: it has a live chat that echoes typed text.

Neutral places:

- ASSUMPTION: the container user and its home become the neutral `agent` and
  `/home/agent`, one for all CLIs, not one per adapter.
- ASSUMPTION: the `chat` pane of the board tab stays a Claude Code session. It
  starts `claude`. It is the owner's own chat, not a step run.
- ASSUMPTION: the `plan-chat` pane of the plan tab stays a Claude Code session
  too. It starts `claude` with a planning prompt, and is no step run either.
- ASSUMPTION: so "no lock-in" does not cover the two chat panes. Without
  `claude` on the host's `PATH` each stays a shell. The CI check does not see
  them, as they name the program and no adapter crate.
- ASSUMPTION: the CI check covers shipped code and its dependencies. Tests
  under `tests/` and dev-dependencies may still name an adapter.

Fallbacks:

- ASSUMPTION: no live chat yet: the step runs headless and its run pane
  follows the output, even when interactive runs are asked for. The pane's
  first line says the CLI has no live chat yet and the view is read only.
- ASSUMPTION: no permission prompts: the CLI runs with every tool allowed
  inside its container. ADR-0079 says what limits it and what does not: the
  network is open and the vendor's login is inside the container.
- ASSUMPTION: neither billed per token nor read for usage (ADR-0070): no plan
  window holds that CLI's runs, and its runs count in no other CLI's window. A
  limit the CLI reports when hit still makes its runs wait. A billed CLI, as
  Codex, is held by its money budget.
- ASSUMPTION: for a CLI that is neither, the cost pane shows its tokens and
  wall time and says it has no pu and no dollars. They are not estimated.
- ASSUMPTION: no chosen session id: the run takes the id the CLI reports, or
  none; the run pane is found by the run, not by the id.
- ASSUMPTION: token usage is not an optional capability: every adapter reports
  tokens, or the step budget cannot hold.

What it changes in earlier decisions, approved with this design:

- ADR-0009 is amended by ADR-0079. The owner, 2026-12-28: "the run pane is the
  live agent chat in the container, typed into directly, for every agent; no
  vendor lock-in". ASSUMPTION: headless is only a fallback for a CLI that has
  no live chat yet (SYS-164).
- ASSUMPTION: SYS-15 is narrowed: for a CLI that is neither billed per token
  nor read for usage a run records model, tokens and wall time, and no plan
  usage, not even zero (SYS-166).
- ASSUMPTION: SYS-45 is narrowed: such runs have no pu or dollars, so the pu and
  dollar figures and the share of the monthly budget leave them out, and the
  cost pane says so (SYS-166).
- ASSUMPTION: SYS-38 is narrowed (no plan window for such a CLI, SYS-166),
  SYS-44 too (no prompts to avoid, SYS-165), and SYS-169 replaces the named
  vendor APIs of SYS-101
  (F184 dropped by the owner, 2026-12-30).

## Acceptance demo

Scenario: a third CLI runs a step

- Given a test build of `b42` and an agent image that have the CLI `fake`
- And the host's settings hold `[agent.steps.reproduce] agent = "fake"`
- When the daemon runs the reproduce step of a seeded demo bug
- Then the fake's file is committed on the bug's branch
- And the run's row names `fake`, and its run pane shows the fake's output

Scenario: the owner types into the run

- Given the same setup and `B42_RUN_MODE=interactive`
- When the owner types a line into the run pane
- Then the fake echoes it, and the run is stored as typed into

Scenario: added by the guide alone

- Given the commit that added `fake` by `docs/how-to/add-an-agent-cli.md`
- When someone reads the list of files it changed
- Then they are only the places the guide names, none of Claude or Codex

Scenario: a CLI with fewer capabilities still runs

- Given Codex, which has no live chat yet and is billed per token
- When a step is routed to it with `B42_RUN_MODE=interactive`
- Then it runs headless, its pane follows it and says it is read only
- And no plan window holds it, and its money budget still applies

Scenario: the lock-in check

- Given a line in `crates/b42` that names `b42_agent_claude`
- When CI runs on that commit
- Then CI fails and names the file and the adapter crate
