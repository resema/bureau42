# A step's question reaches the owner as an Inbox item

When a step ends with a question for the owner, the owner gets it in the Inbox,
word for word, and answers it there. The bug, feature or story that asked waits
for the answer, and the next step reads it in the handoff. Nobody has to read
handoffs to find a question, or edit the database to pass an answer on.

Serves: StR-71, StR-72
Reuses: SYS-9, SYS-10, SYS-11, SYS-12, SYS-20, SYS-30, SYS-32

## Assumptions

Decisions this changes, for the owner to approve at T1:

- ASSUMPTION: Shape asks no marked question. [ADR-0005][adr5] stays: what
  Shape would ask before T1 is an `ASSUMPTION` line, and T1 corrects it.
- ASSUMPTION: this feature widens [ADR-0002][adr2]. Besides the exceptions it
  lists, a marked question also asks the owner and holds the bug.
- ASSUMPTION: this feature narrows SYS-26, SYS-43 and SYS-56. A `question` item
  is allowed beyond the two items of SYS-26, and as an owner touch where
  SYS-43 and SYS-56 allow one only for an exception (SYS-145).

[adr2]: ../../arc42/09-decisions/ADR-0002-a-bug-merges-on-its-ci-proof.md
[adr5]: ../../arc42/09-decisions/ADR-0005-shape-is-one-agent-step.md

What marks a question:

- ASSUMPTION: a question for the owner is a list item in `## Next` of the
  handoff that starts with `QUESTION:`. It runs to the next list item, blank
  line or heading. The handoff keeps its four sections (SYS-32).
- ASSUMPTION: a question written any other way raises nothing. bureau42 does not
  guess from free text, so every step that writes a handoff, Shape excepted, is
  told the marker. Notes to the owner without it stay notes, and so does
  anything in a Shape handoff.
- ASSUMPTION: each marked question is one Inbox item of a new kind `question`.
- ASSUMPTION: only a handoff that bureau42 accepts raises questions. A rejected
  or failed run raises what it raises today, and its handoff is not searched.
- ASSUMPTION: handoffs written before this feature is deployed raise nothing.

What waits:

- ASSUMPTION: "the next step" covers every later agent step of that work and the
  merge of its pull request, so nothing merges past an open question. Waiting
  for CI goes on.
- ASSUMPTION: T1 and T2 are raised only after the questions before them are
  answered, and T2 does not pass by itself while one is open. Before T1 only a
  step other than Shape can have asked.
- ASSUMPTION: a question of a story holds that story only. Other stories go on;
  those that come `after` it wait as they do today (SYS-37). A held story takes
  no place of the story cap.
- ASSUMPTION: a held feature keeps its place in `now` (SYS-83).
- ASSUMPTION: a question from a last step (Accept) holds the merge of its pull
  request, although no agent step follows.

The answer:

- ASSUMPTION: the item has one option, `answer`, which needs a note; the note is
  the answer. It is given with the Inbox as it is, in the pane or with
  `b42 inbox answer <id> answer --note "<text>"`.
- ASSUMPTION: the daemon writes question and answer into `## Owner answers` of
  the asking handoff, replacing a lone `none`, commits that to the branch,
  updates its stored copy and the pull request's brief (SYS-32), and gives the
  answer to the next step's prompt.
- ASSUMPTION: a question in a handoff that was never committed (a Test step
  ending `satisfied`, SYS-35) has its answer in the stored copy only.
- ASSUMPTION: only the owner answers a question. The auto mode of #179, which
  answers while the owner is away, leaves every `question` item open, so the
  work waits for the owner.
- ASSUMPTION: an unanswered question is reported by `b42 stuck` after 10 minutes
  like any Inbox item (SYS-72).
- ASSUMPTION: the owner cannot drop the work from the question item; dropping
  stays where it is today.
- ASSUMPTION: the reports do not count questions as exceptions.

## Acceptance demo

Scenario: a question reaches the Inbox

- Given a bug whose Reproduce handoff asks `QUESTION: Keep or drop the rows?`
- When the daemon accepts the Reproduce step
- Then `b42 inbox list` shows one item with `Keep or drop the rows?`

Scenario: the next step waits

- Given that bug with its red proof holding and the question unanswered
- When the daemon makes several passes
- Then no Fix run starts

Scenario: the answer reaches the next step

- Given that bug waiting on its question
- When the owner runs `b42 inbox answer <id> answer --note "Keep them."`
- Then Fix starts, and its Reproduce handoff has `Keep them.` under
  `## Owner answers`

Scenario: two questions

- Given a handoff with two `QUESTION:` items
- When the owner answers only one of them
- Then the next step still does not start

Scenario: Shape asks nothing

- Given a feature whose Shape handoff has a `QUESTION:` item
- When Shape and Check succeed
- Then the Inbox has the `intent` item and no `question` item

Scenario: one story asks

- Given two independent stories, and the Test handoff of one asks a question
- When the daemon makes several passes
- Then the other story builds, and the asking one has no Build run

Scenario: no question

- Given a handoff whose `## Next` has notes and no `QUESTION:` item
- When the step is accepted
- Then no `question` item is raised and the next step starts
