# 6. Runtime view

This file so far holds only the scenarios of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030), F179 (ADR-0034 to ADR-0036) and feature #184 (ADR-0038, ADR-0039).

This file so far holds only the scenarios of F141 (ADR-0023), F149
(ADR-0029, ADR-0030) and F201 (ADR-0048).

This file so far holds only the scenarios of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030) and F188 (ADR-0043).

This file so far holds only the scenarios of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030) and F190 (ADR-0054 to ADR-0056).

This file so far holds only the scenarios of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030) and F199 (ADR-0058, ADR-0059).

This file so far holds only the scenarios of F141 (ADR-0023), F149
(ADR-0029, ADR-0030), feature #184 (ADR-0038, ADR-0039) and feature #209
(ADR-0065).

It also holds the scenarios of feature #234 (ADR-0073), at the end.

It also holds those of feature #230 (ADR-0068 to ADR-0070), at the end.

## `b42 stuck`

1. Connect, read in one read only transaction, close. The whole of it has 10
   seconds (`ASSUMPTION`).
2. Print one line per stuck thing and exit 1, or print `nothing is stuck` and
   exit 0.
3. On any failure to read, print `cannot read the database: <why>` to standard
   output and exit 1.

It runs no migration and reads only tables that exist without this feature.

## One pass of the observer

The first pass is one minute after `b42 supervise` starts, then one a minute.

1. Connect anew and take one look, as `b42 stuck` does.
2. For each row of `stuck_things` whose `key` and `since` are not in the look:
   close its item if still open, and delete the row. While a deploy excuses the
   daemon, leave the `daemon` row and its item as they are (`ASSUMPTION`: an
   excused daemon has not cleared).
3. For each stuck daemon, step or queue entry that waits for no open item and
   has no row: insert the item and the row in one transaction. Then show the
   toast (SYS-11).
4. On the pane: a line for each thing that is stuck now and was not at the last
   pass, a line for each that has cleared, then the sign of life with the time
   and the number of stuck things.

The pane's comparison is kept in memory, so a new supervisor shows all that is
stuck. Which things have had an item is kept in Postgres, so it raises no
second one.

If the look fails, the pane says that the database cannot be read. Nothing is
written, nothing is called cleared, and the last comparison is kept.

## The daemon hangs, then goes on

```text
b42d            Postgres                 observer                 owner
 | beat            |                        |                       |
 x (frozen)        |                        |                       |
 |                 |<-- look (age >= 2 min) |                       |
 |                 |<-- item + row ---------|-- pane line, toast -->|
 | goes on: beat ->|                        |                       |
 |                 |<-- look (fresh) -------|                       |
 |                 |<-- close, delete row --|-- "cleared" --------->|
```

## The daemon keeps crashing

At the third crash in 10 minutes the supervisor says why, starts nothing again
and waits for a signal. The observer goes on, finds the heartbeat 2 minutes
old and raises the daemon's item. On the signal the supervisor exits with 1.

## The lane takes the next feature

One lane run per repository, under its advisory lock, as before.

1. Tick every feature that has work or waits for an answer, without the
   `idea`s that have not started.
2. While fewer features of the repository are in `now` than `feature_cap`:
   claim the first of `next` (ADR-0030) and tick it.
3. If that tick fails and the feature has no Shape run (the plan window holds
   the run, or an error before it, as when GitHub is down), undo the claim and
   claim nothing more in this run. The next lane run tries the same feature
   again.
4. Stop when `next` has none for this repository.

If `bureau42.toml` cannot be read or is invalid, nothing is claimed and the
log says why. A Shape run holds up the rest of the lane, so the next claim
waits for it, and the features behind it can still be reordered or parked.

## Release and reorder

```text
owner        pane or b42            Postgres               lane
 | p (release)    |-- rank = next value -->|                  |
 | K (earlier)    |-- swap two ranks ----->|                  |
 |                |                        |<-- claim first --|
 | p (park)       |-- if not started ----->|                  |
 |<-- "F25 has started" (no row changed) --|                  |
```

The writes of one reorder are one transaction, serialised by an advisory
lock, so two writers cannot give two features one place.

## The requirements pass

Run by `b42d` every 30 seconds, per repository (`ASSUMPTION`).

1. Read the head of the default branch. If it moved, read `system.md` and
   `stakeholder.md` there and replace the repository's rows.
2. For each feature with a design pull request that is not merged, do the same
   at the pull request's head, into the feature's rows.
3. Take what a feature fulfils from the same source: the StR of the `Serves:`
   line of its `feature.md`, the SYS of its `Reuses:` line, and the SYS in its
   reserved block that the file has. Its stories' `builds` are in Postgres.
4. Once a design pull request is merged, delete the feature's branch rows.
   Its `feature.md` is read from the default branch once, and its links are
   kept (`ASSUMPTION`).

A failed read keeps the rows as they are and stores no new head, so the next
pass tries again. A feature that was merged before F149 is read on the first
pass.

## One key in the Plan tab

1. A pane maps the key and calls the shared handler.
2. A planning key calls the same function as its command. A refusal is shown
   in that pane and nothing changes.
3. A selection, `tab` or `enter` writes `plan_view`.
4. Both panes look at `plan_view` every 250 ms and reload when it changed,
   and reload everything every 2 seconds as today (`ASSUMPTION`).

`n` and `i` ask for their text in the pane where the key was pressed. While
it asks, that pane takes every key.

## A deploy with its rehearsal

The journal goes `building`, `rehearsing`, `waiting`, then as in ADR-0022.
Before `building` ends nothing is new. A rehearsal left by an earlier run is
removed before anything else (SYS-136).

| Step | What happens |
| --- | --- |
| `database` | folder; new container, random password; wait for TCP |
| `dump` | `pg_dump` of live in the live container, into `live.dump` |
| `restore` | into a database with the live database's name |
| `empty` | truncate every table but `_sqlx_migrations` |
| `start old` | `current` at the old build; `b42 up`; its heartbeat |
| `stop old` | the old build's `b42 down`; the daemon lock is free |
| `start new` | switch; `b42 up` migrates; the new build's heartbeat |
| `stop new` | the old build's `b42 down`, as a rollback does |
| `start old again` | switch; restore and empty if migrated; heartbeat |
| `remove` | stop herdr; remove container, folder and dump |

```text
deploy        live instance        rehearsal instance      container
  | build           | runs              |                      |
  |-- run container ------------------------------------------>|
  |-- pg_dump ----->|                   |                      |
  |-- restore, empty ----------------------------------------->|
  |-- up, down, up, down, up ---------->|--- heartbeats ------>|
  |-- remove --------------------------->x                     x
  | hold, wait, back up, try, switch (SYS-64)
```

Each step writes one line to the deploy log. Each heartbeat has the deploy's 2
minutes. All steps together have 10 minutes, of which the last is kept for
`remove` (`ASSUMPTION`).

## A rehearsal fails

1. The step ends with an error, or its command is killed at the deadline.
2. The last lines of the rehearsal's `daemon.log` and herdr `server.log` go
   into the deploy log.
3. `remove` runs. It has its own time even when the deadline has passed.
4. The deploy gives up: `failed`, no hold was set, the live daemon never
   stopped.
5. The Inbox exception names the step and the reason, then the command
   `<B42_HOME>/releases/<running sha>/b42 install <new sha>` and that it skips
   the rehearsal, then the last log lines. `B42_HOME=…` precedes the command
   when the home is not the default.

A failed `remove` also fails the rehearsal (`ASSUMPTION`). The folder stays, so
the next deploy or install tries again, and the item names what is left.

## A deploy dies during the rehearsal

The journal says `rehearsing`. The next run stops the rehearsal's herdr,
removes its container and folder, gives the old deploy up and starts afresh.
Until then the second instance keeps running; it can do nothing.

## `b42 install <sha>`

1. Lock, check that the release is there, remove a rehearsal left over.
2. End an unfinished deploy (ADR-0059).
3. Set the hold. Write the journal. Stop the daemon and its herdr.
4. Dump, restore into `<db>_try`, drop it. On failure start the old release,
   lift the hold, end as `failed`.
5. Record the dump in the journal, then switch `current`.
6. `b42 up`, await the heartbeat for 2 minutes. With it: lift the hold, `done`.
7. Without it: roll back as a deploy does, raise the exception, exit 1.

## `b42 up` with an older Plan tab

A pane labelled `plan` in the tab `plan` is the old tree. `b42 up` replaces it
and its `plan-chat` with the three panes, and the old chat session ends. A
`plan` pane elsewhere is left as it is. A tab that the owner closed stays
closed.

## One pass of auto mode (F179)

Every 10 seconds, in `b42d`, beside the lanes so that a long step delays no
answer. It does nothing while auto mode is off or a deploy holds (a rollback
would lose what it wrote). The numbers here are `ASSUMPTION`.

1. Take open items without an `auto_left` row for this period, oldest first, up
   to 3 runs at a time.
2. Classify. A case that waits gets its `auto_left` row and no run.
3. Apply the rules that need no agent: ADR and StR files, data loss, protected
   files, the repository, the once-only limits. A hit is `auto_left`, no run.
4. Run `decide` (90 seconds), restricted as in ADR-0035 point 6. It is
   headless and has a follow pane on the Runs tab (ADR-0036). Its pack holds
   the item, the diff (for a deploy, from the running build to the one offered)
   and the changed migrations. A diff over 400 000 characters cannot be rated
   and is not run.
5. Gate the proposal. A run that had another tool or mode, or whose proposal
   holds the token, gives none. In one transaction, only if auto mode is still
   on and the item still open: write the answer as `bureau42` and the record.
   Else write nothing.

A run refused by the usage guard or stopped by the usage limit leaves no
`auto_left` row, so a later pass tries again. Any other failure does.

```text
lane        Inbox row          decide pass        run        GitHub
 |-- raise ----->|                  |              |            |
 |               |<-- open? --------|              |            |
 |               |                  |-- files, diff ----------->|
 |               |                  |-- pack ----->|            |
 |               |                  |<- proposal --|            |
 |               |<- answer+record -|  (on, open)  |            |
 |<-- answer ----|                  |              |            |
```

## Switching and the end

`b42 auto on --for 8h` and the board key write `auto_mode`. It is on while the
database's clock is before the end and nobody switched it off; no timer has to
fire. `off`, and the board after switching off, show the critical list.

## Keep and undo

`keep` marks the record. For an open question it also asks the decision lane to
remove the unconfirmed mark, on the branch or by a `keep/<n>` pull request.

Once the owner has undone a decision about a thing, auto mode leaves every later
item about it to the owner, in every period and however the undo ends.

`undo` of a merged protected path of a bug:

```text
owner       auto_undos     bug lane          queue             owner
 | undo 4 ----->|              |                |                |
 |              |<-- tick -----|                |                |
 |              |              |-- revert PR -->|-- SYS-62 item->|
 |              |              |                |<-- approve ----|
 |              |              |<-- merged -----|                |
 |              |              |-- fix again on a fresh branch ->|
 |              |              |                |-- SYS-62 item->|
```

## A step run behind its proxy

(F184 dropped by the owner, 2026-12-30; not built)

```text
runner                 Docker                proxy              Inbox
 | list: built-in + adapter + owner            |                  |
 | network create --internal -->|              |                  |
 | run proxy, join both ------->|------------->| ready            |
 | run step on the network ---->|              |                  |
 |                              |-- CONNECT -->| listed: tunnel   |
 |                              |-- CONNECT -->| refused: line    |
 | read the proxy's lines ---------------------|                  |
 |-- item, unless one is open for repo + host ------------------->|
 | step ends; read the rest; remove step, proxy, network          |
```

1. The list is built before the container starts. An invalid `allowed_hosts`
   entry or settings file fails the start.
2. The runner waits for the proxy's ready line. If network, proxy or join
   fails, it removes what it made, starts no step and says why in the error.
   The run is not recorded, so the same input can start again (SYS-102).
3. The run loop reads refusals while the step runs, and once more after it
   ends. A refusal changes nothing in the run.
4. An interactive run keeps its proxy as long as its container.
5. When the daemon starts, lost runs lose their step container, proxy and
   network. Refusals not yet read are not reported (`ASSUMPTION`).

## A push of a step

(F184 dropped by the owner, 2026-12-30; not built)

1. A lane has a successful run and calls `push_branch` with its logins.
2. The daemon makes its repository, fetches all branches of the remote, then
   the clone's `HEAD` (SYS-61).
3. It scans the commits of `HEAD` that no fetched branch holds.
4. Nothing found: it pushes that commit, as before.
5. Found, or not completed: nothing is pushed, no pull request is opened or
   changed, and `push_branch` returns `PushStopped`.
6. The lane raises the exception of its work item at once, without the
   automatic rerun. `retry` reruns the step with the finding (never the value)
   as new input (SYS-9); `drop` drops the work, as other exceptions do.

## A step asks, the owner answers (F201)

The bug of the issue, with a question in the Reproduce handoff
(`ASSUMPTION` throughout).

```text
lane                     Postgres             GitHub               owner
 | accept Reproduce       |                     |                     |
 |-- push -------------------------------------->|                     |
 |-- save + question + item -->|                |                     |
 |-- toast --------------------------------------------------------->|
 | wait for red CI (not gated) |                |                     |
 |<------------------------------ red ----------|                     |
 | gate: held             |<-- answer + note ---------------------------|
 | gate: all answered     |                     |                     |
 |-- commit `## Owner answers` ---------------->|                     |
 |-- stored copy, settled -->|                  |                     |
 | start Fix, answers in its pack               |                     |
```

1. The lane accepts the step as today. A rejected or failed run records no
   question.
2. The push comes first. The lane's new state, its stored handoff and the
   questions are then saved in one transaction. A crash before it leaves no
   question, and the step runs again as it does today; a crash after it asks
   nothing twice. The toast follows the transaction (SYS-11).
3. CI waits and queue polls go on.
4. At the next gated point the lane returns `Waiting` while an item is open.
5. When the items of one handoff are all answered, the gate reads the file on
   the branch, adds the questions and answers, and commits it, only if the
   file is still as read. It then updates the stored copy, rebuilds the
   description of an open pull request and sets `settled_at`.
6. The gate is free; the next step starts.

A failed commit leaves the rows unsettled and the next pass tries again. A
crash after the commit is harmless: the file already names the item, so
nothing is added twice. With no branch (`satisfied`), or with the branch or
file gone, only the stored copy is written.

### Where the gate is

| Work | Gated | Not gated |
| --- | --- | --- |
| Bug | Reproduce, Fix, open and queue the PR | CI waits, queue |
| Feature | Shape, Design, Cut, Check, T1, T2, queueing | queue |
| Story | Test, Build, Resolve, queueing | CI waits, queue |
| Acceptance | Accept, queueing | CI waits, bugs, queue |

Fix asks `close_if_green` first, so a bug that needs no fix still closes.
Rebase follows a failed queue entry, so no question can be open then.

### A held story

The scheduler starts no run for it and does not count it against the story
cap, whatever its state. A `satisfied` story with an unsettled question is not
done: stories after it wait and the feature is not `built`. The scheduler
settles it, since no lane ticks a `satisfied` story.

### Work that is dropped

A pass of `b42d` closes the open question items of a bug, feature, story or
acceptance that is dropped or done, or whose issue is closed. The item gets
the answer `cleared`, appended to its options as the observer does. Only the
answer `answer` settles a question, so work whose issue was closed by hand
stays held.

## A bug is put first while the plan window is full

```text
owner      b42            Postgres            feature lanes     bug lane
 | bug start 2 |-- row ------>|                    |               |
 |<-- "first, waits" ---------|                    |               |
 |             |              |<-- reserve run ----|               |
 |             |              |-- wait: window --->|               |
 |       window frees         |                    |               |
 |             |              |<-- reserve run ----|               |
 |             |              |-- wait: #2 first ->|               |
 |             |              |<-- reserve reproduce #2 -----------|
 |             |              |-- run recorded, row deleted ------>|
 |             |              |<-- reserve run ----|               |
 |             |              |-- ok, if room ---->|               |
```

1. `b42 bug start` sets the choice and prints what the bug waits for. While the
   plan usage is not known or cannot be read, it says so and promises no start
   on the next pass (arc42 05 "What it waits for").
2. From then on every other reservation is refused while the choice holds. The
   refused lane leaves its work as it is and asks again on its next pass.
3. The bug lane of the repository ticks the chosen bug first, before intake, so
   a failing intake cannot leave it unticked.
4. Recording its run deletes the choice. The others start as before.

With a free bug slot, other bug steps of the repository do not delay it: the
next round of the bug lane starts it (see "Bug steps run side by side"). With
all slots taken it waits for the first to free and stops none. Meanwhile the
choice holds no feature's run, only those of other bugs (owner, 2027-01-02,
relayed by Claude, #442; ADR-0083).

## The chosen bug waits for CI

The bug is `reproducing`: the choice does not hold, and others start. The poll
moves it to `red`; from then on the choice holds, and the next lane run starts
the fix, which ends the choice.

## The chosen bug cannot start

The tick of a chosen `recorded` or `red` bug ends without a run: the bug became
`done` (its test is green already) or `exception`, or the tick failed for
another reason than a wait, as with an unreadable `bureau42.toml`. The bug
lane deletes the choice and the daemon log says which bug and why.

## Bug steps run side by side (#441)

```text
daemon pass     bug lane              step tasks            Postgres
     |-- wake ----->|-- write bug_cap ------------------------->|
     |              |-- start #1 -------->|-- record, slot 1 -->|
     |              |-- start #2 -------->|-- record, slot 2 -->|
     |-- wake ----->|   #3 has no slot    |                     |
     |              |<-- #1 ends ---------|                     |
     |              |-- start #3 -------->|-- record, slot ---->|
```

The lane run of a repository works in rounds, under its lane lock as before. A
round starts when the lane run starts, at each daemon pass and when a step task
ends.

1. If the chosen bug is of this repository and can run no step any more, delete
   the choice.
2. Take the chosen bug, if it is of this repository and has no task, and tick
   it as in step 5 or 6. This comes before intake.
3. Intake. A failed intake is logged and the round goes on
   (`ASSUMPTION`).
4. Take the other open bugs that have no task, by age.
5. A tick that may run an agent step gets a task of its own, while fewer than
   `bug_cap` tasks are going. It may run one when the bug has no undo to carry
   out and is `recorded`, `red`, `queued` with neither a queue entry nor a merge
   commit, or `green` with a test change pending. Before the first such task of
   a round, read `bug_cap` and write it to `repos.bug_cap`.
6. Every other tick runs in the round itself.

A task does one tick and ends. A bug whose tick did not advance is not ticked
again before the next daemon pass, and a bug gets at most 8 ticks between two
passes, so a waiting or failing bug cannot spin. A bug has at most one task, and
only a bug without one is ticked, so its steps never overlap (SYS-222). The lane
run ends when no task is going and no bug is left to tick. It waits for every
task, also after an error; none is cut off in the middle of a tick.

If `bug_cap` cannot be read, the lane goes by `repos.bug_cap` and the tick fails
as it does today. The number of tasks only keeps the order; the bound is the
slot, judged in `run_step`. A task can outlive its run by the push of its
result, so the next step can start a moment after the slot is free.

## A step run starts on its CLI (F190)

The lane or scheduler routes the step by `[agent]`, as before. The runner then:

1. Stops if a deploy holds new steps (SYS-64).
2. Judges the limit of the step's CLI, before anything is cloned:
   - Claude: reads the plan usage if due, then asks the plan window;
   - Codex: asks the budget. Claude's window, its readability and a hit usage
     limit are not looked at.
3. Takes the run mode: interactive only if `B42_RUN_MODE` says so, the CLI can
   do it and no other decision makes the step headless, else headless
   (ADR-0054, amending ADR-0009; ADR-0056). So `decide` (ADR-0036, on the
   default branch) stays headless on Claude too.
4. In one transaction, under the one admission lock: judges the limit again,
   reads the deploy hold and inserts the run with its `agent`. A Codex run is
   inserted with the expected spend as `cost_usd`, marked estimated.
5. Runs the container. At the end of a Codex run that reported tokens, it
   replaces `cost_usd` with the tokens times the price read in step 4 and
   clears the mark. Otherwise the expected spend stays.

A refusal records nothing and changes no state of the work. The lane treats it
as a wait, logs the reason, and a later pass asks again. A missing price is
such a wait.

## Claude's window is full, Codex has room

```text
pass         lane or scheduler        runner                  Postgres
 | bug fix ------>|-- fix (claude) ------>|-- window full ------->|
 |                |<-- waits -------------|                       |
 | next bug ----->|-- reproduce (codex) ->|-- budget has room --->|
 |                |                       |-- insert, run ------->|
```

The bug lane goes on to the next bug after a wait. It runs up to `bug_cap`
steps side by side (see "Bug steps run side by side"), so running steps delay
the next bug step, of either CLI, only when all bug slots are taken.

## The scheduler starts stories

For each story whose next tick starts a run (`ready`: Test; `building` without
a green commit: Build; `queued` with input: Resolve):

1. Ask the gate for that step. If it gives a reason, take no slot and log the
   reason once per pass and reason.
2. Else count the slots: the stories with a run going on, and those whose CI
   is waited for (`testing`, or `building` with a green commit). A `building`
   story with no green commit and no run holds none, whether it waits for a
   retry, the owner or a limit (bug #258).
3. With a slot under `story_cap`, start the run.

So more than `story_cap` stories can be begun. No more than `story_cap` story
runs go on at once, both CLIs together, because every run takes a slot
(ADR-0055, amending ADR-0013; ADR-0056).

The gate reads no plan usage itself; it judges by the recorded reading. The
daemon's usage loop keeps that current: every 30 seconds it reads when a
reading is due, whether or not any run starts (ADR-0013, amendment of
2026-12-26). So a Claude story held for an expired reading is judged anew on a
pass after the next successful read.

## The feature lane under a full limit

A Shape run held by either limit undoes the claim and claims nothing more in
this lane run, as under "The lane takes the next feature". A feature already in
`now` that waits for a later step counts against the feature cap.

## `b42 adopt` (#209)

1. Pick the repository: `--repo`, else the only registered one. Refuse one that
   is not registered.
2. Read the issue in one answer. Refuse a closed issue, a pull request, one
   that cannot be read, and one whose changes cannot be read completely.
   Nothing is written; the exit code is not zero.
3. Write in one transaction (arc42 5).
4. Print the title and body as stored, control characters made visible. Say if
   the issue has neither `bug` nor `feature`, and if recorded work keeps its
   older text because it was taken for a step.

The command records no bug or feature itself. The daemon's next pass does, so
an adopted feature is an `idea` in `later` like any other (SYS-82).

## Intake of an issue (#209)

For each open issue with the label, in the intake of both lanes. The monitor
and Accept list open `bug` issues without these steps: an issue that is not
accepted is still open for them.

1. Read the issue and its adoption, if any.
2. With no adoption: accepted if the owner wrote it and nobody else changed its
   title or body. This check is new with this feature; PR #207 is not on the
   default branch (ADR-0065).
3. With an adoption: accepted if nobody but the owner changed it after
   `changed_at`, and either the owner did or title and body equal the stored
   ones.
4. Accepted: record the text just checked, unless the issue is recorded
   already. Close an item still open that says it is left alone, and clear the
   "told" mark.
5. Not accepted: record nothing, and tell the owner once. The item names the
   issue and `b42 adopt <issue>` (SYS-156), with `--repo` if more than one
   repository is registered.

Step 4 also closes an item that a pass raised while the command ran.

An issue that is recorded already and then edited by someone else takes step 5
too. Its feature or bug keeps the stored title and body and goes on with them,
started or not; the item says so. Only `b42 adopt` replaces the copy, and only
while no step has taken the text (ADR-0065).

## The bug lane takes a text (#209)

1. A tick of a `recorded` bug gets to the reproduce step.
2. In one statement it sets `text_taken_at`, if empty, and reads title and body
   back. The prompt is built from what it read.
3. An adoption committed before that statement is in the prompt. One that comes
   after finds the mark and leaves the copy alone.
4. The run fails with an error and the bug has no row in `step_runs` (a held
   plan window, a failed clone): the lane clears the mark.
5. A failed reproduce that goes back to `recorded` keeps the mark, so the rerun
   works on the same text.

## A change after the adoption (#209)

```text
owner        b42 adopt      Postgres         b42d            author
 |--------------->|-- row ------>|                             |
 |                |              |            GitHub <-- edits body
 |                |              |<-- row ------|              |
 |                |              |   changed after the row: no |
 |<------------------- item: "b42 adopt <issue>" --|           |
 |--------------->|-- new row -->|<-- row ------|              |
 |                |              |<-- record ---|              |
```

## Pause, what runs finishes, resume (#234)

All of this is `ASSUMPTION`.

```text
owner      b42 / board      Postgres          lanes, queue       run
 | pause -------->|-- lock, row -->|                 |              |
 |                |                |<-- reserve -----|              |
 |                |                |-- wait: paused->|              |
 |                |                |<------------- result ----------|
 |                |                |<-- claim entry -|              |
 |                |                |-- no ---------->|              |
 | resume ------->|-- end row ---->|                 |              |
 |                |                |<-- next pass ---|              |
 |                |                |-- run, claim -->|              |
```

1. `b42 pause` writes the row under the plan window's lock. A run recorded or
   an entry claimed before that is in flight and finishes; an entry in flight
   finishes with its merge.
2. The lane of a finished run goes on with what needs no agent: it saves,
   pushes, opens the pull request and queues it. The entry stays `queued`.
3. A refused run leaves no run row, no failure, no used retry and no Inbox
   item. The feature lane gives a claimed feature its place back, as under any
   wait.
4. `b42 step run` prints the reason and exits 3, as for other refusals.
5. After `resume` nothing is sent to anyone: each lane, the scheduler and the
   queue start the work on their next pass, within their other rules.
6. A daemon that restarts during a pause puts an unmerged entry in flight back
   to `queued` (SYS-14), where it waits.

## A deploy during a pause (#234)

A deploy sets, waits under and lifts its own hold as before. It does not read
the pause, and the new daemon finds it in the migrated database. A deploy offer
is raised and approved as without a pause.

A rollback that restores the backup (all `ASSUMPTION`):

1. Restore the backup into `<db>_restore`, as before.
2. Rename the live database to `<db>_failed`.
3. Copy `pauses` from `<db>_failed` into `<db>_restore`, the sequence of `id`
   included.
4. Rename `<db>_restore` to the live name.

A run that died between 2 and 4 finds no live database: it does 3 again, which
replaces the rows, and then 4. A table missing on either side is skipped (the
rollback of the first deploy of this feature). If copying fails, the rollback
writes a replacement pause before step 4 and reports it in the Inbox. If that
write also fails, the rollback stops before step 4 and keeps the hold.
Without a restore the live database, and the pause in it, stay.

## `b42 stuck` during a pause (#234)

The look leaves out a queue entry that is `queued` and waits for no open item.
After a resume, the 30 minutes of such an entry count from the later of its
`updated_at` and the last `resumed_at` (`ASSUMPTION`). Entries in flight,
entries waiting for an item, runs, items and the daemon are judged as before.
The look still runs no migration: it asks whether `pauses` exists, and reads
without a pause if not. The observer closes the item of an entry that the look
no longer lists, as for any thing that cleared.

## A step runs on the routed CLI (#230)

The owner, 2026-12-28 (ADR-0079): "the run pane is the live agent chat in the
container, typed into directly, for every agent; no vendor lock-in". All else
here is `ASSUMPTION`.

1. The lane's step is routed to an adapter with its model and effort, from the
   settings or the adapter's defaults.
2. The runner sets the mode: interactive only if it is asked for and the
   adapter can, else headless. Headless is a fallback for an adapter that has
   no live chat yet, and no error (SYS-164). The deciding run stays headless
   (ADR-0036). The mode is stored in `step_runs.interactive`; the runtime is
   told it, and runner and panes read it, never the presence of a session id.
3. It judges the holds. A CLI billed per token is judged by its money budget
   (F190). Another one is judged by its own plan window if it has usage
   readings, else by neither (ADR-0070). Deploy hold, a bug put first and this
   agent's usage limit hold apply to all.
4. It records the run with agent, mode and, if the adapter takes one, a chosen
   session id. It builds `Launch`; allowed hosts come from the adapter
   (F184 dropped by the owner, 2026-12-30; not built).
5. Headless: it reads standard output through the decoder. The run pane
   follows it. For an adapter with no live chat the pane's first line says so,
   and that the view is read only.
6. Interactive: the run pane attaches to the container, and the runner reads
   the file `transcript` names. Without a chosen id the adapter finds the
   session in the run's own home, which holds only that one. Permission
   requests are watched only if the adapter has prompts, status line readings
   only if it names a file. In either mode a `Session` event fills the row's
   session id if it has none.
7. It ends the run. A billed run records its dollars as F190 does.
   `plan_usage` is null for it and without usage readings.

```text
runner                Postgres             container            run pane
 | route, mode           |                     |                    |
 | limit of agent ------>|                     |                    |
 | run: agent, mode ---->|                     |                    |
 | start ------------------------------------->|                    |
 |                       |<-- agent, mode -------------------------|
 |                       |                     |<-- attach ---------|
 |                       |        headless:  `step follow`, adapter |
 |<-- lines, events ---------------------------|   of the row       |
 | end: tokens, usage -->|                     |                    |
```

## A run is read later (#230)

`b42 step follow <run>` reads the run's agent from its row, asks the registry
for that name and renders with it, also when the settings now route the step
elsewhere (SYS-161). A name the build does not know, such as `fake` in a
release build, prints the lines as they are.

The cost pane does the same for each run's figures (SYS-166).

## The plan usage is read (#230)

`b42d` reads, for each routed adapter that has a `usage_query` and is not
billed per token, that agent's usage when its reading expired. A failure holds
only that agent's runs (SYS-38). A step of another agent starts, so one lane
pass can have one step waiting and the next one starting. What a chosen bug
waits for (ADR-0043) is judged with the limit, window or budget, of the agent
its next step is routed to.
