# ADR-0079: Live chat is the rule for every agent

- Status: the quoted decision is the owner's (2026-12-28). Everything else here
  is `ASSUMPTION` (feature #230).
- Amends [ADR-0009](ADR-0009-run-panes-are-interactive.md)
- Replaces in [ADR-0069](ADR-0069-fallbacks-of-a-lacking-cli.md): what differs
  below, that is the rule "ADR-0009 holds for a CLI with an interactive mode
  only" and the consequence on what bounds a CLI without permission prompts.
  The rest stands, as
  [ADR-0070](ADR-0070-a-billed-cli-keeps-its-money-budget.md) replaces it.
- [ADR-0036](ADR-0036-the-deciding-run-is-headless.md) stands.
- Requirements: [SYS-164](../../requirements/system.md#sys-164-a-cli-without-interactive-mode),
  SYS-165, SYS-167

## Context

ADR-0009 made every agent step an interactive Claude session. ADR-0069 then
limited it to a CLI that has an interactive mode, which reads as if a CLI
without one were as good.

## Decision

The owner, 2026-12-28: "the run pane is the live agent chat in the container,
typed into directly, for every agent; no vendor lock-in".

The following is `ASSUMPTION`.

- It holds for every agent. Headless with a following pane is only a fallback,
  for an adapter that has no live chat yet. The pane's first line says so, and
  that the view is read only (SYS-164).
- The deciding run of auto mode stays headless (ADR-0036).
- The runner decides the mode once: interactive only if it is asked for and the
  adapter can, else headless, with no error. It is stored in
  `step_runs.interactive`. Runtime, runner and panes read it, never the
  presence of a session id.
- A session id is chosen only for an adapter that takes one. Else the id the
  CLI reports fills the run's row, or it stays null.
- Permission requests are watched only for an adapter with prompts.

## A CLI that allows every tool

A CLI without permission prompts runs with every tool allowed in its container.
Headless Claude and Codex runs already allow every tool today. This is a
security decision. All of this section is `ASSUMPTION`, as the code is when
this is built.

What limits such a CLI:

- The container: 4 CPUs, 6 GB of memory, 2048 processes. It runs as the host
  user's ids, not privileged, without the Docker socket.
- Its mounts: the working directory and the home of the run (both writable) and
  the context (read only).
- No GitHub login is inside the container.
- The wall timeout, which the host enforces. It needs the daemon, or the
  command that started the run, to be alive.

What does not limit it:

- The network is open. The proxy of ADR-0038 and the push scan of ADR-0039 are
  not built.
- The vendor's login is inside the container, so the CLI can read it and send
  it anywhere.
- The step budget counts only what the CLI reports.
- Disk use is not limited.

So the container is not a boundary against data leaving it, whatever ADR-0069
says of ADR-0038 and ADR-0039.

## Rejected

- Headless as an equal mode of a CLI: the owner could not type into its runs.
- Refusing a step of a CLI with no live chat: that is lock-in.

## Consequences

- A new adapter should bring a live chat. Codex and Kimi run headless until
  their adapters have one.
- An interactive run need not have a session id, so nothing may take the id to
  mean "interactive".
