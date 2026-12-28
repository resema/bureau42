# 8. Crosscutting concepts

This file so far holds only the concepts of F141 (ADR-0023), F149
(ADR-0029, ADR-0030) and F201 (ADR-0048).

## What is stuck

One place (`stuck.rs`) holds the rules and the limits as constants. A limit is
reached at that age or older. All ages come from the database's clock.

| Thing | Stuck when | `since` |
| --- | --- | --- |
| Daemon | heartbeat 2 min old or none, no deploy | last heartbeat |
| Inbox item | open 10 min, kind not `stuck` | `created_at` |
| Step run | `running` 30 min | `started_at` |
| Queue entry | `queued`, `updating`, `checking`; 30 min still | `updated_at` |

A deploy is under way while `deploy_hold.since` is at most 60 minutes old. A
step waits for an item when an open `permission` item has the subject `run
<id>`; a queue entry when the item in `ask_item_id` is open. All of this is
`ASSUMPTION` except the four limits of the issue.

## Items of the observer

- Title and body are self-contained (SYS-30): what is stuck, since when and
  what the owner can do, without pointing to GitHub or a file.
- For the daemon the advice is `b42 down`, then `b42 up`. For a step or queue
  entry the body says that the observer repairs nothing and names where it can
  be watched: the step's pane or the PRs pane (`ASSUMPTION`).
- `ok` changes nothing. An item closed by the observer gets the answer
  `cleared`, appended to its options as permission items do, and a note.

## Text on lines and titles

Titles of items and pull requests are untrusted text. Every line of `b42 stuck`
and of the observer is one line with control characters removed. No error text
holds the database password (SYS-67). Times are `YYYY-MM-DD HH:MM` in the
host's time zone.

## The database from a supervisor

- The look connects with `database_options()` and closes after each pass, so no
  connection is held against a restore or rename by `b42 deploy`, and a rotated
  password is picked up.
- The observer runs in a task of its own. Reading the Keychain and the look are
  under the 10 second limit and never delay starting or stopping `b42d`.
- A failed or slow pass changes nothing in how the daemon is supervised.
- The observer writes to the pane only, not to `daemon.log`, whose end a failed
  deploy quotes as the daemon's errors.

## Tests

- No test may reach the live database. Every test that starts `b42 supervise`
  sets `B42_DATABASE_URL` to its test database or to a closed port; the
  one-minute wait is no protection.
- The look and one pass of the observer are functions that tests call on a
  `TestSchema`, without the timer and with a fake notifier.
- `sys65_after_three_crashes_it_stops_and_says_why` expects the supervisor to
  exit. It changes to: no fourth start, the message, still running, and exit
  code 1 on a signal.

## When a requirement is fulfilled

One function, from the copy and the stories of the same repository
(`ASSUMPTION` throughout):

- Its stories are those whose `builds` names it. For a StR, those that build a
  SYS that serves it, or name it.
- A SYS serves the StR that its own entry names.
- It is fulfilled when it has at least one such story and all are `shipped` or
  `satisfied`.
- With no story it is `proposed` while the design of the feature it is from is
  not approved (T2), and `no story yet` otherwise. Not approved means a state
  before `cut-ok` (`idea`, `shaped`, `intent-ok`, `designed`, `cut`), also
  after a send-back, or `exception` raised in one of these states
  (`resume_state`). An entry that names no feature reads `no story yet`.
- It is from the feature in whose reserved block its number lies; an older
  entry names no feature.

## Planning writes

- The panes and the `b42` commands write the order, the milestones and the
  issue of a new idea themselves, as `b42 milestone` does today. SYS-12 says
  "by the daemon only"; the code already differs for milestones.
- Releasing an idea is no Inbox item and counts as no touch in the reports.
- The plan chat gets the commands and the rule in its start command. A test
  can read them there with a fake herdr; nothing enforces the rule.

## Text in the Plan tab

Issue titles, requirement titles and texts are untrusted. The panes remove
control characters and wrap or cut the text to the pane. The day in `done` is
in the host's time zone. No pane shows a date or an estimate for anything not
done.

## Tests of the roadmap

- `roadmap.rs` and the requirements pass are tested on a `TestSchema`, the
  pass with a fake code host.
- A lane test makes the start of the first feature of `next` fail before its
  Shape run, with an error other than a held plan window. The lane run ends,
  the feature has its place again and no other feature was claimed.
- A requirements test reads `proposed` for a requirement without a story in
  each state before `cut-ok`, after a send-back and in an `exception` raised
  before T2, and `no story yet` from `cut-ok` on.
- A test that expects Shape to start for a recorded feature releases it first.
  The same holds for the acceptance tests of earlier features, which the
  monitor runs daily, and for the demo after `b42 demo seed-feature`.
- The panes' `--demo` data are those of the drawing. The look test gets the
  three panes and a reference rendered from `PlanRoadmap.dc.html`; its bound
  for the tab is set anew, openly (`docs/design/look-test.md`).

## Questions to the owner

All of this is `ASSUMPTION` (F201).

### The marker

A list item (`-`, `*` or `1.`) in `## Next` whose text starts with
`QUESTION:`, in capitals. It runs to the next list item, blank line or
heading; its wrapped lines are joined with one space. Text in a fenced block
is not read. A handoff of Shape is never searched.

### The item

- Kind `question`, one option `answer`, which is refused without a note. The
  rule is in the Inbox store, so the CLI and both panes share it. The daemon
  inserts the item itself; `b42 inbox add` keeps its two-option minimum.
- Subject in the form of the lane (`bug #n`, `feature #n`,
  `feature #n story <id>`, `feature #n acceptance`), so reports find it. It
  is no exception in any count.
- The body is self-contained (SYS-30): the question word for word, the step
  and the work that asked, its title, the handoff's `## State` and `## Next`,
  and what answering does.
- Only the owner answers it. Anything that answers for an absent owner (#179)
  leaves the kind `question` alone (SYS-146).

### The answer in the file

Under `## Owner answers`, replacing a lone `none`, one block per question: a
line naming the item, then question and note in a fenced `text` block. The
fence is longer than any run of backticks inside. So the words are unchanged,
a note cannot add a section, and long lines pass the Markdown check, which
skips code blocks.

Question and note are untrusted text in a prompt and a file like any note of
the owner: they are never run or used in a path or a command.

### Tests of the questions

- The parser and the writer are pure and tested on text.
- Lane tests use the fakes: a handoff with a question, several passes, no next
  run and no queue entry; then an answer, one commit and the next run with the
  answer in its pack.
- A test answers while CI is pending and sees no commit until CI is judged.
