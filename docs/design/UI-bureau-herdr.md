# UI design: bureau42 in its own herdr

Status: decided, 2026-12-23. The owner took every recommendation (Q1 A,
Q2 B, Q3 B, Q4 A, Q5 A, Q6 B). Builds on Part 5 of the
[proposal](../proposals/2026-12-22-bureau42-next.md) (UI concept, versions A,
B, C), which was never discussed. G1 is now done, so this document starts from
what G1 showed on screen
([G1 results](G1-results.md)).

**The aim:** one look at bureau42's herdr tells you what needs you, what is
running, and what just shipped, without opening a terminal command.

## 1. What you decide

Each question has options; the **bold** one was recommended and chosen.

### Q1 — How does "something needs you" reach you?

G1 sends a herdr toast for every new Inbox item. On screen you saw no toast.
herdr reported the first one as `shown`. It reported the next as
`no_foreground_client`, because no client was attached. The docs say only
"Herdr suppresses popups for the active tab."

| Option | Means |
| --- | --- |
| A. In-app herdr toast | Seen only while bureau42's herdr is open on screen, and perhaps not on the active tab |
| **B. macOS notification (`delivery = "system"`)** | Seen even when bureau42's herdr is not open. herdr's docs say it goes "through the current foreground attached Herdr client", so a client must still be attached |
| C. Both, through a small `b42` notifier | The daemon calls macOS directly (`osascript`), and sends the herdr toast as well |

**Toast test, 2026-12-23:** the owner was attached, with a second tab
(`toast-test`) focused and the daemon's tab in the background. herdr reported
"Toast test 3" as `shown`, and the owner saw it on screen. So a herdr toast
works, but herdr hides it while the daemon's tab is the active one. That
explains why G1's first toast was not seen. With option B of Q2 (Board and
Runs tabs), the daemon's tab is in the background most of the time.

ASSUMPTION: B needs an attached client, as the docs say for terminal and
system delivery. If so, only C reaches you when bureau42's herdr is closed.

### Q2 — The overall shape

Today, G1 has one `bureau` workspace with one tab. That tab holds the daemon
pane, and every agent run splits a new pane below it. Run panes are never
closed, so they get smaller with each run. The Inbox is the `prefix+i` overlay.

| Option | Means |
| --- | --- |
| A. Part 5's recommendation as written | Four group tabs (Decide, Plan, Build, Ship), a workspace per feature, overlays |
| **B. Grow tabs with the goals** | Only tabs that have content: G2 adds **Board** and **Runs**. Build, the feature workspace (G3) and Plan (G4) come with their goals. Decide stays the `prefix+i` overlay |
| C. One tab, all panes | As G1 today |

A would build Plan and Ship tabs with nothing in them until G4. B keeps Part
5's structure but builds a tab only when its goal needs it.

### Q3 — Where do agent runs show?

| Option | Means |
| --- | --- |
| A. Split below the daemon (G1 today) | Simple; panes shrink, nothing closes |
| **B. A Runs tab, closed when done** | One pane per running step, as a grid. Each pane closes 10 minutes after its run ends, and the run's transcript stays in `runs/<id>` and is listed on the Board |
| C. Only on demand | No panes; `enter` on the Board opens a run's follow pane |

From G3, a feature's runs move into its feature workspace (Part 5, version B).

### Q4 — The overview

| Option | Means |
| --- | --- |
| **A. A `b42 board` pane** | A ratatui pane on the Board tab: what needs you, what runs, and what shipped today, read from Postgres and refreshed every 2 s |
| B. herdr sidebar tokens | `report_metadata` tokens on workspaces. Dropped from G1 by you; tokens are lost on a herdr restart (spike) |
| C. CLI only | `b42 bug list`, `b42 queue status` |

### Q5 — Where does the daemon run?

| Option | Means |
| --- | --- |
| **A. In a pane, as today** | Its log is visible; `b42 up` restarts it after a herdr restart (fixed in #11) |
| B. As a macOS launchd service | Runs without herdr; the Board shows its last log lines. A herdr restart never stops it |

A for G2: it already works. B becomes worth it when bureau42 must run while
herdr is closed (G5, self-hosting).

### Q6 — How do you review the screens before they are built?

| Option | Means |
| --- | --- |
| A. Text mock-ups only (this document) | As G1 |
| **B. Text mock-ups, then a prototype** | `b42 board --demo`, with fake data in bureau42's herdr, looked at by you before the real data is wired in (prototype-first, Part 5) |
| C. Build directly | Change it after G2 |

## 2. Text mock-ups (recommended options)

### Board tab

```text
┌ bureau ─ Board │ Runs │ 1 ────────────────────────────────────────────────┐
│ NEEDS YOU                                                  prefix+i       │
│ ▸ demo#16  exception: CI red after retry          [retry] [drop]          │
│                                                                           │
│ RUNNING                                                                   │
│ ● demo#17  fixing     run 34   0:41   0.02 pu                             │
│ ◐ demo#18  red        waiting for CI on 5b6f9a5                           │
│ ◐ queue    PR #19     CI on main                                          │
│                                                                           │
│ SHIPPED TODAY                                       3 bugs · 0.22 pu      │
│ ✓ demo#10  rounding of exact halves     3.5 min   PR #11  5dc864b         │
│ ✓ demo#12  discount loses a cent        3 min     PR #13  aebd86f         │
│ ✓ demo#14  odd VAT rates rounded        3 min     PR #15  b25bcb1         │
│                                                                           │
│ daemon ● 08:29:40  last pass ok                                           │
└───────────────────────────────────────────────────────────────────────────┘
```

`enter` on a running line opens its run pane in the Runs tab. On a shipped
line, `enter` shows the PR and the red and green proof links.

### Runs tab

```text
┌ bureau ─ Board │ Runs │ 1 ────────────────────────────────────────────────┐
│ run 34 · demo#17 fix            │ run 35 · demo#19 reproduce               │
│ == session started              │ == session started                       │
│ -> Bash  cat /context/*.md      │ -> Bash  git ls-files                    │
│ -> Bash  sed -n 60,80p model.py │                                          │
│ > Changed round_money to …      │                                          │
└─────────────────────────────────┴──────────────────────────────────────────┘
```

## 3. What it costs

- **Board pane:** a new ratatui TUI in `b42`, the same stack as the Inbox TUI.
  It reads existing tables; it needs no new data except a daemon heartbeat row.
- **Runs tab:** `b42-herdr`'s pane manager places panes in a second tab and
  closes them after the run ends. herdr has `tab create` and `pane close`
  (verified with the CLI).
- **Notification (C):** about 30 lines in `b42-inbox`'s notifier.
- **Proposed placement:** this is the first slice of G2, before the Shape step.
  G2's T1/T2 items appear in "needs you" without further UI work.

## 4. Facts this rests on

- G1's screen, run panes, Inbox overlay and `b42 up` behaviour: G1 results,
  PRs #10 and #11.
- herdr 0.9.5: tabs, workspaces, `pane split`/`close`, `notification show`
  and its reasons, `[ui.toast] delivery` (off, herdr, terminal, system). Source:
  herdr's CLI help and its docs (configuration, CLI reference, socket API).
- Panes keep their labels but lose their programs on a herdr restart: herdr
  pane spike, Part 8.2.

## 5. U8: how the runner runs a step interactively

Implements ADR-0009. Env `B42_RUN_MODE` (`headless`, `interactive`) picks the
mode. `ASSUMPTION`: the default stays `headless` until a real interactive run
was done.

- **Command.** `claude <prompt> --session-id <uuid> …` (no `-p`, no
  `--output-format`), in `docker run -d -t -i --init --name b42-run-<id>`,
  not `--rm`; the runner removes the container once the result is collected.
  The run's `step_runs.session_id` holds the uuid.
- **Permissions.** `--permission-mode acceptEdits` with a fixed allowlist
  (`runtime::INTERACTIVE_ALLOWED_TOOLS`: file tools, and Bash for `git`, `uv`
  and a few read-only programs), not `--dangerously-skip-permissions`: an
  interactive session shows that mode's warning and waits for someone to
  accept it (seen in the first real run, 2026-12-24). Owner's choice. Anything
  outside the allowlist asks in the run pane; herdr shows the run as blocked.
  `ASSUMPTION`: the steps need no other program.
- **Permission prompts.** Amended by ADR-0010: herdr cannot see that the
  attached run waits (the pane's process is `docker attach`), so the command
  also loads a `PermissionRequest` hook (`--settings`). The hook script
  (`<home>/.b42/permission-hook.sh`) writes each request to
  `.b42/permission/<n>.request.json` and waits for `<n>.answer`; the runner
  raises an inbox item of kind `permission` (`allow`, `deny`) and writes the
  answer file when the owner answers. The command also has `--add-dir
  /context` and `Bash(cd:*)`. A dialog answered in the pane closes its item.
- **Pane.** An interactive run's pane runs `docker attach
  --detach-keys=ctrl-] b42-run-<id>` (`ASSUMPTION`: ctrl-]); a headless run's
  pane keeps `b42 step follow`. One function, `panes::pane_command`, decides.
- **Transcript and usage.** The runner tails the session JSONL under the
  mounted home, `.claude/projects/<dir>/<uuid>.jsonl` (`ASSUMPTION`: `<dir>` is
  `-work`; the lookup takes the first match), appends each line to
  `runs/<id>/transcript.jsonl` and meters usage from it.
- **End.** Done when the last turn ended (`stop_reason` `end_turn`) and no new
  line came for `B42_IDLE_GRACE_S` (default 30, `ASSUMPTION`); the runner then
  runs `docker stop` and goes on as after a headless run. A typed line resets
  the grace. Budget and timeout still kill.
- **Typed input.** A plain-text `user` entry after the first prompt sets
  `step_runs.typed_into`; the Board marks the run with `✎` (SYS-9: such a run
  counts as having new input; the rerun rule itself is still open, see the
  TODO in `run_step`).

## 6. U9: plan tab

Owner decision (Q3 B, 2026-12-24): "epics and stories in G2, roadmap after
G3". The tab lists features as epics and their slices as stories. The roadmap
with time estimates is not built.

- **Pane.** `b42 plan` (`--demo` for fake data) reads Postgres every 2 s: each
  feature that is not `dropped` (an epic, with its state; `shaped` and `cut`
  are marked `◆`, the owner's touches T1 and T2) and, under it, its rows of the
  `slices` table in the order of `slices.toml` (a story: id, title, the slices
  it comes after, the number of paths, the state). The last line says
  `roadmap after G3`. Keys: `j`/`k` (or arrows) move, `enter` or `space` folds
  the epic, `q` quits. Nothing is written.
- **Tab.** `b42 up` adds a `plan` tab next to `board` and `runs`: the pane
  `plan` (`b42 plan`) on the left, the pane `plan-chat` (`claude` in
  bureau42's checkout, as the board's chat) on the right. The chat keeps about
  40 % of the width (`ASSUMPTION`, as the other ratios). Its label differs from
  the board's `chat` because panes are found by label in the whole workspace.
  Like the board tab, it is restored by herdr as plain shells and started again
  on `b42 up` and on every daemon pass. A workspace built before U9 gets the
  tab on the next `up`; a `plan` tab or pane the owner closed is not recreated.
- **Hiding the chat.** Zoom the plan pane (herdr's pane zoom); the chat is
  hidden until the zoom is switched off. No code of ours.
- **Stories have no size.** `ASSUMPTION`: neither `slices.toml` nor the
  `slices` table has a size, so a story shows its path count (`2p`) instead.
  A size would be a change to Cut (F5), not to this pane.
- **Slice states.** F5 writes only `waiting`; the pane colours `shipped` green,
  `building` yellow, `ready` blue and anything else dim (`ASSUMPTION`: G3 names
  the states).

## 7. U10: decision items

Implements the owner's answer to UI design Q6 B (2026-12-24): one inbox item
per open question of a decision PR.

- **Source.** Open PRs labelled `decision` (`ASSUMPTION`: the label) on a
  registered repository, bureau42's own included. The daemon's decision pass
  (every 30 s, `b42_wire::decisions`) reads the PR's changed `docs/**/*.md`
  files on the PR branch.
- **Question.** A heading `### Q<n>: <question>` that does not end with
  `Decided: <X>`. Its options are the rows of the table under it
  (`| Option | Means |`, first cell `A. label`); the bold row is the
  recommended one and is listed first. A question without a table is not
  raised (an item needs two options).
- **Item.** Kind `decision`, subject `PR #<n>`, title `Q<n>: <question>`.
  Options are the letters, recommended first (`B`, `A`, `C`); the body has
  the question's own text from the document (before and after the table), then
  each option's label and meaning, the recommended one marked. It has no link
  (SYS-30). One item per repo, PR, document and
  question (`decision_items`, migration `0017`): a pass never raises it twice.
  The board's needs-you view shows `◆ PR #29 Q2: ...` with
  `design decision · <k> of <m> open` under it (k open of m questions of
  the PR, refreshed every pass).
- **Answer.** In the pane press `1`..`9` (the position) or use
  `b42 inbox answer <id> <letter> [--note ...]` (the letter is not case
  sensitive). The next pass commits it to the PR branch with the contents API
  (`gh api -X PUT`), message `Q<n> <X> decided by the owner`: the heading gets
  `Decided: <X>` appended, the chosen row gets `(decided)` inside its bold,
  and the note goes in a line under the table, `Owner's note (<date>): ...`.
  The PR is never merged. A commit that fails (PR closed, file gone) is
  logged and tried again on the next pass.
- **Decided elsewhere.** When the heading has `Decided:` by someone else, the
  open item closes itself with that answer and the note `decided on GitHub`.
- **Not handled.** An open item whose PR was merged, closed or lost its label
  stays open and its commit fails (`ASSUMPTION`: the owner drops it by
  answering; a self-close for that case is not built).

## 8. Inbox items are self-contained

Owner, 2026-12-24 (SYS-30): the owner decides from the item alone. The body
of every inbox item holds what is proposed or happened, its context, each
option and what it does; it never sends the owner to GitHub, a pull request,
a commit, a file or a document.

- **T1 (intent):** the whole intent the Shape step wrote (title, vision,
  assumptions, acceptance demo) and the new StR and SYS entries with their
  text.
- **T2 (cut):** every slice (id, title, what it does, `after`, paths), the
  text of the ADRs the feature adds, and why T2 needs the owner.
- **Exceptions:** what happened, what was tried, the error text, and what
  `retry` and `drop` do.
- **Decisions (U10):** the question's context and every option in full.
- **Length:** a body is stored up to 64 KB, then cut with a `… (cut)` line.
  The inbox pane keeps the title in view and scrolls the body with J and K
  (PgUp and PgDn still work); the kind line shows `lines a-b of n` when it
  does not fit.
