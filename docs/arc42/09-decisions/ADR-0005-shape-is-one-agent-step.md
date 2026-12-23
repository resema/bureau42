# ADR-0005: Shape is one agent step, not a conversation

- Status: accepted (owner, 2026-12-23, G2 design Q2)
- Requirements: [SYS-17](../../requirements/system.md#sys-17-shape),
  [SYS-18](../../requirements/system.md#sys-18-runnable-acceptance-demo),
  [SYS-26](../../requirements/system.md#sys-26-two-touches)

## Context

The proposal (Part 4.2) calls Shape "one step, one conversation". G2's demo
promises two owner touches per feature. A conversation with the owner is a
touch of its own, and v1's owner meta-sessions were about 38 % of its spend
(Part 4.4).

## Decision

Shape is one agent step in a container, with no chat. It drafts the vision,
StR, SYS and the acceptance demo from the feature issue alone. What it cannot
know, it marks `ASSUMPTION` and lists at the top. The owner corrects the
draft at T1, by approving it or sending it back with a note (ADR-0006).

## Consequences

- First drafts are weaker than drafts written in a session with the owner.
  T1's send-back is the correction loop, and each send-back is another touch.
- The owner's effort sits in reading one draft, not in a live session.
- Shape cannot ask questions before T1. A question it would ask becomes an
  `ASSUMPTION` line instead.
