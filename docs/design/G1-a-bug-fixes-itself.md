# G1 design: a bug fixes itself

Status: decided, 2026-12-22 — the owner took every recommendation and vetoed
no choice in §2 (ADR-0001 to ADR-0004). Goal G1 of the
[proposal](../proposals/2026-12-22-bureau42-next.md) (Part 6), on v1's demo
project `resema/bureau42-demo` (decision 8, PR #2).

**The demo:** a bug is reported on the demo project. The daemon finds it, has
one agent write a test that fails, proves it red in CI, has a second agent fix
it, proves it green, merges it through its own queue and closes the issue —
and you are asked nothing unless something goes wrong.

## 1. What you decide

Each question has options; the **bold** one was recommended and chosen.

### Q1 — How does a bug enter?

| Option | Means |
| --- | --- |
| **A. GitHub issue labelled `bug`** | Anyone who can open an issue can report; the report stays where the code is; `b42 bug "<text>"` opens such an issue for you |
| B. `b42 bug` only | Report lives in Postgres only; no GitHub issue |
| C. An Inbox item | You type bugs into the Inbox pane |

### Q2 — When are you asked about a bug?

| Option | Means |
| --- | --- |
| **A. Only on exceptions** | Red-then-green proof in CI replaces your approval; you hear about a bug only when it cannot be reproduced, CI stays red after one retry, or the fix touches a `never:` path |
| B. Confirm the red test | One Inbox item per bug: "is this the bug?" before the fix starts |
| C. Approve every merge | As in v1 |

A is what "fixes itself" means, and it answers RC3. It applies to the demo
project only until you widen it.

### Q3 — What code does the demo project get?

It is README only today (its ADR-0001), so no test can fail.

| Option | Means |
| --- | --- |
| **A. A small Python package, pytest, CI** | Tests run in seconds; uv is already in the agent image |
| B. A small Rust crate | Same language as bureau42; each demo loop pays 14–23 s of build (spike) |
| C. Stay README only, a lint check as the "test" | No code; a weak stand-in for a real bug |

With A or B, the v1 rail files (`increments/`, `compass.md`), its ADR-0001 and
its baseline PR #6 go.

### Q4 — How is the demo reset?

| Option | Means |
| --- | --- |
| **A. `b42 demo reset`: force `main` back to a `baseline` tag** | Closes open PRs and bug issues, deletes branches, clears the demo's rows in Postgres. Force-pushes the demo's `main` — the one place where that is allowed |
| B. Recreate the repository from a template each time | Clean, but issue and PR numbers restart and old links break |
| C. No reset | Each demo adds a new seeded bug on top |

### Q5 — Slice plan for building G1

Approve or change. S2, S3, S5 and S6 run in parallel after S1.

| Slice | Contents | After |
| --- | --- | --- |
| S1 | Rust workspace (`b42d`, `b42`), Postgres schema and migrations, CI (fmt, clippy, test) | — |
| S2 | Merge queue on GitHub, from the spike's MQ spec | S1 |
| S3 | Agent runner: container per step, context pack, budget, cost from transcript | S1 |
| S4 | Bug lane: intake, reproduce, red proof, fix, green proof | S2, S3 |
| S5 | Inbox: CLI, TUI pane, herdr plugin, `prefix+i`, toasts | S1 |
| S6 | Demo project: code, tests, CI, seeded bugs, reset (Q3, Q4) | — |
| S7 | End to end: a seeded bug fixes itself; you check the herdr items on screen | all |

## 2. Choices I made — veto by comment

| Choice | Why |
| --- | --- |
| Requirement IDs start again at SYS-1 in this repo; v1's are cited as `v1 SYS-n` | v1 is archived; one numbering per repo |
| Red and green proof are two CI runs on the PR's own commits: commit 1 adds only the test (must fail on it), commit 2 the fix (all green) | Visible on GitHub, needs no trust in the agent (as v1 ADR-0051) |
| The fix step may not change the new test; the daemon rejects a diff that does | Otherwise a fix can "pass" by weakening the test |
| The merge queue's check is the repo's GitHub CI on the updated branch; merge commits; serial per repo | Owner decision 6; no generated files to settle in v2, so MQ's regenerate falls away; batching (MQ-9) waits until it is needed |
| Per repo a `bureau42.toml`: test command, `never:` paths | The `gates.yaml` idea, smaller |
| Two steps, Sonnet at medium effort, a token budget each; a rerun only with new input | ADR-0040's model per step; proposal 4.1 principle 7 |
| The daemon runs on the host, started by `b42 up` in a `bureau` herdr workspace; it reopens its panes after a herdr restart and subscribes per pane | Owner decision 4; spike Part 8.2 |
| Postgres in a local container; `sqlx` with migrations | Owner decision 2; one of the spike's fixed libraries |
| The Inbox starts from the spike's Inbox spec (INB-1..8) | Both languages built it in 2–3 minutes in the spike |

## 3. How it works

```text
 issue "bug" ──► intake ──► reproduce ──► red proof ──► fix ──► green proof ──► merge queue ──► done
  (GitHub)      (daemon,    (agent:       (CI fails     (agent:  (CI all        (update,        (issue
                 poll)       test only)    on new test)  code)    green)         CI, merge)      closed)
                                 │              │            │          │               │
                                 └──────────────┴── exception ──────────┴───────────────┘
                                                        ▼
                                             Inbox item + toast (you)
```

| Part | Does | Owns |
| --- | --- | --- |
| `b42d` daemon | polls GitHub, schedules steps, runs containers, queue, Inbox items | all live state in Postgres |
| agent container | one step: a context pack in, a commit out | nothing between runs |
| `b42` | CLI and TUI; the Inbox pane in herdr | nothing; reads and answers through the daemon's store |
| demo repo | code, tests, CI, `bureau42.toml` | its history |

## 4. Full detail

- Requirements: [`docs/requirements/system.md`](../requirements/system.md),
  SYS-1 to SYS-15.
- ADRs: [ADR-0001](../arc42/09-decisions/ADR-0001-bugs-enter-as-github-issues.md)
  (Q1), [ADR-0002](../arc42/09-decisions/ADR-0002-a-bug-merges-on-its-ci-proof.md)
  (Q2), [ADR-0003](../arc42/09-decisions/ADR-0003-demo-project-python-and-baseline-reset.md)
  (Q3, Q4), [ADR-0004](../arc42/09-decisions/ADR-0004-g1-building-blocks.md) (§2).
  Q5's slice plan stands as in the table.
