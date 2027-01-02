# 5. Building block view

This file so far holds only the blocks of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030), F179 (ADR-0034 to ADR-0036; ADR-0033 is superseded) and
feature #184 (ADR-0038, ADR-0039). Earlier blocks are described in the ADRs.
All names of new items below are `ASSUMPTION`.

This file so far holds only the blocks of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030) and F201 (ADR-0048). Earlier blocks are described in the ADRs. All
names of new items below are `ASSUMPTION`.

This file so far holds only the blocks of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030) and F188 (ADR-0043). Earlier blocks are described in the ADRs. All
names of new items below are `ASSUMPTION`.

This file so far holds only the blocks of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030) and F190 (ADR-0054 to ADR-0056). Earlier blocks are described in the
ADRs. All names of new items below are `ASSUMPTION`.

This file so far holds only the blocks of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030) and F199 (ADR-0058, ADR-0059). Earlier blocks are described in the
ADRs. All names of new items below are `ASSUMPTION`.

This file so far holds only the blocks of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030), feature #184 (ADR-0038, ADR-0039) and feature #209 (ADR-0065).
Earlier blocks are described in the ADRs. All names of new items below are
`ASSUMPTION`.

It also holds the blocks of feature #234 (ADR-0073), at the end.

It also holds the blocks of feature #230 (ADR-0068 to ADR-0070), at the end.

And it holds the blocks of feature #441 (ADR-0083), at the end.

## Stuck look and observer

```text
b42 (crate)
  stuck.rs      the look, its lines, `b42 stuck`
  observer.rs   one pass of the observer and its one-minute timer
  supervise.rs  starts the timer, stays after giving up
b42-store
  refs.rs       adds the reference of a queue entry
  migrations/   0039: kind `stuck`, table `stuck_things`
```

| Block | Does | Writes |
| --- | --- | --- |
| Look (`stuck`) | reads, applies the limits, returns stuck things | nothing |
| `b42 stuck` | one look, lines and exit code | nothing |
| Observer | look, pane lines, raise and close its items | own rows |
| Supervisor | as before, plus runs the observer beside it | unchanged |

No new crate, dependency or process. `b42d` does not change.

## Interface of the look

It takes a database connection and returns:

- the database's time of the look;
- a list of stuck things, each with a kind (daemon, Inbox item, step, queue
  entry), a key (`daemon`, `item <id>`, `run <id>`, `queue <id>`), its SYS-60
  reference, the text of its line, `since` (absent for `no heartbeat yet`) and
  whether it waits for an open Inbox item;
- whether a deploy excuses the daemon.

The list is in the order it is printed: daemon, Inbox items, steps, queue
entries, each oldest first.

## Data

`stuck_things`, one row per stuck thing that has had an item:

| Column | Meaning |
| --- | --- |
| `key` | primary key: `daemon`, `run <id>` or `queue <id>` |
| `since` | since when it was stuck; null for no heartbeat yet |
| `inbox_item_id` | its item of kind `stuck` |

`key` and `since` together name one time of being stuck. The same key with
another `since` is a new one. The items have no `repo_id`, and their subject is
the reference (`daemon`, `demo F54.2`, `demo#16`). That form matches none that
`b42 feature report`, `b42 milestone report` or `b42 demo reset` select by, so
they stay out of the owner's touches (SYS-43).

## Roadmap and planning (F149)

```text
b42-feature
  roadmap.rs        column of a feature, order, park, release, claim
  milestone.rs      adds `remove`, refuses `accepted`
  requirements.rs   the daemon's pass that copies requirements
b42-wire            the lane claims from `next`; runs the new pass
b42-bug             policy.rs reads `feature_cap`
b42-board
  plan.rs           data and one key handler for both panes
  plan_render.rs    the roadmap and the requirement's window
  selected_render.rs  the selected feature and its actions
b42-herdr           layout.rs: three panes, the chat's start command
b42                 the new commands, the writer of the panes
b42-store           one migration (next free number)
```

| Block | Does | Writes |
| --- | --- | --- |
| Roadmap | the one rule for column and order | rank, `started_at` |
| Feature lane | claims a feature of `next`, then ticks it | as before |
| Requirements pass | reads the two files and `feature.md` | the copy |
| Pane `roadmap` | rows per milestone, the window | through the writer |
| Pane `plan-selected` | the selected feature, links, actions | the same |
| CLI | the same calls as the writer | as the panes |

No new crate, dependency or process besides the second pane.

### One rule for both ways in

Every planning action is one function in `roadmap.rs` or `milestone.rs`. The
pane's writer and the command call it, so they refuse the same things.

| Key | Command | Allowed for |
| --- | --- | --- |
| `K`, `J` | `b42 feature earlier`, `later F<n>` | `next` |
| `p` | `b42 feature park F<n>` | `next` |
| `p` | `b42 feature release F<n>` | `later` |
| `m` | `b42 milestone add`, `move`, `remove` | not `done` |
| `n` | `b42 milestone new` | always |
| `i` | `b42 feature "<text>" [--milestone M<n>]` | always |

`b42 feature list` prints column and place. With `--milestone`, the command
checks the milestone, opens the issue, records the feature as intake would
and adds it. `i` calls the same function, on the repository of the selected
feature, else on the only registered one, else it refuses (`ASSUMPTION`).

### Data of the roadmap

| Where | Holds |
| --- | --- |
| `features.next_rank` | place in the owner's order; null is parked |
| `features.started_at` | when the lane first claimed it |
| `plan_view` | one row: selected feature, link in focus, open window |
| `requirements` | repo, feature or null, `StR-n` or `SYS-n`, title, text |
| `feature_requirements` | feature, ID: what the feature fulfils |
| `requirement_heads` | repo, feature or null, the commit last read |

A `requirements` row without a feature is the default branch's, one with a
feature is its branch's before the merge. The default branch's entry wins.
Rows of a feature go with the feature, and when it is dropped.

The day in `done` is `accepts.accepted_at`, which exists already.

## Auto mode (F179)

```text
b42-auto (new crate)
  switch.rs     on, off, the end; the one rule for "is it on"
  classify.rs   which record holds an item: its case and thing
  rules.rs      ADR and StR, data loss, protected files, limits
  decide.rs     one pass: pack, run, gate, answer and record
  review.rs     list, keep, undo requests
b42-wire        auto.rs: the live ports of the pass
b42d            runs the pass in a task of its own
b42-inbox       the author of an answer; re-open a decided question
b42-bug, b42-feature, b42-queue
                the note's author; carry out an undo (ADR-0034)
b42-board       banner, the switch key
b42             `b42 auto on|off|review|keep|undo`
b42-agent       a restricted launch; refused unless an adapter has one
b42-agent-claude  its command line and the check of the first line
b42-runner      runs `decide` restricted; no token in the proposal
b42-pack        names bureau42's note `30-auto-note.md`
playbooks       decide.md (new); the note's wording in the others
b42-store       one migration (next free number)
```

| Block | Does | Writes |
| --- | --- | --- |
| Switch | on, off, ends by time | `auto_mode` |
| Classify | allow list of cases, else "waits" | nothing |
| Rules | what stays with the owner, from code's facts | nothing |
| Decide pass | picks open items, runs, gates, answers | answer, record |
| Review | the two lists, `keep`, `undo` | review mark, requests |
| Lanes and queue | carry out `keep` and `undo` requests | own rows |

`b42-auto` is a new crate and no module of `b42-store`, so that a change to the
rules is told apart from a change to the database code. No new process or
third-party dependency.

### Interfaces

The deciding run returns one file, `.b42/decide.json`. A missing or unknown
value counts as the unsafe one.

| Field | Values |
| --- | --- |
| `answer` | an offered option, or `cannot` |
| `why` | text |
| `note` | text for `send back` and `deny` |
| `unsure`, `not_undoable` | yes or no |
| `data_loss` | `none`, `high`, `unknown` |
| `changes_adr_or_str` | `no`, `yes`, `unknown` |
| `undo` | what it would take, in words |

Code adds to `undo` what bureau42 itself will do, and for a deploy the build
that ran before.

An answer read by a lane or the queue carries option, note and author. The bug
lane's Inbox port returns only the option today and gets the other two.

### Data of auto mode

| Table or column | Holds |
| --- | --- |
| `auto_mode` | one row: period, on since, ends at, switched off at |
| `auto_decisions` | the record, one row per decision `<n>` (below) |
| `auto_left` | item, period, why it was left to the owner |
| `auto_undos` | decision, state, revert pull request, failure |
| `inbox_items.answered_by` | `owner` (default) or `bureau42` |
| `step_runs` | step `decide`, which has no bug and no feature |

A record holds period, item, case, thing, a copy of what was asked, answer,
why, undo, critical, the judged head and diff fingerprint, the run, the time
and whether it was kept or undone.

The record copies the text, because an item can be deleted (`b42 demo reset`).
A replaced `deploy` offer is not deleted: it is answered `superseded` (#300).
Limits are counted from `auto_decisions` per period and thing.
Switching on while on keeps the period and moves its end.

## Limit and scan (#184)

(F184 dropped by the owner, 2026-12-30; the proxy and the push scan are not
built. Of it exist `allowed_hosts` in the settings of `b42-store`, the Inbox
kind `refused` and the adapters' `api_hosts`; SYS-169 keeps the redaction of
the login.)

```text
b42-egress (new)    the proxy: library and binary, no database
b42-scan (new)      what is new in a commit range, and what is secret in it
b42-agent           adds `Logins`, `AgentCli::api_hosts`, `Launch.env`
b42-agent-claude    `api.anthropic.com`; turns off non-essential traffic
b42-agent-codex     `api.openai.com`
b42-agent-kimi      `api.moonshot.ai` (F367)
b42-runner
  runtime.rs        network and proxy around each step container
  egress.rs (new)   builds the list, raises items for refusals
  trusted.rs        also fetches the remote's branches
b42-store
  settings.rs       `allowed_hosts`
  migrations/       next free number: inbox kind `refused`
b42-bug, b42-feature  `push_branch` takes the logins; stopped push
b42-wire/github.rs    scan, then push
images/egress (new)   image of the proxy
```

| Block | Does | Writes |
| --- | --- | --- |
| Proxy | allows or refuses `CONNECT` | a line per refusal |
| `DockerCli` | creates, joins and removes network and proxy | nothing |
| List (`egress.rs`) | built-in, adapter and owner entries | nothing |
| Reporter (`egress.rs`) | one item per repository and host | own items |
| Scanner | returns findings without their values | nothing |
| `push_branch` | fetch, scan, push the scanned commit | the remote |
| Lanes | turn a stopped push into an exception | as before |

### Interfaces of the limit and scan

- `ContainerSpec` gains the run's allowed hosts. `RunningContainer` gains
  `refusals()`, empty by default, so the fake runtime can produce them.
- `Logins` holds the secret values a run got and never prints them.
  `StepOutcome` and the lanes' `StepResult` carry it to the push.
- A stopped push is the error `PushStopped`, beside `PlanWindowHeld` in
  `b42_bug::ports`. It holds findings (kind, commit, path, line) or why the
  scan did not complete. Every caller of `push_branch` handles it.
- A refusal line is `{"host": "...", "port": 443, "why": "..."}`, with `why`
  one of `not listed`, `port`, `address`, `not connect`. A name that is no
  valid host name is not repeated; the line says `invalid name`.
- `AgentCli::api_hosts` and `Launch.env` keep vendor facts in the adapters
  (ADR-0016). The runner never asks which CLI it has.

## Questions of a step (F201)

```text
b42-bug
  question.rs      marker parser, rows, the gate, the answer writer
  lane.rs          gates and records; `CodeHost` gets a guarded file commit
b42-feature
  shape.rs, design.rs, cut.rs, rebase.rs, story.rs, accept.rs
                   gate before a step, T1, T2 and queueing; record
  sched.rs         held stories: no slot, not done
b42-inbox          `answer` on a `question` item needs a note
b42-wire           toast, the file commit on GitHub, the withdrawal pass
b42-store          one migration (next free number), `refs.rs`
b42-board          "waits for you" also counts open questions
b42                `demo reset` deletes questions and their items
playbooks/         the marker, in every step with a handoff but Shape
```

| Block | Does | Writes |
| --- | --- | --- |
| Parser | marked items of `## Next` | nothing |
| Record | rows and items with the lane's save | `questions`, items |
| Gate | held or free; settles answered handoffs | branch, stored copy |
| Pack | answers for a later step's context | nothing |
| Withdrawal | closes items of dropped or closed work | items |

No new crate, dependency or process. The kind `question` is already allowed
by `b42-inbox` and by the database; no lane raises it yet. The merge queue and
the runner do not change.

### Interface of `question.rs`

- `parse(handoff) -> Vec<String>`: pure.
- `record(transaction, work, step, handoff)`: inserts one item and one row per
  question. The caller saves its own row in the same transaction.
- `gate(work) -> Held | Free`: `Held` while a question of the work is open or
  its answer is not yet written.
- `answers(work) -> Option<String>`: the settled questions and answers. For a
  story or Accept step it includes those of the feature itself.

`work` is a bug, a feature, a story or the acceptance of a feature.

### Data of the questions

`questions`, one row per marked question:

| Column | Meaning |
| --- | --- |
| `inbox_item_id` | primary key; answer and note stay on the item |
| `bug_id`, `feature_id`, `story_id` | the work that asked |
| `step` | the step that wrote the handoff |
| `seq` | place of the question in that handoff |
| `question` | the text, as asked |
| `branch`, `path` | the handoff file; `branch` null if never committed |
| `settled_at` | when the answer was written; null until then |

## A chosen bug first (F188)

```text
b42-store    first.rs: choose, read, whether it holds, what it waits for,
             delete; one migration (next free number)
b42-runner   runner.rs refuses other runs while the choice holds
b42-wire     agent.rs: that refusal is a wait; daemon.rs: the chosen bug is
             ticked first, a choice that cannot start is deleted
b42-feature  sched.rs: no story takes a slot while the choice holds
b42          `b42 bug start <issue> [--repo]`, the writer of the Plan tab
b42-board    the board's line; the list `bugs` and the key `s`
b42-herdr    the plan chat's start command names `b42 bug start`
```

| Block | Does | Writes |
| --- | --- | --- |
| First (`first`) | who may be chosen, when it holds | `bug_first` |
| Runner | asks it beside the deploy hold | deletes on start |
| Bug lane | chosen bug before intake and before the other bugs | deletes |
| `b42 bug start`, key `s` | call the same function | through `first` |
| Board, Plan tab | read it | nothing |

No new crate, dependency or process.

### Data of a chosen bug first

`bug_first` holds at most one row: `bug_id` (references `bugs`, deleted with
it, so `b42 demo reset` clears it) and `chosen_at`.

### Who may be chosen

`<issue>` is the issue number. `--repo` is needed when two repositories have
that number. Choosing is one transaction under the plan window's lock.

| Bug | Answer |
| --- | --- |
| `recorded` | first; its next step is reproduce |
| `reproducing`, `red` | first; its next step is fix |
| `fixing`, `green`, `queued`, `done` | refused, naming the state |
| `exception`, also dropped | refused; an exception is answered first |
| a run of it is `running` | refused |
| not recorded | refused; intake takes up to 30 s (SYS-1) |

Another bug replaces the choice. The same one again changes nothing. There is
no command that only takes it back (all `ASSUMPTION`).

A `reproducing` bug whose CI is green goes back to `recorded` and stays first,
now for reproduce.

### What it waits for

One function, used by the command's answer and the board, the first that
applies (`ASSUMPTION`):

1. a pause (#234), in the words `bureau42 is paused since <time>: <note>`;
2. a deploy's hold;
3. a hit usage limit, with the time it ends;
4. no current reading of the plan usage, for which `usage::guard` refuses every
   run: with a recorded read error, `the plan usage cannot be read: <why>`;
   without one, `the plan usage is not known yet` (the daemon reads it before it
   starts a run). Neither names a time;
5. the plan window, as `usage::guard` judges the step: with the reset time when
   the window alone is at the limit; with no time when only the runs in flight
   leave no room;
6. CI, while the bug is `reproducing`;
7. the running step of another bug of its repository, only while all its bug
   slots are taken (ADR-0083);
8. nothing: it starts on the daemon's next pass.

If the window cannot be judged at all, as with an invalid settings file, that
error is the wait. The function never falls through to 8 on an error. It reads
nothing from Claude Code: the command answers at once, and the daemon's
`run_step` reads the usage as for every run (SYS-38). So right after an idle
time the answer can be "not known yet" although the next pass then starts the
step.

The pause in this list (`ASSUMPTION`) is built by whichever of the two features
comes second. `first.rs` is not on this branch, so this is a change to the first
story of #188 (`first-rule`), whose own list of waits does not name the pause:
it asks `pause::current` first, and a test shows that wait. The board's line and
`b42 bug start` take it from there. If `first.rs` is merged before #234 is
built, #234 needs one more story, after `record`, that adds the same.

### Plan tab

The list `bugs` is below the milestone rows of the pane `roadmap` of F149:
number, title and state of each bug that is not done or dropped, the chosen
one marked. `j`/`k` reach it. A selected bug is a nullable `plan_view.bug_id`,
set instead of `feature_id`, and `plan-selected` shows its number, title and
state. `s` chooses it; on a feature `s` does nothing. A refusal shows in the
pane. This part needs the panes of F149, and the plan chat's command text needs
its `plan_chat_command`; the command and the board need neither
(`ASSUMPTION`).

### Board

`b42 board` shows one line under its tabs while there is a choice:
`first: demo#2, waits for the plan window (frees 12:40)`. Without a choice the
screen is as before, and so are its `--demo` data (`ASSUMPTION`).

## A limit per agent CLI (F190)

```text
b42-agent           Capabilities: adds `billed_per_token`
b42-agent-claude    false
b42-agent-codex     true
b42-agent-kimi      true (F367)
b42-store
  usage.rs          the plan window; counts Claude's runs only
  budget.rs         new: the budgets, prices, spend and cost, per billed
                    agent (Codex #190; Kimi F367)
  settings.rs       adds the budget keys and `{agent}_price`
  migrations/       next free number: `agent`, `cost_usd`, `cost_estimated`
b42-runner          picks the limit from the capabilities, the run mode from
                    them and the step's own mode
b42-feature         sched.rs asks a gate per story step
b42-wire            implements the gate with the agent registry
b42-board           both limits on the board, cost pane and cost line
```

| Block | Does | Writes |
| --- | --- | --- |
| Plan window (`usage`) | judges a Claude run, as before | as before |
| Budget (`budget`) | judges a Codex run, prices its tokens | nothing |
| Runner | asks one of the two, records the run | `step_runs` |
| Gate | says why a run of a step would wait now | nothing |
| Scheduler | caps runs; leaves stories waiting to Build out | as before |
| Panes and cost line | show window, spend and budgets | nothing |

No new crate, dependency or process.

### Interfaces (F190)

The budget takes a database connection, the step and the model. It returns
either the model's price and the expected spend, or why the run waits: no price
for the model, the month's budget or the day's budget.

The gate is a port of `b42-feature`: given a step, it returns nothing or the
reason why a run of that step would wait now. `b42-wire` implements it: it
looks up the step's CLI in the registry and asks that CLI's limit, the same
judgment the runner makes, without recording a run. A scheduler without a gate
of its own judges every step by Claude's window. The gate only reads what is
recorded; the plan usage is kept current by the daemon's usage loop in `b42d`,
as before.

### Data (F190)

| Column of `step_runs` | Meaning |
| --- | --- |
| `agent` | `claude`, `codex` or `kimi`; default `claude`, so old rows are Claude's |
| `cost_usd` | dollars of a billed run; null for a Claude run |
| `cost_estimated` | true while `cost_usd` is the expected spend |

Settings file of the host, read at each use:

| Key | Meaning |
| --- | --- |
| `codex_monthly_budget_usd` | 0 or more; $10 without the key |
| `codex_daily_budget_usd` | 0 or more; no daily limit without the key |
| `codex_price."<model>"` | `input`, `cached_input`, `output`, $ per million |
| `kimi_monthly_budget_usd` | the same for Kimi (F367) |
| `kimi_daily_budget_usd` | the same for Kimi (F367) |
| `kimi_price."<model>"` | the same for Kimi (F367) |

`ASSUMPTION`: a price entry needs all three. The settings file takes these keys
and `[agent]` together, which needs #189.

## Rehearsal and hand install (F199)

```text
b42 (crate)
  target.rs     one instance: stop, start, heartbeat, dump, restore
  deploy.rs     the journal and the order of a deploy
  rehearsal.rs  makes the second instance, runs its steps, removes it
  install.rs    the order of `b42 install`
  main.rs       the command `install`
b42-store       one migration: `deploys.state` also takes `rehearsing`
```

| Block | Does | Changes |
| --- | --- | --- |
| Target | what `deploy.rs` does to the live instance today | its target |
| Deploy | build, rehearse, then as before | both instances |
| Rehearsal | the steps of SYS-132 within one deadline | the rehearsal |
| Install | hold, stop, back up, switch, check | the live instance |

No new crate or dependency. `b42d` does not change.

### A target

What differs between the live instance and the rehearsal is data, not code:

| Field | Live | Rehearsal |
| --- | --- | --- |
| home | `B42_HOME` | `<B42_HOME>/rehearsal` |
| environment | the deploy's | empty plus a fixed list |
| database | the live one | the rehearsal container's |
| container for `pg_*` | `B42_DB_CONTAINER` | the rehearsal container |
| deadline of a command | none, as today | the rehearsal's |

The dump of live is taken with the live target and restored with the
rehearsal's.

### The rehearsal folder

```text
<B42_HOME>/rehearsal/        mode 0700; the second B42_HOME
  releases/<sha>/  current   copies of both builds
  herdr/herdr/config.toml    a copy of the live instance's config
  user/                      HOME
  bin/                       stand-ins and the link to herdr
  runs/                      B42_RUNS_DIR
  config.toml                empty: the settings file
  live.dump                  mode 0600
```

The fixed list is `HOME`, `PATH`, `SHELL=/bin/sh`, `USER`, `LOGNAME`, `TERM`,
`LANG`, `TZ`, `TMPDIR`, `B42_HOME`, `B42_RUNS_DIR`, `B42_CONFIG` (the empty
`config.toml`), `B42_REPO_DIR` (the folder), `B42_DATABASE_URL`,
`GH_CONFIG_DIR` (empty), `DOCKER_HOST` (leads nowhere) and `B42_USAGE_CLAUDE`
(the stand-in). `herdr` also gets `XDG_CONFIG_HOME` as always.

## Adopting an issue (#209)

The author check of PR #207 is not on the default branch: intake takes every
open issue with the label. This feature adds the check, the "left alone" Inbox
item and what keeps that item told once (ADR-0065, `ASSUMPTION`).

```text
b42-gh        reads one issue: title, body, author, state, its changes
b42-bug       adoption.rs: the rule, pure, no database and no GitHub
b42-store     adoptions, `bugs.text_taken_at`, which issues the owner was
              told about; one migration (next free)
b42           `b42 adopt <issue> [--repo owner/name]`
b42-bug       ports.rs: `intake_bugs` beside `open_bugs`; fakes.rs
              lane.rs: intake uses it; reproduce takes the text
b42-wire      github.rs: intake applies the rule, the listing does not
```

| Block | Does | Writes |
| --- | --- | --- |
| Issue reader | one answer with the text and who changed it when | nothing |
| Rule | accepted or not, from issue, owner and adoption | nothing |
| `b42 adopt` | refuses or records, prints what it took | see below |
| Intake filter | applies the rule, raises and closes the item | own items |
| Bug lane | marks the text as taken before reproduce | the mark |

The listing of open issues and intake are two calls (ADR-0065):

| Call | Returns | Used by |
| --- | --- | --- |
| `IssueForge::open_bugs` | every open `bug` issue | monitor, Accept |
| `IssueForge::intake_bugs` (new) | the accepted ones | bug lane intake |
| `FeatureForge::open_features` | the accepted ones | feature intake |

`intake_bugs` has no default body, so no adapter accepts all by omission. Only
the two intake calls raise or close the "left alone" item. The author check is
new and sits in intake, not in the listing that `open_bugs` uses. The owner it
compares with is the owner part of `owner/name` (`ASSUMPTION`).

The "left alone" item is one per repository and issue. It names
`b42 adopt <issue>` and is not raised again, also after the owner answered it,
until an adoption or an accepted intake clears the stored "told" mark.

The reader is in `b42-gh` because the command (`b42`) and the daemon
(`b42-wire`) both need it, and `b42` does not depend on `b42-wire`. No new
crate, dependency or process.

`adoptions`, one row per adopted issue, replaced when adopted again:

| Column | Meaning |
| --- | --- |
| `repo_id`, `issue_number` | primary key |
| `title`, `body` | the text taken, raw |
| `changed_at` | newest change in that answer, else the issue's creation |
| `adopted_at` | the database's time of the command |

`b42 adopt` writes in one transaction:

- the row of `adoptions`;
- the title and body of a recorded feature that is still `idea` with no
  `started_at`, or of a recorded bug that is still `recorded` with no
  `text_taken_at`. Each is one `update` with that condition;
- the closing of the open item that says this issue is left alone, with the
  answer `adopted`;
- the clearing of the "told" mark, so that a later change is told again.

`bugs.text_taken_at` is null until the bug lane first takes the text for a
step. The migration sets it for every bug that has a row in `step_runs` or is
not `recorded`. Saving a bug after a tick writes neither title, body nor mark,
as it writes no title or body today.

## Pause and resume (#234)

```text
b42-store    pause.rs: current, pause, resume, carry over; one migration
             (next free number)
b42-runner   runner.rs refuses every run while paused (`RunnerError::Paused`)
b42-wire     agent.rs: that refusal is a wait
b42-queue    engine.rs: `claim` puts nothing in flight while paused
b42-feature  sched.rs: no story takes a slot while paused
b42          `b42 pause`, `b42 resume`; status.rs, stuck.rs; deploy.rs carries
             the pause over a restore
b42-inbox    the pause line in `list`, `batch` and its pane
b42-board    the board's line, the key `p` and its note line; the line in the
             inbox pane
```

| Block | Does | Writes |
| --- | --- | --- |
| Pause (`pause`) | the one place that reads and changes it | `pauses` |
| Runner, claim, scheduler | ask it beside the deploy hold | nothing |
| `b42 pause`, `resume`, key `p` | call the same two functions | through it |
| Status, board, Inbox, stuck | read it | nothing |
| Deploy | copies it into a restored database | the restored copy |

No new crate, dependency or process.

### Data of a pause

`pauses`, one row per pause (all names `ASSUMPTION`):

| Column | Meaning |
| --- | --- |
| `id` | primary key |
| `paused_at` | the database's time |
| `paused_by` | login name on the host |
| `paused_via` | `cli` or `board` |
| `note` | one line, or null |
| `resumed_at` | null while the pause is open |
| `resumed_by`, `resumed_via` | who ended it, and from where |

A unique index allows one row with `resumed_at` null.

### Interface of `pause.rs`

- `current(db) -> Option<Pause>`: the open pause.
- `pause(pool, who, via, note)`: under `hold::lock`. With a pause open, it keeps
  who and since when, and replaces the note only if a new one is given.
- `resume(pool, who, via) -> Option<Pause>`: under the same lock; `None` when
  not paused. The command then says so and exits 0.
- `carry_over(from, to)`: replaces the pauses of `to` with those of `from`,
  in the columns `to` has.

The note is trimmed and loses its control characters before it is stored; an
empty one is null. A missing login name is stored as `unknown`
(`ASSUMPTION`).

## A further agent CLI (#230)

It builds on #229 (the run's agent in `step_runs`) and F190 (limits per CLI).
Neither was in the clone this design was made from; where they built one of the
items below, it is used and not built twice (ADR-0068 to ADR-0070; all
`ASSUMPTION`).

```text
b42-agent             the trait, the contract, the neutral AGENT_HOME
b42-agent-claude      all Claude facts, its default model and effort too
b42-agent-codex       all Codex facts
b42-agent-kimi        all Kimi facts (F367)
b42-agent-template    (new) a copy to start from; in no registry
b42-agent-fake        (new) the fake CLI's adapter, for tests
b42-agents            the one list; lookup by name; feature `fake`
                      tests/: the check on who names an adapter
b42-runner            run mode, session id, window of the run's agent
b42-store             window or budget, hold, expected usage per agent
b42-wire              runners per adapter, generic over runtime and token
b42d                  reads the usage of every routed adapter that can
b42                   `step follow` picks the adapter of the run
b42-herdr             pane kind from the stored run mode
b42-board             cost pane: says which figures an agent lacks
images/agent*         user `agent`; one install step per CLI
images/agent-fake     (new) test image: the agent image and the script
docs/how-to/add-an-agent-cli.md   (new)
```

| Block | Does | Knows adapters |
| --- | --- | --- |
| Registry | name to adapter, step to route | names them |
| Binaries | hand an adapter to runner, follow, board | through the registry |
| Runner, store, panes | work on `&dyn AgentCli` or stored facts | no |
| Adapter | every fact about its CLI | is one |

### What an adapter declares

| Method of `AgentCli` | Gives | Default |
| --- | --- | --- |
| `id` | the name in settings and in the run's row | none |
| `capabilities` | the four of ADR-0069; billed per token | none |
| `launch`, `credential` | argv, home files, variable, Keychain item | none |
| `decoder`, `render_line` | events and readable lines | none |
| `defaults` | model and effort when the settings name none | none |
| `api_hosts` | hosts for the run's allowed list (F184 dropped by the owner, 2026-12-30; no proxy built) | none |
| `login_forms` | further forms of the login for the scan | none |
| `transcript` | the session file, with or without a known id | no file |
| `usage_query`, `plan_reading_file` | plan usage | nothing |
| `permission_prompt`, `allow_tools` | the owner is asked | nothing |

"None" means the adapter must write the method, so that a copy of the template
cannot forget it. `api_hosts` may return no host. The scan of a push already
looks for the raw value and its usual encodings; `login_forms` adds what only
the CLI knows, such as a part of a structured login (SYS-169). (F184 dropped by
the owner, 2026-12-30; the push scan is not built.) `api_hosts` is the method
of #184; if #184 is not built yet, this feature declares both methods and #184
reads them. (F184 dropped by the owner, 2026-12-30; not built.)

`AgentEvent` gains `Session(id)`, for a CLI that reports its own session id.
`Capabilities::plan_readings` becomes `usage_readings`. Billed per token is the
capability of F190 (ADR-0054) and keeps the name F190 gives it. It picks the
limit (ADR-0070): billed, the money budget; else with readings, the plan
window; else neither. A billed adapter also gives the price of its tokens,
where F190 does not take it from the settings.

### The registry

One list holds one constructor per adapter. `adapter(name)` looks up any of
them, routed or not (SYS-161). The routing table stays as it is and only takes
names from the list, as do the names in its error message. `plan_agent()` goes.

### Data (F230)

| Table or column | Holds |
| --- | --- |
| `step_runs.agent` | from #229; null reads as `claude` |
| `step_runs.interactive` | the mode the run really has; old rows: had an id |
| `step_runs.session_id` | chosen, reported by the CLI, or null |
| `step_runs.plan_usage` | null for a billed CLI or one without readings |
| plan usage readings | per agent, as F190 builds it |
| a billed run's dollars | as F190 builds it (SYS-124) |
| money budget | per agent id, in that agent's settings entry |

One migration, next free number.

### The template and the fake

The template is a complete adapter for a CLI that can do nothing optional: it
runs headless, has no readings, is not billed per token and reports tokens (a
billed CLI also declares that and its price, ADR-0070). Its contract test has a
small recorded stream. The guide says: copy the crate to
`crates/b42-agent-<name>`, fill the methods, record a stream, add the line to
the registry, the install step to the images, the entry to the settings and
the Keychain item.

The fake is such a copy. Its registry line and dependency are optional, behind
the feature `fake` of `b42-agents`, so a test build is
`cargo build -p b42 -p b42d --features b42-agents/fake`. Its CLI is a shell
script among the crate's test fixtures, copied into `images/agent-fake`. The
script writes a file, the handoff its prompt names, commits and prints JSONL
with token usage. What else a step demands, such as a failing test for
Reproduce, it takes from the prompt too.

## Bug slots (#441)

```text
b42-bug      policy.rs: `bug_cap`, default 2, at least 1
             lane.rs: reads the cap of a repository for the daemon
b42-store    slots.rs: write the cap, count the slots taken; first.rs: holds
             and what it waits for ask it; one migration (next free number)
b42-runner   runner.rs: refuses a bug run without a free slot, or of a bug
             with a run `running`
b42-wire     agent.rs: a bug lane's run takes a slot, the refusals are waits;
             daemon.rs: one task per tick that may run a step
```

| Block | Does | Writes |
| --- | --- | --- |
| Slots (`slots`) | the cap of a repository, its slots taken | `repos.bug_cap` |
| Runner | judges the slot where the run is recorded | `step_runs.bug_slot` |
| Bug lane (`daemon`) | reads `bug_cap`, gives free slots to bugs | through `slots` |
| First (`first`) | holds features while a slot is free | as before |
| Board, `b42 bug start` | name the wait | nothing |

No new crate, dependency or process. The feature lanes do not change.

### Data of the bug slots

| Table and column | Holds |
| --- | --- |
| `repos.bug_cap` | the cap as the bug lane last read it; 2 until then |
| `step_runs.bug_slot` | true for a run the bug lane recorded; else false |

A slot is taken while its row is `running`. Waiting for CI, the merge queue, an
undo or the owner has no such row (`ASSUMPTION`). A run of `b42 step run` and a
deciding run of auto mode have `bug_slot` false.
