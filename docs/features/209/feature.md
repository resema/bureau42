# b42 adopt: take on an issue someone else wrote

bureau42 leaves alone an issue the repository owner did not write. With
`b42 adopt <issue>` the owner takes such an issue on: bureau42 then works on
it as on one of the owner's own, on the text the owner adopted. A later change
by someone else makes bureau42 leave it alone again.

Serves: StR-81, StR-82
Reuses: SYS-1, SYS-16, SYS-30, SYS-82

## Assumptions

What this rests on:

- ASSUMPTION: the author check of PR #207 is merged before this is built. The
  checkout this draft was written from has no such check and no
  `edited_by_others`: `crates/b42-wire/src/github.rs` there takes every open
  issue with the label. What #207 does was taken from the issue text only.

What is adopted:

- ASSUMPTION: adopting records the title and body as they are at that moment.
  The issue names the body only; the title is included because a step reads it
  too.
- ASSUMPTION: a later change of the title or body by anyone but the owner, the
  author included, ends the adoption. A later edit by the owner does not.
- ASSUMPTION: edits made before the adoption do not count against it.
- ASSUMPTION: comments are not adopted, and no step reads them.
- ASSUMPTION: adopting also works on the owner's own issue that bureau42 leaves
  alone because someone else edited it.
- ASSUMPTION: adopting covers that one issue. It does not trust its author for
  any other issue.

How the command behaves:

- ASSUMPTION: `b42 adopt <issue>` picks the repository like
  `b42 feature "<text>"` does: the one named with `--repo owner/name`, or else
  the only registered one.
- ASSUMPTION: it prints the title and the raw body it recorded, hidden HTML
  comments included and control characters made visible. It does not ask for a
  confirmation first.
- ASSUMPTION: it refuses a closed issue, a pull request and an issue it cannot
  read, and then changes nothing.
- ASSUMPTION: adopting adds no label. An issue with neither `bug` nor
  `feature` is adopted, and nothing starts until it has one; the command says
  so.
- ASSUMPTION: an adopted feature issue waits in `later` like any new idea
  (SYS-82). An adopted bug issue enters the bug lane as any bug does (SYS-1).
- ASSUMPTION: there is no command to take an adoption back.

Who the owner is:

- ASSUMPTION: "owner only" means the command on the owner's host, which has the
  live database. No comment, label or issue text adopts, and no step container
  can.
- ASSUMPTION: the plan chat is not told about this command, so that no agent
  that read a stranger's text is asked to adopt it.

Work already started:

- ASSUMPTION: when an adoption ends after bureau42 recorded the issue, it does
  what #207 does for an owner's issue that someone else edits. In every case
  no step gets the changed text.

## What no longer holds

ADR-0001 says: "Anyone who can open an issue on the repository can start the
lane; the label is the trigger." That no longer holds since the author check of
PR #207: the label starts nothing on an issue someone else wrote, until the
owner adopts it. SYS-157 states this as an exception to SYS-1 and SYS-16. The
design must record the change to ADR-0001 in an ADR.

## Acceptance demo

Scenario: the owner adopts someone else's bug

- Given an open `bug` issue by another account, which bureau42 left alone
- When the owner runs `b42 adopt <issue>`
- Then the command prints the issue's title and body
- And within 2 minutes `b42 bug list` shows the bug
- And the Inbox item about that issue is no longer open

Scenario: a later change ends the adoption

- Given an adopted issue that bureau42 has not recorded yet
- When its author changes the body before the daemon's next pass
- Then bureau42 records no work for it
- And the Inbox has one item that names the issue and `b42 adopt <issue>`

Scenario: adopting again takes the new text

- Given an adopted issue whose author changed it afterwards
- When the owner runs `b42 adopt <issue>` again
- Then bureau42 takes the issue on with the changed text

Scenario: an adopted feature still waits for release

- Given an open `feature` issue by another account
- When the owner runs `b42 adopt <issue>`
- Then `b42 feature list` shows it in `later` and no step runs for it

Scenario: a closed issue is refused

- Given a closed issue by another account
- When the owner runs `b42 adopt <issue>`
- Then the command fails, says why, and bureau42 takes nothing on
