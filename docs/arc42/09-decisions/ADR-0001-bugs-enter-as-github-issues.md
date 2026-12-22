# ADR-0001: A bug enters as a GitHub issue labelled `bug`

- Status: accepted (owner, 2026-12-22, G1 design Q1)
- Requirements: [SYS-1](../../requirements/system.md#sys-1-bug-intake)

## Context

G1's lane needs a way in for bugs. Live state belongs in Postgres (owner
decision 2), but a bug report is something people other than the owner may
write and want to find next to the code.

## Decision

A bug enters as an issue labelled `bug` on a registered repository. The
daemon polls for such issues and records each as a bug in Postgres. `b42 bug
"<text>"` opens such an issue; there is no second way in.

## Consequences

- Anyone who can open an issue on the repository can start the lane; the
  label is the trigger.
- The daemon needs GitHub read access to issues and write access to close
  them and comment (SYS-7).
- The issue holds the report; Postgres holds the progress. The daemon never
  writes progress into the issue beyond a closing link.
- Polling adds up to 30 s delay (`ASSUMPTION`); webhooks would need a public
  endpoint, which the local setup does not have.
