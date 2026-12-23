# UI design: the board in herdr

Status: for decision. The owner accepted the click dummy on 2026-12-23
("the clickdummy is nice, proceed with this"). The questions in §3 are still
open. Click dummy source: [prototypes/board](prototypes/board/README.md).

This replaces the `b42 board` pane of [UI-bureau-herdr](UI-bureau-herdr.md)
Q4 A. The owner looked at the `b42 board --demo` prototype (PR #23) and found
it was no herdr integration: one pane of text, with nothing using herdr's
sidebar, tabs or panels. The new design builds bureau42's screen from herdr's
own parts, styled on the owner's herdr.

## 1. The screen

| Part | What it shows | herdr mechanism |
| --- | --- | --- |
| Sidebar, spaces | `bureau`: "2 need you", daemon state; `demo`: what runs | `workspace report-metadata` tokens in `[ui.sidebar.spaces] rows` |
| Sidebar, agents | One row per run (`run-35` working, shape demo#23); an `inbox` row | named run panes, `pane report-metadata`; `agent_panel_sort = "priority"` |
| Sidebar, collapsed | Status dots only, by default | `sidebar_collapsed_mode = "compact"`, `prefix+b` |
| Tab bar | Tabs `1 board`, `2 runs`, `3 plan`; on the right: daemon, need-you count, shipped, cost | `tab_bar_right` command entry: `b42 status --line` |
| board: bureau42 panel | Three views: needs you, running, shipped | a pane running `b42 board` |
| board: inbox pane | The selected item, a note line, `[a]` approve `[s]` send back `[d]` drop | a pane running `b42 inbox`; `prefix+i` still opens it as a popup |
| board: chat pane | A Claude session that reads bureau42's state and runs `b42` | a pane running `claude` in `~/dev/bureau42` |
| board: steps panel | Both lanes, each step with its count and items; T1 and T2 marked | a pane running `b42 steps` |
| board: daemon pane | The `b42d` log | as today (UI Q5 A) |
| runs tab | One chat window per run, titled on its border | SYS-29; see Q1 |
| plan tab | Ideas as epics, Cut's slices as stories, a roadmap with goals, a hideable chat | see Q3 |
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
│ ○                  │ inbox · demo#21    │                     │ daemon · b42d│
└────────────────────┴────────────────────┴─────────────────────┴──────────────┘
```

## 3. What you decide

### Q1: Are run panes interactive?

Runs today are `claude -p` (one shot) in a container; the pane follows the
transcript. ADR-0005 makes Shape one step, not a conversation.

| Option | Means |
| --- | --- |
| A. Interactive runs | Interactive claude in the container, attached to the pane. herdr sees working, blocked, done. A run you typed into is no longer reproducible from its input; what you type is kept in its transcript. Changes ADR-0005 and UI Q3 |
| B. Read-only, as decided | Follow panes; questions go to the board chat |
| **C. Read-only, reopen on demand** | As B, plus a key that reopens a run as an interactive session in its container, for follow-up |

### Q2: May the board chat act?

| Option | Means |
| --- | --- |
| A. Explain only | It reads state and transcripts; it never runs a `b42` command that changes anything |
| **B. Act on your yes** | It may answer an inbox item or start a retry only after you say yes in the chat |
| C. Act freely | It answers inbox items itself |

### Q3: When does the plan tab come?

UI Q2 B placed a Plan tab in G4. G2 already writes `slices.toml` and loads
the slices into Postgres, so epics and stories exist from G2 on.

| Option | Means |
| --- | --- |
| A. G4, as decided | Nothing in G2 |
| **B. Epics and stories in G2, roadmap after G3** | The plan tab lists features and their slices from G2. The roadmap needs time estimates, which nothing measures before F7 and G3 |
| C. All in G2 | Including the roadmap, with estimates marked `ASSUMPTION` |

### Q4: Sidebar

| Option | Means |
| --- | --- |
| **A. Collapsed rail by default** | Status dots only; `prefix+b` opens spaces and agents |
| B. Spaces open, agents hidden | Not offered by herdr 0.9.5 as far as its config shows (`ASSUMPTION`) |

### Q5: G2's demo date

The roadmap shows goals as milestones. G2 has no date; the click dummy shows
We 30 as a placeholder (`ASSUMPTION`).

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
| U7 | `b42 up` lays out the board tab: panel, inbox, chat, steps, daemon | U4 to U6 |
| U8 | Runs tab after Q1 | Q1 |
| U9 | Plan tab after Q3 | Q3, F5 |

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
