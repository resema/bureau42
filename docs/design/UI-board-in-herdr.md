# UI design: the board in herdr

Status: decided. The owner accepted the click dummy on 2026-12-23
("the clickdummy is nice, proceed with this") and decided Q1 and Q4 and the
layout through comments on the canvas. On 2026-12-24 the owner took the
recommended option for Q2, Q3, Q5 and Q6 ("all asks as you recommend").
Click
dummy source: [prototypes/board](prototypes/board/README.md).

This replaces the `b42 board` pane of [UI-bureau-herdr](UI-bureau-herdr.md)
Q4 A. The owner looked at the `b42 board --demo` prototype (PR #23) and found
it was no herdr integration: one pane of text, with nothing using herdr's
sidebar, tabs or panels. The new design builds bureau42's screen from herdr's
own parts, styled on the owner's herdr.

## 1. The screen

| Part | What it shows | herdr mechanism |
| --- | --- | --- |
| Sidebar, spaces | `bureau`: "2 need you", daemon state; `demo`: what runs | `workspace report-metadata` tokens in `[ui.sidebar.spaces] rows` |
| Sidebar, agents | One row per run (`run-35` working, shape demo F23); an `inbox` row | named run panes, `pane report-metadata`; `agent_panel_sort = "priority"` |
| Sidebar, collapsed | Status dots only, by default | `sidebar_collapsed_mode = "compact"`, `prefix+b` (prefix is `ctrl+space` here) |
| Tab bar | Tabs `1 board`, `2 runs`, `3 plan`, `4 data`; on the right: daemon, need-you count, shipped, cost | `tab_bar_right` command entry: `b42 status --line` |
| board: bureau42 panel | Three views: needs you, running, shipped | a pane running `b42 board` |
| board: inbox pane | Lower left. The selected item with its id in the header (`#24 exception  now`), a note line, `[a]` approve `[s]` send back `[d]` drop; also design decisions (Q6) | a pane running `b42 inbox`; `prefix+i` still opens it as a popup |
| board: chat pane | A Claude session that reads bureau42's state and runs `b42` | a pane running `claude` in `~/dev/bureau42` |
| board: steps panel | A separate, simple panel: both lanes, each step with its count and items; T1 and T2 marked | a pane running `b42 steps` |
| board: PRs pane | Every open pull request bureau42 made, one row each (number, feature or bug, step, what it waits for, CI), and below the list the selected one's brief: its newest handoff (SYS-32, SYS-33) | a pane running `b42 prs`; replaces the daemon pane (UI Q5 A is superseded) |
| runs tab: strip | A fixed strip along the bottom of the tab, 20 % high, in two columns: `daemon` (the `b42d` feed in plain words, 50 %; see the section below) and `cli` (a login shell of the owner's `$SHELL` in the bureau42 checkout, 50 %; from it the owner runs `b42` commands and can start another daemon) | panes labelled `daemon` and `cli`; `b42 up` moves the daemon there (SYS-33, SYS-46) |
| runs tab | One interactive chat window per run, titled on its border, side by side above the strip | SYS-29; Q1 |
| plan tab | The tree milestone, feature, story (`M1`, `demo F54`, `F54.2 slug` with its level in the build order), features without a milestone last; a chat beside it, hidden by zooming the plan pane. No roadmap | `b42 plan` and a `claude` pane, see Q3 |
| data tab: cost pane | Left. Totals (today, since reset, per feature, budget this month), the plan window with a mark at 85 % and its source, `claude` (Claude Code's own `rate_limits`) or `estimate` (the sum of the runs' pu against a window size), plus the 7 day window when Claude Code reports it (shown only, no guard on it), today by step kind, one row per container with the selected run's handoff and transcript (SYS-45) | a pane running `b42 cost`; read only, $4 per pu, budget $200. Source of the window: the status line of an interactive run writes `rate_limits` to `<home>/.b42/rate_limits.json`; the runner records changes in `plan_usage_readings` (`ASSUMPTION`: the status line fires in our container runs, and every run uses the owner's claude.ai subscription login, `CLAUDE_CODE_OAUTH_TOKEN` from `claude setup-token`; with an API key `rate_limits` is absent). A reading holds until its 5 h window resets or 30 minutes pass without a new one (readings older than 7 days are deleted); with none, the pane falls back to the estimate and says `(estimate)` |
| data tab: DB pane | Right, about 35 %. Migration, size, daemon heartbeat, "to watch", row counts per table (SYS-45) | a pane running `b42 db`; read only |
| Toast | A new inbox item, when you are on another tab | `[ui.toast]` (UI Q1) |

Change to an earlier decision: UI Q4 B (sidebar tokens) was dropped in G1,
because herdr loses the tokens on a restart. The daemon now reports them on
every pass, so a restart loses them for one pass only.

## 2. Layout of the board tab

```text
┌ spaces/agents rail ┬ 1 board │ 2 runs │ 3 plan ─────── daemon ● · 2 need you ┐
│ ◆                  │ bureau42 panel     │ chat · bureau42     │ steps        │
│ ●                  │ (needs/running/    │                     │ features …   │
│ ─                  │  shipped)          │                     │ bugs …       │
│ ●                  ├────────────────────┤                     ├──────────────┤
│ ○                  │ inbox · demo F21   │                     │ prs · 4 open │
└────────────────────┴────────────────────┴─────────────────────┴──────────────┘
```

### 2a. The data tab (SYS-45)

The `data` tab sits after `plan`: the `cost` pane on the left and the `db` pane
on the right (`ASSUMPTION`: 65 % | 35 %). `b42 up` builds it once; an existing
workspace gets it on the next `up`, and a tab or pane the owner closed stays
closed (as for `plan`). Both panes are read only and reload every 2 s; `j`/`k`
select a run (cost) or a line to watch (db).

### 2b. The runs tab strip (SYS-46)

The runs tab has no cost line (owner, 2026-12-24); `b42 cost --line` stays as a
command, the data tab and the status line use the cost data. `b42 up` closes a
`cost-line` pane left from an earlier build. The `runs` tab, built by `b42 up`:

```text
┌ spaces/agents rail ┬ 1 board │ 2 runs │ 3 plan │ 4 data ──── daemon ● · 2 need you ┐
│ ◆                  │ runs · step runs open below this line (a few rows)             │
│ ●                  ├─────────────────────┬─────────────────────┬───────────────────┤
│ ─                  │ run-35 · shape      │ run-36 · fix        │ run-37 · check    │
│ ●                  │ demo F23            │ demo F21            │ demo F24          │
│ ○                  │ (a 4th run splits   │                     │                   │
│                    │  the largest down)  │                     │                   │
│                    ├─────────────────────┴──────────┬──────────┴────────────────────┤
│                    │ daemon · b42d  (50 %)          │ cli  (50 %)                   │
└────────────────────┴────────────────────────────────┴───────────────────────────────┘
```

The tab is a fixed pane `runs` at the top, the run panes below it, and the strip
(20 % of the height) along the bottom, in the columns `daemon` and `cli` (a
login shell of the owner's `$SHELL` in the checkout). The `runs` pane prints
one line and waits, so when the last run pane closes the strip stays at the
bottom.

Run panes stand side by side, because herdr splits only right or down:

1. The first run is split off the `runs` pane, downwards; the `runs` pane keeps
   10 % of the area above the strip, and the run pane takes the rest.
2. The second splits the first to the right; the first keeps 67 %.
3. The third splits the widest run pane to the right: three even columns.
4. From the fourth on, the run pane with the largest area splits downwards,
   which fills a grid (G3 caps the runs at 3, so a grid is the exception).

ASSUMPTION: the strip widths 50 / 50 %, the 10 % of the `runs` pane and the
67 % of the first column are not confirmed by the owner. With two runs the
columns stand 67 | 33; the 67 % is chosen so that a third run makes even thirds.

#### The daemon pane says what b42d is doing

Owner decision (2026-12-24, drawn on the design canvas). The pane is what
`b42d` writes to its terminal. Row 1 is a `now` line in amber (`#E0AF68`) that
b42d redraws on every look (5 s): `now  run 35 working: shape demo F23`,
`now  waiting for CI on main before PR #19 merges (queue)` or
`now  idle, next pass 18:30:10`. A running step comes first, then the merge
queue, else idle. Under it the log scrolls with plain words, `HH:MM:SS` then
what happened and why:

```text
18:25:00 run 33 done: shape demo#14 ok
18:26:55 demo#16 stopped: Build rejected, asked you (Inbox)
18:27:30 pass: nothing new to start
18:28:40 queue: PR #19 waits for CI on main
18:29:10 run 34 started: fix demo#17, making the red test pass
18:29:40 pass: nothing else to start, 2 runs busy
18:29:41 run 35 started: shape demo F23, drafting the intent
18:29:41 asked you: T1 for demo F21 (Inbox)
18:29:41 inbox: 3 need you
```

The drawing lists the newest line first. The real pane is a scrolling
terminal, so the newest line is the last one, under the older ones; the `now`
line is kept on row 1 by a terminal scrolling region. Piped (not a terminal),
b42d prints the log lines and a `now  ...` line when its text changes. The feed
reads the database (step runs, inbox items, queue entries) and writes what
changed; it does not act. A `pass:` line comes every 30 s. The first look
learns the state and prints no history. Errors of the loops stay on stderr in
the same pane.

ASSUMPTION: the `why` words of the steps other than `shape` and `fix`
(`design`: writing the design, `cut`: cutting the slices, and so on) are not
confirmed by the owner. The drawing's `toast sent: 3 need you` line is
`inbox: 3 need you` here, because the feed cannot see the toast itself.
Terminals that ignore a scrolling region would let the `now` line scroll away.

The strip is a list of columns (`panes::STRIP`); another column is one more
entry. `b42 up` adds a missing column to an existing strip (split off the pane
of the column before it, to its right).

`b42 up` on a workspace whose `runs` tab was built the old way (the `daemon` pane
on top, or at the bottom with run panes beside it) rebuilds the tab. The run
panes are closed (the daemon opens them again for the runs that still run). A
pane is split off the daemon pane, and the daemon pane is moved below it with
`herdr pane move`. ASSUMPTION: herdr 0.9.5 keeps the process and the ratio of a
moved pane; this needs a check against a live herdr. If the move fails, the
daemon pane is closed and the daemon starts again in a new pane of the strip.

## 3. What you decide

### Q1: Are run panes interactive? Decided: A

The owner chose interactive run panes on the canvas, 2026-12-23.

| Option | Means |
| --- | --- |
| **A. Interactive runs (decided)** | Interactive claude in the container, attached to the pane. herdr sees working, blocked, done. The run goes on by itself if nobody types. A run you typed into is no longer reproducible from its input; what you type is kept in its transcript and counts as input |
| B. Read-only, as decided before | Follow panes; questions go to the board chat |
| C. Read-only, reopen on demand | As B, plus a key that reopens a run as an interactive session |

Consequences: this amends ADR-0005 (one step, not a conversation) and UI Q3.
A step still ends by itself: it commits and exits. A new ADR records the
change once PR #22 (ADR-0005) is merged. ASSUMPTION: the runner keeps the
headless path for CI tests and adds the interactive one for real runs.

### Q2: May the board chat act? Decided: B

| Option | Means |
| --- | --- |
| A. Explain only | It reads state and transcripts; it never runs a `b42` command that changes anything |
| **B. Act on your yes (decided)** | It may answer an inbox item or start a retry only after you say yes in the chat |
| C. Act freely | It answers inbox items itself |

### Q3: When does the plan tab come? Decided: B

UI Q2 B placed a Plan tab in G4. G2 already writes the story plan and loads the
stories into Postgres, so features and stories exist from G2 on. Open was only
when. As built (ADR-0018, ADR-0020) the Plan tab shows milestones, their
features and stories, and a plan chat; the roadmap the options below name is not
built.

| Option | Means |
| --- | --- |
| A. G4, as decided | Nothing in G2 |
| **B. Epics and stories in G2, roadmap after G3 (decided)** | The plan tab lists features and their slices from G2. The roadmap needs time estimates, which nothing measures before F7 and G3 |
| C. All in G2 | Including the roadmap, with estimates marked `ASSUMPTION` |

### Q4: Sidebar. Decided: A

The owner asked to collapse the agents view; herdr collapses the whole
sidebar, so A.

| Option | Means |
| --- | --- |
| **A. Collapsed rail by default (decided)** | Status dots only; `prefix+b` (prefix is `ctrl+space`) opens spaces and agents |
| B. Spaces open, agents hidden | Not offered by herdr 0.9.5 as far as its config shows (`ASSUMPTION`) |

### Q5: G2's demo date. Decided: We 30

The roadmap shows goals as milestones. G2's demo is on We 30, 2026-12-30,
the date the click dummy showed as a placeholder.

### Q6: Do decisions come to you in the inbox? Decided: B

Today the inbox carries T1, T2 and exceptions. Design decisions such as this
document's questions live only in the pull request on GitHub.

| Option | Means |
| --- | --- |
| A. GitHub only | As today: you read the decision PR |
| **B. One inbox item per open question (decided)** | Kind `decision`: the question, the options with the recommended one first, a link to the document. Your answer and note are committed to the PR's document. The PR still merges only on your say |

The click dummy shows B: `PR #29 · decision · Q2: may the board chat act?`.

## 4. Proposed slices

Each is one PR, based on `main`. U2 and U3 come first; the others follow in
any order.

| Slice | Content | Needs |
| --- | --- | --- |
| U2 | herdr config for bureau42's instance: tabs, `tab_bar_right`, sidebar rows with tokens, `prefix+i` popup, collapsed rail; `b42 status --line` | none |
| U3 | The daemon reports workspace and pane tokens every pass | U2 |
| U4 | `b42 board` rewritten as the three-view bureau42 panel | none |
| U5 | `b42 steps`, the steps panel | none |
| U6 | `b42 inbox` as a pane with the note line, beside the popup | none |
| U7 | `b42 up` lays out the board tab: panel, inbox, chat, steps, daemon (since SYS-33 the PRs pane, `b42 prs`) | U4 to U6 |
| U8 | Runs tab: interactive run panes (Q1 A), runner change | ADR for Q1 |
| U9 | Plan tab | Q3, F5 |
| U10 | Decision items in the inbox | Q6 |
| U11 | The PRs pane replaces the daemon pane on the board tab; the daemon moves to a `daemon` pane on the runs tab (SYS-33) | U7, U8 |
| U12 | The strip along the bottom of the runs tab: `daemon` and `cli` columns, the `runs` pane above it, run panes side by side (SYS-46) | U11 |

U1 phase 2 (real data in the old board pane) is dropped.

## 5. Facts this rests on

- herdr 0.9.5 `--default-config`: `[ui.sidebar.spaces]` and
  `[ui.sidebar.agents]` rows with `$name` tokens, `agent_panel_sort`,
  `sidebar_collapsed_mode`, `tab_bar_right` (types zoom, hostname, datetime,
  text, command), `[[keys.command]]` with `type = "popup"`.
- herdr 0.9.5 CLI: `workspace report-metadata --token NAME=VALUE`,
  `pane report-metadata --token NAME=VALUE --title`, `pane rename`.
- The owner's herdr screenshot, 2026-12-23, for the look.
- Not yet tried on a running herdr: how tokens render, and whether a token
  survives until the next pass after a herdr restart.
