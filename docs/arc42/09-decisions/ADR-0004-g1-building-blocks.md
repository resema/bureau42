# ADR-0004: G1's building blocks and technical choices

- Status: accepted (owner, 2026-12-22, G1 design §2, none vetoed)
- Requirements: SYS-6, SYS-9 to SYS-12, SYS-14, SYS-15

## Context

The G1 design listed technical choices for the owner to veto; none was
vetoed. This ADR records them in one place.

## Decision

- **IDs:** requirement and ADR numbering start again in this repository; v1's
  are cited as `v1 SYS-n` and `v1 ADR-n`.
- **Merge queue** (owner decision 6): in the daemon, serial per repository:
  bring the branch up to date with `main`, wait for the repository's GitHub CI
  on the new head, merge with a merge commit. Built from the spike's MQ spec
  without regenerated files (v2 commits no generated files) and without
  batches (MQ-9) until needed.
- **Per-repository policy:** a `bureau42.toml` with the test command and the
  `never:` paths.
- **Steps:** reproduce and fix are separate agent runs, Sonnet at medium
  effort, each with a token budget; a rerun needs new input (SYS-9).
- **Runtime** (owner decision 4): `b42d` runs on the host, started by `b42 up`
  in a `bureau` herdr workspace; agent steps run in containers, one per step.
  After a herdr restart the daemon reopens its panes; it subscribes to pane
  events per pane (spike, proposal Part 8.2).
- **State** (owner decision 2): Postgres in a local container; `sqlx` with
  migrations; the daemon is the only writer.
- **Inbox:** starts from the spike's Inbox spec (INB-1..8).

## Consequences

- The daemon needs Docker, a GitHub token and the Claude token on the host;
  containers get only their context pack and worktree.
- Without batches, the queue merges one pull request per CI run; enough for
  G1's one bug at a time.
