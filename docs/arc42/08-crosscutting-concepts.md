# 8. Crosscutting concepts

This file so far holds only the concepts of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030), feature #184 (ADR-0038, ADR-0039) and feature #209 (ADR-0065).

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

## Fail closed (#184)

No proxy, no step. No completed scan, no push. A proxy that dies during a run
leaves the container without a network; it does not open one.

## Secrets and untrusted text (#184)

- A finding names a kind, a commit, a path and a line, never the value. A path
  or branch name that holds the value is shown with it replaced.
- A refused host name is chosen by the agent. The proxy passes on only valid
  host names; the runner replaces the run's logins in them.
- One open item per repository and host, and at most 10 new items per run; the
  last one says that more hosts were refused (`ASSUMPTION`).

## Items of the limit (#184)

- A refused connection is an item of the new kind `refused` with the one
  answer `ok`, which changes nothing. Its subject names the repository, not a
  feature or bug, so it counts as no touch in the reports (`ASSUMPTION`).
- Its body names host, port, repository, step and run, and gives the line that
  allows the host: an entry of `allowed_hosts`. For a port other than 443 or a
  refused address it says that the list cannot allow it. SYS-30 says an item
  sends the owner to no file; here the file is where they act, not where they
  read (`ASSUMPTION`).
- The observer treats it like any open item (ADR-0023).

## What the limit and the scan do not do (#184)

An allowed place can receive data, for example with a token an injected prompt
brings. The login stays in the step container. Text bureau42 sends to GitHub
without a push is not scanned. The owner is asked to accept this
(`ASSUMPTION`).

## Tests of the limit and the scan (#184)

- A step container has no Docker. The proxy's rules are therefore tested in
  process, with the name lookup and the dialling replaced by fakes; refusals
  and items with the fake runtime; the Docker arguments as `run_args` is today.
- That a real container is shut in needs a test with Docker: it asks for a
  listed and an unlisted host, dials an address and the live database's port
  directly, and looks up an unlisted name. It runs only when
  `B42_DOCKER_TESTS` is set, which CI sets (`ASSUMPTION`).
- The scan is tested on local git repositories, shallow ones and merges too,
  with made-up values built at run time, so that no test file trips the scan.

## Text from strangers (#209)

- Text of an issue reaches a step only through the stored copy of a feature or
  bug, and the copy is written only from accepted text (ADR-0065). No step
  reads comments.
- The monitor and Accept read issues that are not accepted, to find open ones
  and their markers. They pass none of that text on.
- A step and its reruns work on one text: a bug's copy is fixed when the lane
  first takes it, a feature's when it is claimed.
- What is checked is what is recorded: text, author and changes come from one
  answer of GitHub.
- Unsure means not accepted: a failed or partial read, or a change without a
  named author. A failed read raises no item and the next pass tries again.
- A change is a change of title or body, by anyone but the owner. Labels,
  comments and state are not.
- `b42 adopt` prints untrusted text. Control and invisible format characters
  are shown as escapes, line breaks stay; hidden HTML comments are printed as
  they are.
- The plan chat's start command does not name `b42 adopt`. Nothing else stops
  an agent on the owner's host from running it.

## Tests of adoption (#209)

- The rule is tested as a pure function: each author, each order of changes, a
  change in the same second as the adoption, a change undone.
- The command and intake are tested on a `TestSchema` with a fake GitHub that
  holds authors and changes. That the real answer has this shape is tested on
  recorded `gh` output.
- The bug lane is tested with a fake runner: a text replaced before reproduce
  is in the prompt; one replaced while the step runs, or before its rerun, is
  refused; a run refused without a `step_runs` row clears the mark.
- The two listings are tested: the owner's open `bug` issue that someone else
  edited is in `open_bugs` and not in `intake_bugs`; the monitor keeps its row
  open and opens no second issue; Accept does not report it as dropped.
- A recorded issue that someone else then edits is tested too: the stored copy
  stays, the work goes on, and there is one item over two passes.
