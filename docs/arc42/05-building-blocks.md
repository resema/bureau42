# 5. Building block view

This file so far holds only the blocks of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030), feature #184 (ADR-0038, ADR-0039) and feature #209 (ADR-0065).
Earlier blocks are described in the ADRs. All names of new items below are
`ASSUMPTION`.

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

## Limit and scan (#184)

```text
b42-egress (new)    the proxy: library and binary, no database
b42-scan (new)      what is new in a commit range, and what is secret in it
b42-agent           adds `Logins`, `AgentCli::api_hosts`, `Launch.env`
b42-agent-claude    `api.anthropic.com`; turns off non-essential traffic
b42-agent-codex     `api.openai.com`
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

### Interfaces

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
