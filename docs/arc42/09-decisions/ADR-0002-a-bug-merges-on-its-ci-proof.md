# ADR-0002: A bug merges on its CI proof; the owner sees only exceptions

- Status: accepted (owner, 2026-12-22, G1 design Q2)
- Requirements: SYS-2 to SYS-9
- Builds on: v1 ADR-0051 (red-then-green in CI), proposal 4.1 principle 5

## Context

In v1, approval was the default and the owner became the bottleneck (RC3):
26 % of owner messages were bare approvals. G1's demo is that a bug fixes
itself. Something must replace the owner's approval that the owner can trust.

## Decision

A bug's pull request merges without the owner when the proof holds:

1. **Red:** the branch's first commit adds tests and nothing else; the
   repository's CI fails on it, and every failing test is one it added.
2. **Green:** later commits fix the code; CI passes on the head. The fix may
   not change or delete a test the first commit added; the daemon rejects a
   diff that does.
3. The pull request goes through the merge queue (ADR-0004).

The owner is asked only on an exception (SYS-8): the bug cannot be
reproduced, CI stays red after one retry, the fix touches a `never:` path, or
a step exceeds its budget. This applies to the demo project only until the
owner widens it per repository.

## Consequences

- Both proofs are CI runs on the pull request's own commits: visible on
  GitHub, independent of what the agent reports.
- The proof shows that a new test failed and then passed; it cannot show
  that the test captures the reported bug. A wrong test leads to a wrong fix
  that the owner sees only after the merge. Accepted for the demo project.
- The repository's CI must report per-test results the daemon can read (JUnit
  XML as an artefact).
- AGENTS.md's "no script merges on its own" holds: this ADR is the merge
  policy the owner approved, for the demo project only.
