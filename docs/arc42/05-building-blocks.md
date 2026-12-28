# 5. Building block view

This file so far holds only the blocks of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030) and F190 (ADR-0054 to ADR-0056). Earlier blocks are described in the
ADRs. All names of new items below are `ASSUMPTION`.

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

## A limit per agent CLI (F190)

```text
b42-agent           Capabilities: adds `billed_per_token`
b42-agent-claude    false
b42-agent-codex     true
b42-store
  usage.rs          the plan window; counts Claude's runs only
  budget.rs         new: the Codex budgets, prices, spend and cost
  settings.rs       adds the budget keys and `codex_price`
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

### Interfaces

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

### Data

| Column of `step_runs` | Meaning |
| --- | --- |
| `agent` | `claude` or `codex`; default `claude`, so old rows are Claude's |
| `cost_usd` | dollars of a Codex run; null for a Claude run |
| `cost_estimated` | true while `cost_usd` is the expected spend |

Settings file of the host, read at each use:

| Key | Meaning |
| --- | --- |
| `codex_monthly_budget_usd` | 0 or more; $10 without the key |
| `codex_daily_budget_usd` | 0 or more; no daily limit without the key |
| `codex_price."<model>"` | `input`, `cached_input`, `output`, $ per million |

`ASSUMPTION`: a price entry needs all three. The settings file takes these keys
and `[agent]` together, which needs #189.
