# ADR-0006: T1 and T2 are answered in the Inbox, with a note

- Status: accepted (owner, 2026-12-23, G2 design Q3)
- Requirements: [SYS-19](../../requirements/system.md#sys-19-t1-intent),
  [SYS-20](../../requirements/system.md#sys-20-answer-with-a-note),
  [SYS-23](../../requirements/system.md#sys-23-t2-cut-and-its-auto-pass)

## Context

The Inbox (SYS-10) already has the item kinds `intent` and `cut`, but an
answer is only one of fixed options, with no text. Sending a draft back is
useless without saying why, and SYS-9 refuses a rerun without new input.

## Decision

T1 and T2 are Inbox items with the options `approve`, `send back` and `drop`.
An answer can carry a free-text note, and `send back` requires one. The item
links to the design pull request for reading. GitHub reviews on the pull
request are not read.

## Consequences

- The Inbox store gets a note column, and the CLI and TUI need a way to type
  one.
- One place to answer, the same as for exceptions. A comment written next to
  the text on GitHub does nothing; the owner has to copy it into the note.
- The note is the rerun's new input (SYS-9), so a send-back never repeats a
  run unchanged.
