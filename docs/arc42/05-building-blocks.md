# 5. Building block view

This file so far holds only the blocks of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030) and F188 (ADR-0043). Earlier blocks are described in the ADRs. All
names of new items below are `ASSUMPTION`.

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

### Data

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

1. a deploy's hold;
2. a hit usage limit, with the time it ends;
3. no current reading of the plan usage, for which `usage::guard` refuses every
   run: with a recorded read error, `the plan usage cannot be read: <why>`;
   without one, `the plan usage is not known yet` (the daemon reads it before it
   starts a run). Neither names a time;
4. the plan window, as `usage::guard` judges the step: with the reset time when
   the window alone is at the limit; with no time when only the runs in flight
   leave no room;
5. CI, while the bug is `reproducing`;
6. the running step of another bug of its repository;
7. nothing: it starts on the daemon's next pass.

If the window cannot be judged at all, as with an invalid settings file, that
error is the wait. The function never falls through to 7 on an error. It reads
nothing from Claude Code: the command answers at once, and the daemon's
`run_step` reads the usage as for every run (SYS-38). So right after an idle
time the answer can be "not known yet" although the next pass then starts the
step.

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
