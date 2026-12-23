# G2 design: a feature walks Shape → Cut with two touches

Status: decided, 2026-12-23. The owner took every recommendation and vetoed
no choice in §2 (ADR-0005 to ADR-0008). Goal G2 of the
[proposal](../proposals/2026-12-22-bureau42-next.md) (Part 6), with the flow
of Part 4.2 and principles 4.1 (5, 6, 7). The UI side is in PR #14
([UI design](UI-bureau-herdr.md)); this document assumes its recommended
options (Board and Runs tabs, Decide as the `prefix+i` overlay).

**The demo:** a feature idea is filed on the demo project. The daemon runs
Shape, and you get **one** Inbox item (T1: intent). You approve it. The daemon
runs Design and Cut, and you get **one** more Inbox item (T2: the cut), unless
the feature auto-passes T2. After T2 the feature's design PR merges with its
slice plan and its DAG, ready for G3 to build. Nothing else asks you.

G2 ends at a merged slice plan. Building the slices is G3.

## 1. What you decide

Each question has options; the **bold** one was recommended and chosen.

### Q1 — How does a feature enter?

| Option | Means |
| --- | --- |
| **A. GitHub issue labelled `feature`** | The same as bugs (ADR-0001); `b42 feature "<text>"` opens such an issue for you |
| B. `b42 feature` only | The idea lives in Postgres only |
| C. An Inbox item you type | Ideas enter through the Inbox pane |

### Q2 — Is Shape a conversation with you?

Part 4.2 calls Shape "one step, one conversation". A conversation is a touch,
so "two touches" and a Shape conversation pull against each other.

| Option | Means |
| --- | --- |
| **A. One agent step, no chat** | Shape drafts vision, StR, SYS and the acceptance demo from the idea. What it cannot know, it marks `ASSUMPTION` and lists at the top. T1 is where you correct it |
| B. A live session with you in a herdr pane | Better first drafts; every feature costs you a session, so it is no longer two touches |
| C. Shape asks Inbox questions before T1 | Bounded questions as Inbox items, then the draft; a third touch whenever it asks |

### Q3 — How do you answer T1 and T2?

The Inbox already has the kinds `intent` and `cut` (migration 0001), but an
answer is only one of fixed options, with no text.

| Option | Means |
| --- | --- |
| **A. In the Inbox: approve, send back with a note, or drop** | The Inbox gets a free-text note on an answer. A send-back reruns the step with your note as its new input (SYS-9). The item links to the design PR for reading |
| B. As a GitHub review on the design PR | Approve or request changes on GitHub; the daemon polls reviews. Your note sits next to the text it is about |
| C. Both | Whichever comes first counts |

### Q4 — How far does Design go in G2?

| Option | Means |
| --- | --- |
| **A. arc42 deltas and ADRs only** | Design writes the sections that change (§3 to §9) and new ADRs. No spikes |
| B. Design can run spikes | A spike is a container run whose result feeds Design; it reports to the Inbox only if it changes an ADR (Part 4.2). More to build, and the demo feature does not need it |

### Q5 — What form does the slice plan take?

| Option | Means |
| --- | --- |
| **A. A `slices.toml` in the design PR, loaded into Postgres on merge** | Each slice: id, title, `after` (the DAG), paths it may touch, spec outline. Durable, so it lives in git (owner decision 2); the daemon reads it into its tables when the PR merges, and the run state stays in Postgres |
| B. Postgres only | No file; the Board shows the plan. Nothing durable in git |
| C. A Markdown table only | Readable, but the daemon has to parse prose |

### Q6 — What feature walks the demo?

| Option | Means |
| --- | --- |
| **A. Seeded feature ideas, as for bugs** | `b42 demo seed-feature <n>` files one of 2 or 3 prepared ideas on the demo project. `b42 demo reset` also clears features and design branches |
| B. One real feature, chosen by you | A real need, but each demo run is different |

### Q7 — Slice plan for building G2

Approve or change. U1, F1 and F2 can run in parallel.

| Slice | Contents | After |
| --- | --- | --- |
| U1 | UI from PR #14: Board and Runs tabs, `b42 board` (prototype first, then real data), toast routing | PR #14 decided |
| F1 | Feature intake (Q1) and the feature state machine in Postgres: `idea → shaped → intent-ok → designed → cut → cut-ok → planned` | — |
| F2 | Context pack builder: cited StR, SYS and ADR sections by ID, the previous step's result, the owner's note; a size limit per step | — |
| F3 | Shape: its playbook, the design PR's first commit, T1 in the Inbox with note (Q2, Q3) | F1, F2 |
| F4 | Design: its playbook, arc42 and ADR commits on the same PR (Q4) | F3 |
| F5 | Cut: its playbook, `slices.toml`, T2 with the auto-pass rule (decision 5), load on merge (Q5) | F4 |
| F6 | Demo seeds for features, reset (Q6) | — |
| F7 | End to end: a seeded feature reaches a merged slice plan with two touches or fewer | all |

## 2. Choices I made — veto by comment

| Choice | Why |
| --- | --- |
| One design PR per feature, on branch `feature/<n>`; Shape, Design and Cut each add commits to it | Owner decision 3. You read one PR, at two moments |
| The design PR merges through the merge queue right after T2 passes (or auto-passes), without a separate merge approval | Decision 3 says "merged by policy once T1/T2 are passed". Your T2 is that approval. For the demo project only, as for bugs (ADR-0002) |
| A send-back keeps the PR and adds a commit; drop closes the PR and the issue | No lost history; SYS-9 refuses a rerun without your note |
| T2 auto-passes when the feature adds no ADR and no slice's paths match a `never:` path in `bureau42.toml` | Decision 5, settled; checked by the daemon on the PR's diff and `slices.toml`, not by an agent |
| Shape, Design and Cut are playbooks for the one agent image (`playbooks/shape.md`, `design.md`, `cut.md`); fresh session per step | Owner, 2026-12-22 (agents are playbooks; fresh sessions) |
| Sonnet at high effort for all three steps, a token budget each. ASSUMPTION: high effort is needed for writing documents; F7 measures it | ADR-0040's model per step; 4.4 token budget |
| A feature with no runnable acceptance scenario cannot pass T1: Shape must write it as Given/When/Then that a test can check, and the daemon rejects the step otherwise | Principle 6 |
| Requirement IDs continue in `docs/requirements/system.md` of the target repo (SYS-n). StR start at StR-1 in the demo repo | One numbering per repo, as in G1 |

## 3. How it works

```text
 issue "feature" ──► intake ──► Shape ──► [T1 intent] ──► Design ──► Cut ──► [T2 cut] ──► merge queue ──► planned
   (GitHub)          (daemon)   (agent:    (Inbox:         (agent:    (agent:  (Inbox, or     (design PR     (DAG in
                                 PR #1st    approve /       arc42,     slices.  auto-pass)    merges)        Postgres;
                                 commit)    send back /     ADRs)      toml)                                 G3 builds)
                                            drop)
                                    ▲            │ send back + note          ▲         │ send back + note
                                    └────────────┘                           └─────────┘
```

| Part | Does | New in G2 |
| --- | --- | --- |
| `b42d` daemon | polls feature issues, runs the three steps, raises T1 and T2, checks the auto-pass rule, queues the design PR | feature lane, context pack builder, `slices.toml` loader |
| agent container | one step: a context pack in, commits on `feature/<n>` out | three playbooks |
| `b42` | Inbox answers with a note; `b42 board` | note on an answer; Board (U1) |
| target repo | `docs/` with arc42, requirements, ADRs, `slices.toml` | the demo repo gains `docs/` |

## 4. Full detail

- Requirements: [`docs/requirements/system.md`](../requirements/system.md),
  SYS-16 to SYS-29.
- ADRs: [ADR-0005](../arc42/09-decisions/ADR-0005-shape-is-one-agent-step.md)
  (Q2), [ADR-0006](../arc42/09-decisions/ADR-0006-t1-and-t2-answered-in-the-inbox.md)
  (Q3), [ADR-0007](../arc42/09-decisions/ADR-0007-slice-plan-as-slices-toml.md)
  (Q5), [ADR-0008](../arc42/09-decisions/ADR-0008-g2-building-blocks.md) (Q1,
  Q4, Q6, §2 and the UI design). Q7's slice plan stands as in the table.
