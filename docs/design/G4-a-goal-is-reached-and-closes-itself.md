# G4 design: a goal is reached and closes itself

Names: see [ADR-0020](../arc42/09-decisions/ADR-0020-names-levels-and-ids.md)
(slice is now story, product goal is now milestone).

Status: decided, 2026-12-25. The owner took every recommendation ("go with
recommendations"): Q1 to Q13 are A, and no choice in section 2 was vetoed.
Numbers marked `ASSUMPTION` (the demo bar) stay assumptions until measured.
Measured on 2026-12-26, bar met: [G4 results](G4-results.md).
Goal G4 of the
[proposal](../proposals/2026-12-22-bureau42-next.md) (Part 6), with the flow
of Part 4.2 (the Accept and monitor line), principles 4.1 (1, 6) and the Plan
group of Part 5.2. It builds on [G3](G3-three-slices-build-in-parallel.md)
and its [results](G3-results.md).

**The demo:** two seeded features carry one goal. G3 builds them. Accept
checks each feature's acceptance demo on the merged `main`, with no owner
touch. When the second feature is accepted, the goal closes itself. Later a
commit breaks an accepted scenario on `main`. The monitor sees it, opens one
bug, the bug lane fixes it, and the goal is closed again. You can regroup a
feature into another goal in the Plan tab, with no pull request.

G4 ends at a closed goal and a watching monitor. Self-hosting is G5.

## What G3 leaves behind

| What | Where | State today |
| --- | --- | --- |
| Feature states | `crates/b42-feature/src/state.rs`: `idea` to `planned`, `building`, `built`, `exception`, `dropped` | `built` is final. Nothing runs after it |
| `built` check | `sched.rs`, `built()`: all slices `shipped` (or `satisfied`) and CI green at the merge commit of the last slice | Judges CI, not the acceptance demo |
| Acceptance demo | `docs/features/<n>/feature.md`, section `## Acceptance demo`, Given/When/Then, written by Shape (`playbooks/shape.md`) | Prose. Cut makes the last slice's scenarios stand for it (`playbooks/cut.md`) |
| Bug lane | `crates/b42-bug`: issue labelled `bug`, red test, fix, queue (SYS-1 to SYS-15) | Reused as is |
| Test and Build steps | `crates/b42-feature/src/slice.rs`, `playbooks/test.md` | A step that writes tests only, under a paths check and a CI proof |
| Plan tab | `crates/b42-board/src/plan.rs` (UI design section 6): features as epics, slices as stories, read only, "roadmap after G3" | No goals, no writes |
| Goals | Nowhere. v1 had milestones as headings in a git file | New |
| Monitor | Nowhere | New |
| Reports | `b42 feature report <n>` reads Postgres ([G3 results](G3-results.md)) | The model for the G4 report |
| SYS and ADR numbers | SYS-1 to SYS-46, ADR-0001 to ADR-0016 | Next free: SYS-47, ADR-0017 |

`docs/requirements/stakeholder.md` does not exist in this repository. G4 adds
no StR; new requirements are SYS only. Shape creates the StR file when a
feature first needs it.

## 1. What you decide

Each question has options; the **bold** one is recommended and was chosen.

### Q1 - What does Accept run, and who judges?

Today `built` means CI is green on `main`. The last slice's tests came from
the acceptance scenarios, so Accept can only add value if it is independent
of the slices that made the code.

| Option | Means |
| --- | --- |
| **A. An agent step writes acceptance tests from `feature.md`; CI judges** | New step `accept`: input is the `## Acceptance demo` and the public interface only, not the slice tests. It writes `tests/acceptance/<n>/` and nothing else, on branch `accept/<n>`. The tests merge through the queue. Green on `main` is the verdict. A test file is also what the monitor re-runs |
| B. Re-run the existing tests | A daemon check, no agent. Cheap, but it proves what `built` already proved |
| C. An agent walks the scenarios and says pass or fail | Judges in prose what CI can show. No test is left for the monitor |

### Q2 - What happens when an acceptance test is red?

| Option | Means |
| --- | --- |
| **A. A bug issue per failing scenario, fixed by the bug lane; at most 2 rounds** | The daemon opens an issue labelled `bug` with the scenario and the test output. The bug lane (G1) fixes it. After the merge Accept re-runs. A second red round is an Inbox exception. No new machinery |
| B. New slices through Cut | Right when the plan was wrong, but it brings back T2 and a design PR for a one-line gap |
| C. An Inbox exception at once | Every red is a touch |

### Q3 - Which feature states come after `built`?

| Option | Means |
| --- | --- |
| **A. One: `built` to `accepted`** | `accepted` is final for a feature. `done` is a goal word |
| B. Two: `accepted`, then `done` | `done` = accepted and the monitor green. A state that flips back on every monitor alarm |
| C. None: `built` plus a flag | No state change; every reader must know the flag |

### Q4 - What is a goal, and where does it live?

Part 4.1 (1): a goal is a named outcome with a demo, a *tag* on features, not
a container, regrouped any time with no PR.

| Option | Means |
| --- | --- |
| **A. A Postgres row; a feature has at most one goal** | Tables `goals` (name, demo sentence, state `open` or `closed`) and a `goal_id` on `features`. Regroup is moving a tag, as v1's rule "an increment belongs to one milestone". Nothing in git (decision 2) |
| B. A Postgres row; a feature has many goals | A real tag. Closing and counting get harder; "drag" is ambiguous (move or add) |
| C. A file in git | Reviewed, but every regroup is a PR, which the proposal rules out |

### Q5 - How does a feature get its goal?

| Option | Means |
| --- | --- |
| **A. `b42 goal` commands and the Plan tab** | `b42 goal new "<name>" "<demo>"`, `add`, `move`, `rename`. A feature without a goal is allowed and just never closes anything |
| B. A GitHub label `goal:<name>` on the feature issue | Visible on GitHub. A second place to keep in step with Postgres |
| C. Shape proposes a goal at T1 | An agent guesses a planning choice; adds a question to T1 |

### Q6 - When does a goal close itself?

| Option | Means |
| --- | --- |
| **A. It has at least one feature, every feature is `accepted` or `dropped` (at least one `accepted`), and `main` is green** | No touch. It reopens when a feature is added to it or a monitor bug opens on one of its features. Owner, 2026-12-25: a dropped feature has no goal link, so "every feature is `accepted` or `dropped`" reads as "every feature still in the goal is `accepted`"; a goal whose features were all dropped has none left and stays open |
| B. As A, plus a T3 for you | A third touch; against "closes itself" |
| C. As A, plus a goal-level scenario run | The goal's demo sentence is a test too. More to write, and goals are small in the demo |

### Q7 - What does the monitor watch?

The demo project is a Python library with no runtime and no deploy. Part 4.2
speaks of the "running product"; here there is none.

| Option | Means |
| --- | --- |
| **A. `main` only: CI after every merge, and the acceptance tests of every accepted feature once a day (`ASSUMPTION`: 24 h)** | Catches a merge that breaks an accepted scenario, and drift (a dependency, the clock). Plain daemon code, no LLM (RC4) |
| B. As A, plus probes of a running app | Needs a deployed product. Build it when a real project has one |
| C. After every merge only | Misses drift; simplest |

### Q8 - What does the monitor open?

| Option | Means |
| --- | --- |
| **A. A `bug` issue, one open per failing test, no duplicates** | Goes straight into the bug lane (SYS-1). The title names the feature and the scenario. The goal reopens until it is fixed |
| B. An idea in the Inbox | You decide each time; a touch per alarm |
| C. Only mark the goal open | Nothing fixes it |

### Q9 - What is the feature graph?

Features have no dependencies on each other today. Only slices have `after`,
inside one feature.

| Option | Means |
| --- | --- |
| **A. A tree: goal, its features, their slices; the slice DAG as levels, as `b42 feature` draws it** | Reads existing data. No arrows between features: `ASSUMPTION` that features of a goal are independent |
| B. A feature DAG | Adds `after` to features and to Cut and Shape. A design change to G2, for arrows the demo does not need |
| C. A table only | Least work; nothing "graph" about it |

### Q10 - How do you regroup in the Plan tab?

The Plan tab is a ratatui pane inside herdr. Whether herdr passes mouse
events to a pane is not known (`ASSUMPTION`: unchecked).

| Option | Means |
| --- | --- |
| **A. Keyboard move first: `m` grabs a feature, `j`/`k` choose the goal, `enter` drops it; mouse drag if a spike shows herdr forwards the mouse** | Works in every case. The Plan tab gets its first write (`goal_id`) |
| B. Mouse drag only | Matches "drag regroup" in Part 6; dead if herdr does not forward the mouse |
| C. `b42 goal move` only | No pane work; no "drag" |

### Q11 - The demo bar

| Option | Means |
| --- | --- |
| **A. As in section 4** | Numbers marked `ASSUMPTION`, from the G3 measured costs (a Test run about 0.07 pu) |
| B. A looser budget | If a measured cost misses, propose the new bar openly (never read a miss as met) |

### Q12 - The build plan

| Option | Means |
| --- | --- |
| **A. B1 to B8 of section 5** | B2 to B5 and B6 can overlap after B1 |
| B. Fewer, larger PRs | Fewer reviews, harder to test one thing |

### Q13 - Containers for the orchestrator's own workers

Owner decision (2026-12-25): the Claude Code workers that write bureau42's
pull requests keep running on the host, in their own worktrees, until G5.
bureau42's own steps already run in containers. The question for G4 is only
what G5 must bring.

| Option | Means |
| --- | --- |
| **A. G5 moves all code work into bureau42 steps** | Self-hosting runs every change as a containerized step; no separate worker setup |
| B. A worker container before G5 | Each worker's build and tests run in the step image with only its worktree mounted |
| C. Nothing changes in G5 | Workers stay on the host also after self-hosting |

Today the isolation is by convention: one worktree and one build directory per
worker, and rules in each brief (never touch the owner's herdr config, no
`b42e up/down`). On 2026-12-24 a read-only `herdr pane list` reached the
owner's own herdr through the session's environment; nothing changed.

## 2. Choices I made - for you to veto

| Choice | Why |
| --- | --- |
| The Accept PR merges through the queue on its CI proof, no owner approval, demo project only | As slices (ADR-0013) and bugs (ADR-0002) |
| Accept runs on a feature as soon as it is `built`, no waiting for other features | Features stay independent |
| Accept uses the runner's default model, budget and timeout, with no Accept cap; a cap is set after the first real runs are measured (owner decision 2026-12-25) | As Test and Build |
| The acceptance step may write only under `tests/acceptance/<n>/`; the daemon rejects anything else, one rerun, then an exception | As SYS-39 for slices |
| A rerun needs new input; identical reruns are refused | Principle 7, SYS-9 |
| Monitor bugs carry the label `bug` and a marker line `monitor:<feature>:<test>` for the dedupe | The issue is the only record the bug lane reads |
| A goal's state and tags are Postgres only; `b42 goal list` and the Plan tab read it | Decision 2 |
| A dropped feature leaves its goal: the drop clears `goal_id` in the same write, so the goal no longer counts it (owner, 2026-12-25; it was an `ASSUMPTION` before) | Else one dropped idea blocks a goal for ever |

## 3. How it works

```text
 built ──► Accept step ──► CI on accept/<n> ──► queue ──► main
           (agent: tests    (green = the          │
            from scenarios)  scenarios hold)      ▼
                                   red ──► bug issue ──► bug lane ──► rerun
 accepted ──► goal check (daemon): all features accepted, main green ──► closed
 monitor (daemon): CI after each merge, acceptance tests daily
     red ──► bug issue (one per failing test) ──► goal reopens ──► closes again
```

| Part | Does | New in G4 |
| --- | --- | --- |
| `b42d` daemon | runs Accept, opens bugs, closes and reopens goals, runs the monitor pass | accept lane, goal pass, monitor pass |
| agent container | one step, a context pack in, a commit out | playbook `accept.md` |
| `b42` | goals and the Plan tab | `b42 goal`, `b42 goal report`, `b42 plan` writes |
| target repo | `accept/<n>` branch and PR; `tests/acceptance/<n>/` | none beyond that |

### The Accept step

The context pack holds the feature's `## Acceptance demo`, the repository's
public interface (module and function names, docstrings) and the test
command from `bureau42.toml`. It does not hold the slice tests or the slice
diffs. The agent writes one test per scenario, named with the scenario's
line, under `tests/acceptance/<n>/`.

The daemon then checks, as for slices: only that path changed, no `never:`
path, the test command passes on the updated branch. A test that is red on
`main` is not a failed Accept: it is a finding (Q2); until B3 it raises an
Inbox exception (owner decision 2026-12-25). A test file that does not run,
or runs no scenario, is a rejected result and gets one rerun. So a green run
counts only when its JUnit report shows acceptance tests that ran and passed,
at least one in every test file; skipped tests do not count, and a missing or
unreadable report is rejected. That each scenario has its own test is not
checked. Decided (owner, 2026-12-25): that check, which needs a
machine-readable list of scenarios and their tests, is not built now; today's
check (every test file Accept wrote has a test that passed) stays, and the gap
stays open. Keeping the slice tests out of the agent's input is a playbook rule,
and a feature with no `## Acceptance demo` raises an Inbox exception (owner
decision 2026-12-25).

The demo's scenarios must be runnable as plain tests (owner decision
2026-12-25): Shape already writes them as one-line Given/When/Then with
concrete values (see feature 4 in `demo/seeds/features/`).

`ASSUMPTION`: a red `main` after the Accept merge, and a failed Accept queue
entry, each raise an Inbox exception (ADR-0017). Decided (owner, 2026-12-25):
both stay `ASSUMPTION`; a short yes/no proposal for each follows after the G3
B7 rerun.

The demo repository's baseline runs CI on `accept/**` pushes too (commit
`a0c7121` in `resema/bureau42-demo`), so a live Accept gets CI.

### Goals

A goal has a name, one demo sentence (what is true when it is reached) and a
state. The goal pass runs every 30 s with the daemon's other passes. It sets
`closed` when Q6 A holds and `open` when it stops holding. It writes the time
of each change, so the report can show it. Closing makes no Inbox item; the
Board shows it in a line.

### The monitor

On every merge to the default branch of a registered repository the daemon
reads CI for the merge commit. Once a day (`ASSUMPTION`: 24 h) it runs the
acceptance tests of every accepted feature on the head of `main`. A red
result is matched to its feature by the test path. If no open `bug` issue
carries the marker, it opens one; the goal of that feature reopens. The
bug lane takes it from there.

What it does not do: it does not look at a running app, because the demo
has none. That is said openly: for this project the monitor is a
regression watch on `main`, not production monitoring. Q7 B is the extension
for a project that deploys.

### The Plan tab

The existing pane (UI design section 6) keeps its keys. G4 changes:

- Level one is the goal, with its state and a count `2 of 3 accepted`.
  Features without a goal sit under `no goal`.
- Level two is the feature (state; `accepted` green, `built` blue); level
  three is the slice, with the slice DAG shown as levels (Q9 A).
- `m` grabs the feature under the cursor; `j`/`k` move to a goal; `enter`
  writes `goal_id`; `esc` cancels. The write is a single update, and the
  pane reloads on its 2 s pass.
- `space` marks or unmarks the feature under the cursor (a `✓` on its row). Any
  number of features can be marked, from any group, also features that already
  have a goal. `space` on a goal or slice row does nothing. `enter` still folds.
- `n` makes a goal (name, demo sentence) in a prompt on the last line and puts
  every marked feature in it; with nothing marked it makes an empty goal.
  `esc` in the prompt writes nothing and keeps the marks; success clears them.
  The goal and the `goal_id` of the marked features are written in one database
  transaction (`goal::create_with`, which applies the rules of `b42 goal add`
  and `move`): if one feature may not move (a dropped one, one that is gone),
  nothing is written, not even the goal, and the pane says why. The marks of a
  feature that vanishes on a refresh are dropped. `--demo` stays read-only.
- Owner decisions of 2026-12-25: the group `no goal` stays, last, shown only
  while it has a feature; keyboard only (no mouse); the footer is short (it fits
  in 50 columns: `j/k · enter fold · space mark · m move · n goal`, `q` and
  `esc` still quit). Decided (owner, 2026-12-25): no `q quit` hint in the
  footer; the short footer stays. The plan drawing shows the goal tree
  (goal, epics, stories, `no goal` last), in the words of ADR-0020 (milestone,
  feature, story): redrawn on 2026-12-25.
- Decided (owner, 2026-12-25): taking a feature out of its goal in the Plan
  tab is not wanted, so it stays impossible (the CLI has no way either).
- No chat pane change.

Why not a drawn graph with arrows: a terminal pane cannot draw arrows
between features without a layout engine, and Q9 A has no cross-feature
edges to draw. The slice levels are the same drawing `b42 feature` already
uses.

## 4. The demo bar

`ASSUMPTION`: every number is mine, derived from G3's measured costs, not
measured for G4 (Q11 A). Measured by `b42 goal report <goal>`, which reads
Postgres, as `b42 feature report <n>` does for G3. A missed bar is never read
as met: say so in the results and propose the change openly.

| Item | Bar |
| --- | --- |
| Features | two, tagged with one goal, from `built` to `accepted` |
| Touches | zero (every Inbox answer and permission prompt counts) |
| Accept cost | at most 0.20 pu per feature (one Test run was about 0.07) |
| Accept time | at most 20 minutes per feature, `built` to `accepted` |
| Goal close | within 2 minutes of the last feature being `accepted` |
| Monitor | one seeded break on `main` found within 15 minutes of its merge (daily run triggered by hand for the demo), one bug issue, no duplicate |
| Reopen | the goal is `open` while the bug is open, `closed` after the fix merges, with no touch |
| Regroup | one feature moved to another goal in the Plan tab; one row changed, no pull request, no commit |

2026-12-25 (owner), before the B8 run: the Accept cost bar is raised from 0.15
to 0.20 pu per feature, because the one real Accept run so far used 0.149 pu.
Touches count from each feature's `built` on; earlier ones are listed, not
counted.

## 5. Build plan

Small pull requests, each with its own test. Q12 A. B1 first; B2 to B6 can run
in parallel after it where noted.

| PR | Contents | Test |
| --- | --- | --- |
| B1 | Migration: `goals`, `features.goal_id`, state `accepted`; `b42 goal new/add/move/rename/list` | Store test of the check and the one-goal rule; CLI round trip against Postgres |
| B2 | Accept step: runner step `accept`, `playbooks/accept.md`, context pack without slice tests, paths check, `accept/<n>` PR through the queue; `built` to `accepted` on green | Lane test with the G3 fakes: green gives `accepted`; a write outside `tests/acceptance/<n>/` is rejected once, then an exception; an identical rerun is refused |
| B3 | Red path: a failing scenario opens a `bug` issue with the scenario and output; Accept re-runs after the fix; a second red round is an exception | Fake forge: red opens one issue; a second pass opens none; the second red round raises one Inbox item |
| B4 | Goal pass: close when Q6 A holds, reopen when it stops; times stored | Table-driven test over feature states (none, mixed, all accepted, dropped, a feature added) |
| B5 | Monitor pass: CI per merge, daily acceptance run, dedupe marker, bug issue, goal reopen | Fake forge and clock: red after merge opens one bug; same red a day later opens none; green again closes the bug path |
| B6 | Plan tab: goals level, `m` move, `space` mark, `n` new goal (with the marked features, one transaction); spike note on mouse events in herdr | Render snapshot; a move writes `goal_id`; cancel writes nothing; a goal with marked features is all or nothing. The spike result goes in section 8 |
| B7 | `b42 goal report`; demo seed of a goal with two features; `b42 demo reset` clears goals and `accept/<n>` branches | Report test on seeded rows; reset test |
| B8 | The live bar run (below) | The bar in section 4 |

B8 does, in bureau42's own herdr (never the owner's):
seeds the goal and the two features, lets G3 build them, and writes down
`b42 goal report` as `docs/design/G4-results.md`. It starts the daily monitor
run by hand once on a clean `main`, pushes one seeded break to the demo's
`main` (owner, 2026-12-25; see "B8: the run"),
waits for the bug, lets the bug lane fix it, and records the goal reopening
and closing. It counts touches. It then moves one feature between goals in
the Plan tab. A missed item is reported as missed, with a proposed new bar.

### B8: the run

Built by B7: `b42 milestone report <number>`, `b42 demo seed-milestone`,
`b42 demo break`, and a `demo reset` that also clears the demo's milestones,
permission items and answered exceptions. In today's words (ADR-0020) a goal
is a milestone and a slice a story.

**Before the run.** The bug lane's red proof tolerates acceptance tests that a
bug marks as red (SYS-54), but no other test. Story tests of idea 3 that check
the discount line are red on `main` after the break too, so the reproduce step
is likely to be rejected and end in an Inbox exception, which is a touch. Settle
this before the run.

**The seeded milestone** holds prepared ideas 2 (split a gross price into net
and VAT) and 3 (percentage on the discount line): different modules, and each
demo runs as plain tests (`ASSUMPTION`: this choice).

**The seeded break** (`demo/seeds/break-render.py`) is appended to
`src/invoice/render.py`: it wraps `render` and takes the percentage off the
discount line, which the scenario of idea 3 demands. It does not depend on how
the stories wrote the code. Limits:

- it needs `render` to stay a function in `render.py` that returns the text
  (else `b42 demo break` refuses, or the break changes nothing);
- the baseline tests stay green, but story tests of idea 3 that check the same
  line fail along with its acceptance test;
- it is pushed to the demo's `main` directly, not merged through the queue
  (owner decision 2026-12-25), because the queue refuses a red
  CI and the demo's CI runs `tests/acceptance/` too. The command notes the push
  in `queue_entries` (branch `demo/break`, PR 0).

Commands, in order, against bureau42's own database and herdr:

```sh
b42 migrate
b42 up --attach
b42 demo reset --repo resema/bureau42-demo --yes
b42 demo seed-milestone --repo resema/bureau42-demo   # prints the milestone, M<m>
b42 milestone report M<m>      # once it is closed: keep this output
b42 monitor --now             # the daily run by hand, on a clean main
b42 monitor                   # wait for `main <sha> green`
b42 demo break --repo resema/bureau42-demo --yes
b42 milestone report M<m>      # after the fix merged and it closed again: keep this output
#   in the Plan tab (b42 plan): space on one feature, n for a new milestone; or m to move it
b42 milestone list            # before and after the move
```

| Watch | With | Expected |
| --- | --- | --- |
| Shape, Design, Cut, stories | `b42 feature F<n>`, `b42 inbox` | both features reach `built` |
| Accept | `b42 feature F<n>`, the `accept/<n>` pull request | `accepted` within 20 minutes |
| Milestone | `b42 milestone list` | `closed` within 2 minutes |
| Monitor | `b42 monitor`, `b42 bug list` | one bug within 15 minutes of the break |
| Reopen | `b42 milestone list` | `open`, then `closed` after the fix |

**What counts as a touch.** Every Inbox answer and permission prompt, also one
answered in the run's pane: of a feature from its `built` on, and of a monitor
bug at any time. Answers before `built` (intent, cut, prompts of the story runs)
belong to G2 and G3: the report lists them and does not count them (owner
decision 2026-12-25; SYS-43 counts up to `built` for the G3 bar). The commands
above are the script of the demo, not touches.

The monitor reads the head of `main` every 60 s, so it sees the direct push by
itself; `b42 monitor --now` only makes the daily run due, and it needs the
daemon to have made one pass since the reset. The first close time is kept
(`milestones.first_closed_at`), so one report at the end shows the whole run;
the earlier one is a record. The move in the Plan tab is never measured by the
report; check it by hand (one feature's milestone changed, no pull request, no
commit). Write the outputs and the hand checks to `docs/design/G4-results.md`.

## 6. Requirements and ADRs this adds

Confirmed with the decisions of 2026-12-25 (Q1 to Q13 A); the numbers inside
them that are marked `ASSUMPTION` stay so until measured. The IDs are the next
free ones: SYS-47 and up, ADR-0017 and up. Other work must not take them.

| ID | Says |
| --- | --- |
| SYS-47 | WHEN a feature is `built`, THE SYSTEM SHALL run an Accept step that writes acceptance tests from the feature's acceptance demo, without the slice tests, and only under `tests/acceptance/<n>/` (Q1) |
| SYS-48 | WHEN the acceptance tests are green on the default branch, THE SYSTEM SHALL set the feature `accepted` (Q1, Q3) |
| SYS-49 | WHEN an acceptance test is red, THE SYSTEM SHALL open one `bug` issue for it, re-run Accept after the fix, and raise an Inbox exception after a second red round (Q2) |
| SYS-50 | THE SYSTEM SHALL keep goals as tags in Postgres: a name, a demo sentence, a state; a feature has at most one goal (Q4) |
| SYS-51 | THE SYSTEM SHALL let the owner create a goal and move a feature between goals with no pull request (Q5, Q10) |
| SYS-52 | WHEN every feature of a goal is `accepted` or `dropped`, at least one is `accepted`, and `main` is green, THE SYSTEM SHALL close the goal without an owner touch; it SHALL reopen it when this stops holding (Q6) |
| SYS-53 | THE SYSTEM SHALL check the default branch's CI after every merge and run the acceptance tests of accepted features at least once a day (Q7) |
| SYS-54 | WHEN the monitor finds a red acceptance test, THE SYSTEM SHALL open one `bug` issue per test, with no duplicate while one is open (Q8) |
| SYS-55 | THE SYSTEM SHALL show goals, their features and slices in the Plan tab, and let the owner move a feature to another goal there (Q9, Q10) |
| SYS-56 | THE SYSTEM SHALL bring an accepted feature to a closed goal, and a monitor alarm to a fixed bug, without an owner touch unless an exception is raised (Q11) |

| ADR | Would record |
| --- | --- |
| ADR-0017 | The Accept step and its red path (Q1, Q2, Q3) |
| ADR-0018 | Goals as Postgres tags and when they close (Q4, Q5, Q6) |
| ADR-0019 | The monitor and the Plan tab changes (Q7 to Q10) and G4 building blocks (Q11, Q12, section 2) |

## 7. Risks and what we measure

- Acceptance tests that pass for the wrong reason (the agent codes to the
  code, not to the scenario). The context pack keeps it away from slice tests,
  but it may read the code. Measure: after the demo, one hand-made mutant of
  a feature must turn its acceptance test red.
- Scenarios that do not run as tests. Count Accept rejections and reruns.
- A flaky acceptance test makes a false bug. The marker dedupe limits it to
  one; count monitor bugs that close with no code change.
- Cost: Accept per feature, against the bar. The daily run costs CI minutes,
  not plan usage (no agent).
- A bug loop: a fix breaks another accepted scenario. The cap is two rounds
  per feature; then an exception.
- Interactive runs stop at permission prompts (ADR-0009, ADR-0010). Accept
  needs its tool permissions settled before B8, as Test and Build.

## 8. Out of scope

- G5: self-hosting, including running the orchestrator's code work in
  containers (Q13; the owner keeps workers on the host until then).
- Runtime probes of a deployed app, deploy itself (Q7 B).
- A feature DAG across features (Q9 B) and a roadmap with time estimates.
- A T3 touch for goals; a goal-level scenario run (Q6 B and C).
- A merge policy beyond the demo project; owner approval stays for real repos.
- Mouse drag in the Plan tab (B6 spike, 2026-12-25). Read from herdr 0.9.5's own
  docs and binary; no live run, and the owner's herdr was not touched.
  The docs say herdr is "mouse-native" and captures the mouse for its own UI by
  default (`ui.mouse_capture = true`); it passes only right-click to a pane app
  when `ui.right_click_passthrough_modifier` is set. The binary tracks a mouse
  protocol mode and encoding per pane and has a client-to-pane mouse event
  (`ClientPaneInputEvent::Mouse`), which fits forwarding to a pane that turns
  mouse reporting on. So a drag may reach the Plan pane, but nothing confirms it
  and it was not tried. `ASSUMPTION`: unconfirmed. Keys are the way (Q10 A);
  the pane does not enable mouse reporting. A live check (a ratatui pane that
  logs `EnableMouseCapture` events, in bureau42's own herdr) is the step
  before any drag work.

## 9. Disagreements to settle

- Proposal 4.1 (6): feature done is "all slices done and the acceptance demo
  green on the running product". The demo has no running product; G4 uses
  green acceptance tests on `main`, as G3 did for slices.
- Proposal 4.2 draws Accept after the slices as one step. G3's Q5 already says
  green `main` proves the last slice's scenarios. G4 keeps both: `built` is
  the slices' proof, `accepted` is an independent one (Q1 A). If you prefer
  one, Q1 B removes Accept and `accepted` becomes a rename of `built`.
- Proposal 5.2 lists goals as "milestones". Part 4.1 says a goal is a tag.
  This design follows 4.1.
- UI design section 6 says the Plan tab writes nothing. G4 gives it one write
  (`goal_id`).
- Part 6 says "drag regroup". Q10 recommends keys first because mouse events in
  a herdr pane are not confirmed.
