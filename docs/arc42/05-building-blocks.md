# 5. Building block view

This file so far holds only the blocks of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030) and F199 (ADR-0058, ADR-0059). Earlier blocks are described in the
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
  live.dump                  mode 0600
```

The fixed list is `HOME`, `PATH`, `SHELL=/bin/sh`, `USER`, `LOGNAME`, `TERM`,
`LANG`, `TZ`, `TMPDIR`, `B42_HOME`, `B42_RUNS_DIR`, `B42_CONFIG` (a file that
is not there), `B42_REPO_DIR` (the folder), `B42_DATABASE_URL`,
`GH_CONFIG_DIR` (empty), `DOCKER_HOST` (leads nowhere) and `B42_USAGE_CLAUDE`
(the stand-in). `herdr` also gets `XDG_CONFIG_HOME` as always.
