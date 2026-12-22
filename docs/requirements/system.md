# System requirements

IDs are stable: never renumbered, deprecated instead. v1's requirements are
cited as `v1 SYS-n`. Values marked `ASSUMPTION` are not confirmed by the owner.

## G1: a bug fixes itself

From [the G1 design](../design/G1-a-bug-fixes-itself.md), 2026-12-22. The
owner chose every recommended answer; SYS-1 to SYS-15 are approved when the
design PR merges. Decisions: ADR-0001 to ADR-0004.

### SYS-1 Bug intake

WHEN an issue labelled `bug` is opened on a registered repository, THE SYSTEM
SHALL record it as a bug within 2 minutes (`ASSUMPTION`: polling every 30 s).

### SYS-2 Reproduce

WHEN a bug is recorded, THE SYSTEM SHALL run a reproduce step that pushes a
branch `bug/<issue>` whose first commit adds tests and changes nothing else.

### SYS-3 Red proof

WHEN the reproduce commit is pushed, THE SYSTEM SHALL accept it only if the
repository's CI fails on it and every failing test is one the commit added.

### SYS-4 Fix

WHEN the red proof holds, THE SYSTEM SHALL run a fix step that adds commits on
the branch and SHALL reject a fix that changes or deletes a test the
reproduce commit added.

### SYS-5 Green proof and pull request

WHEN CI passes on the fix's head, THE SYSTEM SHALL open a pull request that
links the issue and both CI runs, and SHALL put it into the merge queue.

### SYS-6 Merge queue

THE SYSTEM SHALL merge queued pull requests of one repository one at a time:
bring the branch up to date with `main`, wait for CI on the new head, merge
with a merge commit. WHEN CI fails after the update, THE SYSTEM SHALL return
the bug to the fix step once with the failure output, and then raise an
exception.

### SYS-7 Done

WHEN the pull request is merged and CI on `main` passes, THE SYSTEM SHALL
close the issue with a link to the merge commit and mark the bug done.

### SYS-8 Exceptions

WHEN a step cannot reproduce the bug, CI stays red after one retry, a fix
touches a `never:` path or a step exceeds its budget, THE SYSTEM SHALL stop
the bug and raise an Inbox item that says what happened and what the owner
can do.

### SYS-9 Rerun only with new input

THE SYSTEM SHALL refuse to rerun a step with the same input as a failed run;
new input is failure output, an owner answer or a changed `main`.

### SYS-10 Inbox

THE SYSTEM SHALL list open Inbox items in the `b42` CLI and in a TUI pane, let
the owner answer one with one of its options, and accept exactly one answer
per item when several are given at the same time.

### SYS-11 Inbox in herdr

WHEN an Inbox item is raised, THE SYSTEM SHALL show a herdr toast, and
`prefix+i` SHALL open the Inbox as an overlay in the active herdr session.

### SYS-12 Live state

THE SYSTEM SHALL keep all live state (bugs, steps, runs, queue, Inbox) in
Postgres, written by the daemon only, and SHALL commit no status to git.

### SYS-13 Demo reset

WHEN the owner runs `b42 demo reset`, THE SYSTEM SHALL put the demo
repository's `main` back to its `baseline` tag, close its open pull requests
and bug issues, delete its other branches and remove its live state.

### SYS-14 Restart

WHEN the daemon starts after a crash, THE SYSTEM SHALL resume or fail each
step and queue entry that was in flight, and SHALL not merge a pull request
twice. WHEN herdr restarts, THE SYSTEM SHALL reopen its panes.

### SYS-15 Cost per run

THE SYSTEM SHALL record per step run its model, tokens and plan usage from the
transcript, and its wall time.
