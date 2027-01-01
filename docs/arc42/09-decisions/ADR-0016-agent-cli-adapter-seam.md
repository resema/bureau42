# ADR-0016: An adapter seam for the agent CLI

- Status: accepted (owner, 2026-12-24)
- Requirements: SYS-15 (usage per run), SYS-35 to SYS-43 (G3 scheduler and
  usage guard); no new requirement yet
- Design: [Codex CLI as an alternative to Claude Code](../../design/codex-cli-adapter.md)

## Context

Everything that starts, watches and meters an agent run is written for
Claude Code, and most of it sits in `crates/b42-runner`: the command line, the
permission hook, the status-line reader, the session transcript and the
usage weights. The owner wants Codex CLI as a second agent, "clear package
separation and good Rust patterns used to minimize duplication and complicated
specific handling" (2026-12-24), and later a choice of CLI and model per step
from recorded results. Adding Codex by `if codex { … }` in each of those files
would spread the second CLI through the runner, the store and the board.

## Decision

1. **A core crate `b42-agent`** holds the shared vocabulary: `StepRequest`,
   `AgentEvent`, `Usage`, `PlanReading`, `AgentOutcome`, `AgentError`, and
   the trait `AgentCli`. It has no dependency on a CLI, on Docker or on the
   database.
2. **One adapter crate per CLI** (`b42-agent-claude`, `b42-agent-codex`;
   `b42-agent-kimi` since F367) implements `AgentCli` and owns every fact
   about that CLI: flags, hook and status-line files, transcript format,
   usage weights, credential source.
3. **The runner depends only on `b42-agent`.** It receives a
   `&dyn AgentCli`; the binaries (`b42`, `b42d`) build the registry from
   config. A shared contract test suite in `b42-agent` runs against every
   adapter.
4. **Normalise at the seam.** Adapters turn their output into one
   `AgentEvent` / `Usage` / `AgentOutcome`; callers never branch on the CLI.
   What a CLI cannot do is a `Capabilities` flag, not a branch on its name.
5. **The first change is a pure refactor** with Claude only and no change in
   behaviour; Codex is a later slice behind config.

## Consequences

- A third CLI is one new crate and one registry line.
- Claude-only facts (ADR-0040 weights, `.claude.json`, the Keychain item) move
  out of the runner, so the runner shrinks and the adapters are small.
- `step_runs` and the usage tables get an `agent` column; the usage guard
  reads a window per agent.
- The refactor touches the runner while G3 slices B3 to B6 also touch it; it
  is scheduled after them (design Q5).
- Dynamic dispatch costs one virtual call per output line; the runner reads
  lines at human speed, so this does not matter.
