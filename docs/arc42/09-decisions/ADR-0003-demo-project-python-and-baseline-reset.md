# ADR-0003: The demo project gets Python code and a baseline reset

- Status: accepted (owner, 2026-12-22, G1 design Q3 and Q4)
- Requirements: [SYS-13](../../requirements/system.md#sys-13-demo-reset)
- Supersedes for v2: the demo project's own ADR-0001 (README only)

## Context

G1 runs on v1's demo project `resema/bureau42-demo` (decision 8). It is
README only, so no test can fail, and it carries v1 rail files (`increments/`,
`compass.md`) and a baseline PR #6. v1's reset tool is in the archived v1.

## Decision

- The demo project gets a small Python package with pytest tests, run by uv,
  and a GitHub Actions CI that uploads JUnit XML. It gets a `bureau42.toml`
  (ADR-0004). Its v1 rail files, its ADR-0001 and PR #6 go.
- Seeded bugs are known defects that `b42 demo` can introduce, one per demo.
- `b42 demo reset` forces the demo's `main` back to a `baseline` tag, closes
  its open pull requests and bug issues, deletes its other branches and
  removes its live state. This is the only force-push to a `main` that
  bureau42 does.

## Consequences

- A demo run's CI takes seconds, not the 14–23 s a Rust build would add.
- The demo's language differs from bureau42's own (Rust); the agent image
  needs uv, which it has from the spike.
- A reset destroys the demo's history after `baseline`; issue and pull
  request numbers keep counting up.
- The `StR` and `SYS` numbers of the demo start again after a reset and get new
  meanings. This is the one exception to "IDs are stable" (owner, 2026-12-25,
  [ADR-0020](ADR-0020-names-levels-and-ids.md)).
