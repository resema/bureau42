# 5. Building block view

This file so far holds only the blocks of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030) and F201 (ADR-0048). Earlier blocks are described in the ADRs. All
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
