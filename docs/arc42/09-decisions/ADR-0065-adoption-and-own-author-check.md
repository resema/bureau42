# ADR-0065: Adoption comes with its own author check

- Status: proposed (ASSUMPTION until the owner approves the design)
- Requirements: StR-81, StR-82; SYS-150 to SYS-157; exception to SYS-1, SYS-16
- ASSUMPTION: everything below; the owner asked for the command, owner only,
  and for a later edit by others to count (issue #209)
- Replaces [ADR-0064](ADR-0064-adoption-intake-only-and-started-bugs.md) as a
  whole, and one consequence of
  [ADR-0001](ADR-0001-bugs-enter-as-github-issues.md), see below
- Decisions 1 to 7 keep the numbers they have in ADR-0064

## Context

ADR-0001 says: "Anyone who can open an issue on the repository can start the
lane; the label is the trigger." That is still what the code does: intake takes
every open issue with the label. It stops holding with this feature.

Issue #209 and ADR-0064 took an author check from PR #207 (issue #183) as
given. PR #207 is not on the default branch, and its code was not read. So
nothing here rests on it: this feature adds the author check, the "left alone"
Inbox item and what keeps that item told once. The owner also wants to take
such an issue on, one at a time.

## Decision

1. **The label alone is not enough.** A `bug` or `feature` issue is recorded
   only if the owner wrote it and nobody else changed its title or body, or if
   the owner adopted it and nobody else changed them since. This replaces the
   quoted sentence of ADR-0001; the rest of ADR-0001 stands. The owner is the
   owner part of `owner/name`.
2. **An adoption is a row in Postgres**, written only by `b42 adopt`: the
   repository, the issue number, the title and body taken, and the time of the
   newest change GitHub showed with that text. Nothing on GitHub adopts.
3. **An adoption holds** while no change later than that time is by anyone but
   the owner. If the owner made no later change either, the current title and
   body must also equal the stored ones.
4. **Times and authors come from GitHub**, in the same answer as the text.
   The host's clock is not compared with them.
5. **The rule is for intake only.** Both lanes apply it to the very text they
   record. A history that cannot be read completely, or a change whose author
   GitHub does not name, counts as a change by someone else.
6. **Open is not accepted.** The listing that the monitor and Accept use holds
   every open `bug` issue, accepted or not. Intake of bugs has its own call.
7. **Recorded work keeps its copy once a step takes it.** Steps read the stored
   title and body, not the issue.
   - A feature: the text is fixed once the feature is claimed (`started_at`).
   - A bug: the lane sets a new mark, `bugs.text_taken_at`, and reads title and
     body back in one statement, before it builds the reproduce prompt. If the
     run then fails and the bug has no row in `step_runs`, it clears the mark.
   - `b42 adopt` replaces a bug's copy only while the state is `recorded` and
     the mark is empty, in one statement, so it cannot slip between the two.
8. **A later edit does not stop recorded work.** When someone else edits the
   issue of a recorded feature or bug, the stored copy stays as it is, and the
   work goes on with it, started or not. Intake tells the owner as for any
   issue it does not accept, and the item says that the work keeps its recorded
   text. Only `b42 adopt` replaces the copy, within decision 7.
9. **The owner is told once.** One Inbox item per repository and issue, naming
   `b42 adopt <issue>`. A stored mark keeps it from being raised again, also
   after the owner answered it. An adoption, or an intake that accepts the
   issue, closes an open item and clears the mark.

## Alternatives

- **Wait for PR #207 and build on it.** This feature could not be built until
  another change lands, on code nobody here has read.
- **A label or comment on the issue.** Others, and a step with a GitHub login,
  could set it.
- **Open a new issue with the same text.** Needs no new rule, but loses the
  author's thread and the link a fix closes.
- **Compare the text only.** It cannot let the owner's own later edit pass, and
  misses a change that was taken back.
- **Compare times only.** Times have whole seconds, so a change in the second
  of the adoption would pass.
- **A bug has started once `step_runs` has a row.** The row is written after
  the prompt is built and the repository cloned. A command in that gap would
  see no run and replace the text the step already holds.
- **Refuse `b42 adopt` while a lane runs a step.** A step is long, and the lock
  does not say which bug it is for.
- **Stop or drop recorded work when its issue is edited.** A stranger could
  then stop the owner's work by editing. The stored text is already accepted.

## Consequences

- If PR #207 lands first, its check and its item are merged with these, so
  that there is one of each. Its filter must not sit in the shared listing.
- A stranger's change ends the adoption even if it is undone, or the owner
  edits afterwards. Adopting again is the way back.
- What the author changes between the owner's reading and the command is
  adopted. The command prints what it took; a bug may start before it is read.
- There is no command to take an adoption back.
- A marker in an adopted body counts like one in the owner's (SYS-54).
- The monitor and Accept also see the marker in an issue that is not accepted.
  They open no second issue beside it, and Accept waits until it is closed, or
  adopted and fixed. They hand none of its text to a step.
- A daemon that dies between the mark and the run leaves the bug's text fixed
  although no step ran.
- One migration adds the adoptions, the mark of a taken text and the mark of a
  told issue. It sets the first mark for every bug that has a run or is past
  `recorded`.
- Work recorded before this feature is built is not checked again. An issue of
  such work that the rule does not accept raises one item.
- The rule limits what bureau42 hands to a step. It does not stop a step from
  reading the issue on GitHub itself (arc42 3).
