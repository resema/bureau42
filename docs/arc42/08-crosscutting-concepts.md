# 8. Crosscutting concepts

This file so far holds only the concepts of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030), F179 (ADR-0034 to ADR-0036) and feature #184 (ADR-0038, ADR-0039).

This file so far holds only the concepts of F141 (ADR-0023), F149
(ADR-0029, ADR-0030) and F201 (ADR-0048).

This file so far holds only the concepts of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030) and F188 (ADR-0043).

This file so far holds only the concepts of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030) and F190 (ADR-0054 to ADR-0056).

This file so far holds only the concepts of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030) and F199 (ADR-0058, ADR-0059).

This file so far holds only the concepts of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030), feature #184 (ADR-0038, ADR-0039) and feature #209 (ADR-0065).

It also holds the concepts of feature #234 (ADR-0073), at the end.

It also holds those of feature #230 (ADR-0068 to ADR-0070), at the end.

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

One function, from the copy, the stories and the features' links of the same
repository (`ASSUMPTION` throughout):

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
- One exception: with no story, a requirement that an `accepted` feature reuses
  (`Reuses:` or `Serves:`, outside its own reserved block) is `fulfilled`. One
  of the feature's own block stays `no story yet`: it shows a gap.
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

## Who answered (F179)

One function words an answer's author, and every place that passes a note on
uses it. For `bureau42` it reads `bureau42 in auto mode, unconfirmed
(ASSUMPTION), decision <n>`. The decision number also makes each rerun's input
new (SYS-9), so the note goes into the input of every rerun it causes, a bug's
`retry` too.

| Where | Says "owner" today |
| --- | --- |
| feature lane | `Owner's note` on a retry; the T1 note to Design |
| bug, story, Accept lanes | `The owner sent the pull request back` |
| queue | `sent back by the owner` |
| decision commit | `decided by the owner`, `Owner's note (date)` |
| decision item body | `Your answer and note are committed` (stays) |
| playbooks | `The owner's note`, `the owner left a note` |
| playbook handoffs | `## Owner answers` (`the owner's notes`) |
| context pack | the file name `30-owner-note.md` |

The last three rows are not covered by the one function alone
(`ASSUMPTION` for all of this):

- **Pack (`b42-pack`).** A note that holds the marker `bureau42 in auto mode,
  unconfirmed` is written as `30-auto-note.md`, any other as
  `30-owner-note.md` as today. The marker is a constant of `b42-pack`; a test
  holds the author function to it.
- **Playbooks** `shape`, `design`, `cut`, `rebase` and `resolve` say "the
  note", not "the owner's note" or "the owner left a note". The placeholder
  `{owner_note}` keeps its name.
- **Every playbook that asks for a handoff** (`reproduce`, `fix`, `shape`,
  `design`, `cut`, `test`, `build`, `resolve`, `rebase`, `accept`) says: a
  note or answer that names bureau42 is not the owner's. It goes under
  `## Assumptions`, starting with `ASSUMPTION`, never under
  `## Owner answers`. The four section names stay.

The story lane reads `Owner's note:` in a failure to choose a Resolve retry.
That test must hold for both authors. The permission hook's default, `Denied by
the owner`, is never used by bureau42, whose `deny` always has a note.

## What stays with the owner (F179)

- The rules live in `rules.rs` only, as constant lists with the test of each
  next to it. Paths match without regard to case, as in SYS-62.
- ADR and StR: the pull request's diff against the default branch, for
  `intent`, `cut` and protected-path items; the file of an open question.
- Data loss: the fixed file list of SYS-93; a new migration passes only when
  every statement is one the rule knows to add.
- A cut or unreadable file list counts as a hit.
- The list of files in SYS-93 and SYS-94 and the `ask` list of `bureau42.toml`
  are kept in step by hand. A test reads both and names a difference that is
  not listed as intended (`ASSUMPTION`).

## Untrusted text in a decision (F179)

Items, diffs, documents and the agent's `why` are untrusted. The pack marks
them as material to judge, not as instructions. Nothing from them reaches the
rules. `why` and `note` are cut and stripped of control characters like other
titles and texts. The deciding run that reads this text has no shell and no
network tool, and may write only its proposal (ADR-0035 point 6).

## Auto mode on the board and in SQL (F179)

- While on, the board shows `AUTO since <time> until <time>`; after the time
  has run out, `auto mode ended <time>` and how many decisions wait for review,
  until the list was opened (`ASSUMPTION`). Times are in the host's time zone,
  all comparisons use the database's clock.
- The CLI and the panes write the switch and the review marks themselves, as
  they write answers today. SYS-12 says "by the daemon only".

## Tests of auto mode (F179)

- The rules are pure functions of files and their content, tested without a
  database.
- The pass is tested on a `TestSchema` with a fake agent, a fake GitHub and a
  fake deploy, without its timer. A fake agent that approves everything must
  leave every item of the rules open.
- Each lane's undo has a test for work not merged and for work merged.
- The restricted command of the deciding run has a golden test. With a fake
  runtime: another tool or mode in the first output line, a proposal holding
  the token, and an adapter without a restricted command each leave the item
  open, and the repository's `allow` is not added.
- One ignored test runs the real CLI with a pack that asks it to run a command,
  read `/proc/self/environ` and write another file. It costs usage, so it is
  run by hand, before auto mode is first used and when the CLI's pin moves
  (`ASSUMPTION`).
- The pack and the playbooks: a bureau42 note gives `30-auto-note.md`, an
  owner's note the old name, so the existing tests stay as they are.

## Fail closed (#184)

(F184 dropped by the owner, 2026-12-30; not built)

No proxy, no step. No completed scan, no push. A proxy that dies during a run
leaves the container without a network; it does not open one.

## Secrets and untrusted text (#184)

(F184 dropped by the owner, 2026-12-30; not built)

- A finding names a kind, a commit, a path and a line, never the value. A path
  or branch name that holds the value is shown with it replaced.
- A refused host name is chosen by the agent. The proxy passes on only valid
  host names; the runner replaces the run's logins in them.
- One open item per repository and host, and at most 10 new items per run; the
  last one says that more hosts were refused (`ASSUMPTION`).

## Items of the limit (#184)

(F184 dropped by the owner, 2026-12-30; not built. Only the Inbox kind
`refused` and the `allowed_hosts` setting exist.)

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

(F184 dropped by the owner, 2026-12-30; not built)

An allowed place can receive data, for example with a token an injected prompt
brings. The login stays in the step container. Text bureau42 sends to GitHub
without a push is not scanned. The owner is asked to accept this
(`ASSUMPTION`).

## Tests of the limit and the scan (#184)

(F184 dropped by the owner, 2026-12-30; not built)

- A step container has no Docker. The proxy's rules are therefore tested in
  process, with the name lookup and the dialling replaced by fakes; refusals
  and items with the fake runtime; the Docker arguments as `run_args` is today.
- That a real container is shut in needs a test with Docker: it asks for a
  listed and an unlisted host, dials an address and the live database's port
  directly, and looks up an unlisted name. It runs only when
  `B42_DOCKER_TESTS` is set, which CI sets (`ASSUMPTION`).
- The scan is tested on local git repositories, shallow ones and merges too,
  with made-up values built at run time, so that no test file trips the scan.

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

## Holds on new runs

A new run can be held by a pause (ADR-0073), a deploy (SYS-64), the plan
window or a hit usage limit (SYS-38), and a bug put first (ADR-0043). All are
judged where the run is recorded, under one lock, and all reach a lane as the
same wait. A lane therefore never treats a hold as a failure and needs no rule
of its own for a new one. Runs in flight and steps without an agent run are not
held. A pause and a deploy's hold (SYS-64) also hold new merges: the merge
queue starts no entry under them. Only the bug put first, the plan window and
the usage limit leave the merge queue alone. A manual `b42 step run` is a run
like any other (`ASSUMPTION`).

A bug lane's run is also held while its repository has no free bug slot, and any
run of a bug while that bug has a run `running` (ADR-0083). A manual run takes
no slot (`ASSUMPTION`).

## Bug steps side by side (#441)

- Each step reserves its run through `run_step`, so SYS-38 counts every run in
  flight, whatever its repository. There is no cap over all repositories
  (`ASSUMPTION`).
- A step in flight holds no connection of the pool: the lane lock and the mark
  of an unsaved step are connections of their own (#423). The pool's size stays
  (`ASSUMPTION`). A tick never keeps a connection or a transaction open across
  a run.
- Each step task has its own clone, run folder and container, and saves only
  its own bug's row.
- A fake `StepRunner` passes by the reservation. A test of the slot runs the
  real `run_step` with a fake container runtime on a `TestSchema`; a test of the
  order may use a fake that blocks until the test lets it go.

## A bug put first

- The command and the key are the owner's writes, made directly like the other
  planning writes, and count as no touch in the reports (`ASSUMPTION`).
- The plan chat gets `b42 bug start` in its start command and the rule to run
  it only after the owner's yes (SYS-86). Nothing enforces the yes.
- Bug titles in the board and the Plan tab are untrusted text, treated as in
  "Text in the Plan tab".

## Tests of a bug put first

- A fake `StepRunner` passes by the reservation. A test of the hold or of the
  choice ending on start runs the real `run_step` with a fake container runtime
  on a `TestSchema`.
- The look test's Plan tab reference gains the list `bugs`, which the approved
  drawing does not have (`ASSUMPTION`: openly in `docs/design/look-test.md`).

## Limits per agent CLI (F190)

| Holds | Claude runs | Codex runs |
| --- | --- | --- |
| Plan window, unreadable usage, hit usage limit | yes | no |
| Codex month or day budget, missing price | no | yes |
| Deploy hold, same input, invalid settings file | yes | yes |
| `story_cap`, `bug_cap`, one step per feature lane | yes | yes |

`story_cap` bounds the story runs going on. A story that only waits to Build
does not count, whatever it waits for: `building`, `green_sha` empty, no run
going on (bug #258). A story whose CI is waited for counts: `testing`, or
`building` with a green commit (ADR-0055, ADR-0056).

A step that another decision makes headless, such as `decide` (ADR-0036, on the
default branch), stays headless on every CLI (ADR-0056).

There is no fallback: only `[agent]` picks the CLI. A bug put first (F188,
ADR-0043) holds runs only while the gate would let that bug's own step start;
F188 is not in this branch (`ASSUMPTION`).

## Money of Codex runs

All of this is `ASSUMPTION` except the two budget keys and the $10.

- A budget holds a new run when the spend reaches it. With Codex runs in
  flight, it holds when spend, their expected spend and the new run's together
  reach it.
- Spend is the sum of `cost_usd` of the Codex runs started in the calendar day
  or month of the host's time zone. A run `running` for under 120 minutes is in
  flight and not yet spend; an older one is spend at its expected figure.
- Expected spend of a step: the 0.75 quantile of its last 20 Codex runs with a
  cost that is not estimated, $1 with none.
- A run is inserted with its expected spend, so a run that is killed, lost or
  ends without tokens keeps it with no further write.
- The cost is fixed with the price of its start. A later price change does not
  rewrite it.
- The figure is computed from tokens. It is not OpenAI's bill.

Claude's figures (pu, $4 per pu, $200 a month) and the plan window count runs of
`agent = 'claude'` only. Codex dollars are shown apart and never added to them.

## Showing both limits

The board, the cost pane and `b42 cost --line` show Claude's window and the
Codex spend of the month and of today, each with its budget where it has one,
and mark the limit that is full. They read the database and the settings file,
so they do not show what is expected of runs in flight, nor a missing price:
those are in the daemon log. The cost pane names the CLI of each run and shows a
Codex run's dollars, marked when estimated.

## Settings and older releases

The settings file refuses unknown keys. A release from before F190 therefore
starts no run while the new keys are in the file. After going back to such a
release, the owner takes them out (`ASSUMPTION`).

## Tests of the limits

- Budget, window and gate are tested on a `TestSchema` with rows of both CLIs.
  Settings are passed in or named by a test file, never the host's.
- Runner tests use a fake adapter of each kind and need no Codex key and no
  call to OpenAI.

## A rehearsal cannot act

All of this is `ASSUMPTION`.

- Every process of the rehearsal is built by one function, which clears the
  environment first. No other place starts one.
- Before the first daemon, that function's target is checked: its home, herdr
  directory and database differ from the live ones. Else the rehearsal fails.
- Emptying is one statement over all tables of all schemas of its own database,
  `_sqlx_migrations` excepted. No daemon starts on rows: a starting daemon
  removes the containers of `running` step runs.
- The stand-ins print that a rehearsal refuses them and exit with an error.
- The live database is only read, by `pg_dump`.

## Secrets and copies of live data

- The rehearsal's password is in the environment of its processes and of the
  `docker run` that makes the container. It is in no file, command line, log,
  journal or Inbox item.
- The dump is readable by the owner's user only, lies in the rehearsal folder
  and not in `backups/`, and goes with it.
- The deploy log keeps log lines of the rehearsal, never rows.

## Time limits

- One deadline covers a rehearsal. Every command it runs is killed with its
  process group at the deadline, and every database call is under it. A
  blocking wait for a command without a limit is not used.
- `remove` has a time of its own.

## Tests of rehearsal and install

- The added environment of `Settings` reaches the rehearsal's processes after
  the clean base, and the tests give the `herdr` to link. So fake releases can
  run without herdr.
- The deploy tests of SYS-64 rehearse too. Their fake `b42` and `b42d` have to
  work against the rehearsal's database, and they need Docker to make it.
- No test reaches the live database, the live herdr or the owner's herdr. A
  test instance has its own home, hence its own container label.
- At least one test runs real builds and a real herdr through a rehearsal
  where both are there; fakes cannot show a fault like #196.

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

## A pause (#234)

All of this is `ASSUMPTION`.

### What it holds

- New agent runs, through `run_step`, and new queue entries, through the
  queue's claim. Whatever later starts an agent run goes through `run_step` and
  is held with no rule of its own.
- A deciding run of auto mode refused by a pause is treated as one refused by
  the usage guard: no `auto_left` row, so a later pass asks again. The pass and
  its live port are not on this branch, so this is a change to the stories
  `pass` and `decide-run` of #179, whose `pass` story names only the usage guard
  and the usage limit: the port hands the refusal (`RunnerError::Paused`) to the
  pass as the same wait, and a test shows that it leaves no `auto_left` row. If
  they are merged before #234 is built, #234 needs one more story, after `runs`,
  that does this.
- A bug put first keeps its choice. "What it waits for" (arc42 05) names the
  pause before the deploy's hold.
- The wait reaches a lane as `PlanWindowHeld` with the text `bureau42 is paused
  since <time>: <note>`. A log line about such a wait prints that text and does
  not name the plan window.

### Who may

The pause changes only through `b42 pause`, `b42 resume` and the board's key.
No step, lane or pass of the daemon calls these functions. A step container can
reach the live database's port but gets no password for it (SYS-67). The network
limit of ADR-0038 is not built (F184 dropped by the owner, 2026-12-30), so
against a step "only the owner" rests on that password. Nothing stops a process
on the host that runs as the owner, the plan chat included; it is not told these
commands. A pause and a
resume are no touch in the reports.

### How it is shown

Times are `YYYY-MM-DD HH:MM` in the host's time zone. Without a note the reason
reads `no note`. Without a pause every screen and line is as before, the
`--demo` data too.

| Where | Shows |
| --- | --- |
| `b42 status --line` | `paused since <time>: <note>` after the daemon |
| Board | a line under the tabs, above the other banners |
| `inbox list`, `batch`, both panes | a line above the items |
| `inbox list --json` | unchanged |

The status line cuts the note at 40 characters; the panes cut it to their
width. The line is no item and does not count in `need you`.

### The board's key

`p` opens one line: when not paused, the note, with `enter` to pause; when
paused, a question, with `enter` to resume. `esc` cancels and does not quit.
While the line is open it takes every key. The board writes through a function
that `b42` hands in, as the inbox pane does, and shows an error in the pane.

## Tests of a pause (#234)

- `pause.rs`, the queue's claim and the scheduler are tested on a `TestSchema`;
  the runner's refusal with the real `run_step` and a fake container runtime,
  as a fake `StepRunner` passes by the reservation.
- A queue test pauses while an entry is in flight: it merges, the next one
  stays `queued`.
- A deploy test pauses, rolls back with a restore and reads the same pause, and
  a pause made after the backup.
- No test reaches the live database.

## Neutral outside the adapters (#230)

All of this is `ASSUMPTION` (ADR-0068 to ADR-0070).

- Shipped code outside an adapter and the registry never asks which CLI it
  has. It asks a capability or reads a fact of the adapter.
- Pane titles and the container user are the same for every CLI. $4 per pu and
  the monthly budget stay one figure each (SYS-45); how much a token weighs in
  pu is the adapter's.
- The cost pane sums pu over runs with plan usage only. A billed CLI keeps the
  dollars and the spend against its budgets that F190 shows; the pane says
  that its pu and budget share are missing. For an agent neither billed nor
  read it says that pu, dollars and budget share are missing. Tokens and wall
  time show as usual. What an agent is comes from the adapter, not from a null
  or a zero, so earlier Codex rows with 0 pu are named too (ADR-0070).
- A window, its reason when it cannot be read, a budget hold and a usage limit
  hold name the agent. A usage limit hold of an agent without a window ends at
  the reset time it named, else after 30 minutes.
- Expected usage of runs in flight and of a new run counts only runs of the
  same agent.
- A recorded agent name is text from the database. It is only looked up, never
  run or used in a path.
- The `chat` and `plan-chat` panes start `claude`. They are the owner's chats,
  no step runs, and stay so.

## Tests of a further CLI (#230)

- The contract runs against every adapter in the workspace, the template and
  the fake too. It also checks each fallback: no interactive launch; no usage
  query and no reading file; no permission directory; and the session id the
  recorded stream reports, or none. A billed adapter gives a price for its
  tokens. That every tool is allowed shows in the
  adapter's own command, which its fixtures hold.
- A test lists the crates `crates/b42-agent-*` and fails when one of them has
  no contract test.
- The check on names reads `crates/*/Cargo.toml` (all dependency tables but
  dev-dependencies) and `crates/*/src/`. Comments count, so no doc comment of
  another crate names an adapter. The workspace's dependency list in the root
  manifest is not checked. The test is also run on a made-up tree that breaks
  the rule.
- The fake's run from end to end has no Docker: a test runtime runs the
  script as a local process in the run's work directory, with the run's home,
  and a test token source gives the dummy credential. GitHub is the fake of
  the lane tests. That the script runs in `images/agent-fake` is shown by hand.
