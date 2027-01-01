# Pause and resume: the owner stops new work at once

With `b42 pause`, or from the board, the owner stops bureau42 from starting new
work, without a deploy and without touching Postgres. What runs finishes, and
nothing new starts until `b42 resume`. The board, the status line and the Inbox
say that bureau42 is paused, since when and why.

Serves: StR-101, StR-102
Reuses: SYS-12, SYS-28, SYS-64

## Assumptions

What a pause stops:

- ASSUMPTION: a pause does not stop runs in flight; stopping one stays a
  separate action (from the issue).
- ASSUMPTION: a merge-queue entry that is already `updating` or `checking` is in
  flight too and finishes, its merge included.
- ASSUMPTION: "step run" means every agent run: bug, feature, story, Check,
  Accept, Rebase, Resolve, the deciding run of auto mode and a run started by
  hand with `b42 step run`, which is refused with the reason.
- ASSUMPTION: work without an agent run goes on: intake, reading CI, opening
  pull requests, closing issues, the monitor, the observer and answering Inbox
  items. A new pull request is queued and waits there.
- ASSUMPTION: a held step is a wait, as under a deploy hold: no failure, no
  exception, no retry used up.
- ASSUMPTION: if the daemon restarts, an in-flight entry that it puts back to
  `queued` (SYS-14) waits for `resume`.
- ASSUMPTION: one pause for all repositories.
- ASSUMPTION: merging by hand on GitHub and `scripts/mergechain.sh` are not
  held.

The record and the commands:

- ASSUMPTION: "who" is the login name of the user on the host, and says whether
  the command line or the board was used.
- ASSUMPTION: `pause` while paused keeps who and since when, and replaces the
  note only if a new one is given. `resume` while not paused says so and ends
  with exit code 0.
- ASSUMPTION: the note is optional, one line; without one the reason shows as
  `no note`.
- ASSUMPTION: ended pauses are kept, with who resumed and when.
- ASSUMPTION: a pause has no end time; only the owner ends it. Auto mode never
  pauses or resumes, and its time keeps running during a pause.
- ASSUMPTION: "owner only" means a command on the host or a key on the board.
  No agent step can log in to either: it has no password (SYS-67). There is
  no password or role beyond that. The plan chat is not told to pause or
  resume.
- ASSUMPTION: `b42 demo reset` leaves a pause alone.

Deploy:

- ASSUMPTION: a deploy may run during a pause, by the owner's command or their
  `approve`; a pause holds step runs and merges, not deploys.
- ASSUMPTION: a rollback that restores the database backup carries the pause
  over as it is at that moment, not as it was at the backup.
- ASSUMPTION: a release from before this feature does not know the pause and
  ignores it. Rolling back the first deploy of this feature, or deploying an
  older commit, is not covered.

What is shown:

- ASSUMPTION: the Inbox shows the pause as a line above its items, in `b42 inbox
  list` and in the Inbox views, not as an item: there is nothing to answer, and
  it does not count as `need you`.
- ASSUMPTION: the status line says `paused since <time>: <note>`, with a long
  note cut.
- ASSUMPTION: on the board, `p` pauses or resumes after a confirmation, and the
  note can be typed there.
- ASSUMPTION: while paused, a queue entry that only waits for `resume` is not
  stuck (SYS-74), and its 30 minutes count from the resume. Runs in flight and
  unanswered items are reported as usual.
- ASSUMPTION: the weekly-guard bug is separate. This feature adds no automatic
  pause.

## Acceptance demo

Scenario: nothing new starts, what runs finishes

- Given a running step, a ready story and a queued pull request with green CI
- When the owner runs `b42 pause --note "weekly window at 98 %"`
- Then the running step finishes, and neither story nor pull request starts
- And `b42 status --line`, the board and the Inbox show paused, since when, why

Scenario: resume

- Given bureau42 is paused with a ready story and a queued pull request
- When the owner runs `b42 resume`
- Then the story's step starts and the pull request is merged
- And the board, the status line and the Inbox no longer say paused

Scenario: a deploy keeps the pause

- Given bureau42 is paused with a ready story
- When the owner runs `b42 deploy --main` and it goes live
- Then bureau42 is still paused with the same time and note
- And the story has not started

Scenario: from the board

- Given the board and a ready story
- When the owner presses `p`, types a note and confirms
- Then the board says paused with that note, and the story does not start
