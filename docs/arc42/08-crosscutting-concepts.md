# 8. Crosscutting concepts

This file so far holds only the concepts of F141 (ADR-0023), F149 (ADR-0029,
ADR-0030) and F190 (ADR-0054 to ADR-0056).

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

## Limits per agent CLI (F190)

| Holds | Claude runs | Codex runs |
| --- | --- | --- |
| Plan window, unreadable usage, hit usage limit | yes | no |
| Codex month or day budget, missing price | no | yes |
| Deploy hold, same input, invalid settings file | yes | yes |
| `story_cap`, one step per bug or feature lane | yes | yes |

`story_cap` bounds the story runs going on. A story that only waits to Build
for a full limit does not count: `building`, `green_sha` empty, no run going on
and its Build held. A story with a green commit that waits for CI counts
(ADR-0055, ADR-0056).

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
