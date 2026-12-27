# Auto mode: work goes on while the owner is away

The owner switches auto mode on when they leave. bureau42 then answers what it
would have asked them, where the answer can be taken back, and writes each
decision down. Back again, the owner switches it off and goes through the
critical ones: keep or undo. What cannot be taken back still waits.

Serves: StR-21, StR-22, StR-23
Reuses: SYS-9, SYS-10, SYS-12, SYS-20, SYS-30, SYS-38, SYS-62, SYS-66, SYS-82

## Assumptions

Nothing in this list is confirmed by the owner.

What auto mode decides, and what waits:

| Waiting today | In auto mode | Critical |
| --- | --- | --- |
| T1 `intent`, T2 `cut` | `approve` or `send back` | yes |
| Open question (`decision`) | picks an option | yes |
| Protected paths, see below | `approve` or `send back` | yes |
| Exception that offers `retry` | `retry` | no |
| Run `permission` prompt | `deny` with a note | no |
| `drop`, `go on without` | waits | |
| `deploy` | waits | |
| `stuck` notice (`ok` only) | waits | |
| Release of a parked feature | waits | |
| Merge of a `decision` pull request | waits | |

- ASSUMPTION: the table above is what auto mode may take. The rule behind it:
  it decides what can be taken back, and nothing that throws work away, starts
  something new or changes what runs.
- ASSUMPTION: this widens ADR-0021. Auto mode may approve a protected-path
  merge, always as critical. It still waits when the pull request touches
  `bureau42.toml`, `.github/**`, `**/AGENTS.md`, `**/CLAUDE.md`,
  `**/.claude/**`, `playbooks/**` or `crates/*/migrations/**`, or when the
  list of changed files is incomplete. These act at the merge, or are hard to
  take back. Other protected code runs only after a deploy, which waits.
- ASSUMPTION: that list is fixed in the code, not set in `bureau42.toml`, and
  holds for every repository. A `never` path is refused as today.
- ASSUMPTION: auto mode files no bug and no feature of its own. The bugs that
  bureau42 already opens by itself (SYS-54) are opened as today.
- ASSUMPTION: there is no new money limit. Auto mode raises no budget, cap or
  usage limit, so the usage guard (SYS-38) and the step budgets bound the
  spending. It retries one thing at most once, and sends one step of a feature
  back at most once, per time it is on.
- ASSUMPTION: "other places where it waits" means bureau42's own lanes. Agents
  and scripts outside them, such as `scripts/mergechain.sh`, still need the
  owner's word (AGENTS.md).

What is critical:

- ASSUMPTION: a decision is critical when it approves or sends back T1, T2 or
  a protected-path merge, or answers an open question; also when the deciding
  agent says it is unsure or that the decision cannot be fully undone. The
  other decisions are recorded but not in the list.

How it decides:

- ASSUMPTION: one agent run per Inbox item, with no write access, decides from
  the item alone, which holds all that is needed (SYS-30), and the
  repository's documents. It counts against the usage guard. If it fails, or
  answers with no offered option, or says it cannot decide, the item waits.
- ASSUMPTION: items already open when auto mode is switched on are decided too.
- ASSUMPTION: the owner can still answer. The first answer wins (SYS-10).

Time and switching:

- ASSUMPTION: auto mode ends by itself only if the owner set a time:
  `b42 auto on --for 8h`. Without it, it stays on until switched off.
- ASSUMPTION: the commands are `b42 auto on`, `off`, `review`, `keep <n>` and
  `undo <n>`. In the board one key switches on and off.
- ASSUMPTION: one switch for all repositories.
- ASSUMPTION: a run still deciding when auto mode goes off answers nothing.

Review and undo:

- ASSUMPTION: the review blocks nothing. A decision stays in the list until the
  owner keeps or undoes it, also over later times in auto mode.
- ASSUMPTION: `keep` only marks the decision. `undo` takes back what followed
  from it and puts the question to the owner again:
  - not yet merged: the work it let through stops;
  - merged: one pull request reverts everything merged because of it, and
    merges on green CI, the owner's `undo` being their word;
  - a `retry`: a run still going is stopped; usage spent stays spent;
  - a `deny`: nothing to take back, so only `keep` is offered.
- ASSUMPTION: where the revert conflicts or its CI is red, `undo` ends in an
  Inbox exception and the owner finishes by hand. A deploy that already holds
  the change is not rolled back; the next deploy carries the revert.

## Acceptance demo

The scenarios run with a fake agent and a fake GitHub.

Scenario: bureau42 answers while the owner is away

- Given a feature that waits at T1 with an open `intent` item
- When the owner runs `b42 auto on` and waits 2 minutes
- Then the item reads `approve`, and Design starts with no owner touch
- And `b42 auto review` lists it with question, answer, why and undo

Scenario: the board shows it

- Given auto mode is off
- When the owner switches it on with the board's key
- Then the board shows that auto mode is on and since what time

Scenario: what cannot be taken back waits

- Given auto mode is on
- When an item `deploy` and a merge that touches `bureau42.toml` are raised
- Then both stay open for the owner

Scenario: review and undo

- Given auto mode approved a protected-path merge, and it is merged
- When the owner runs `b42 auto off` and undoes that decision
- Then a pull request reverts the merge, and the owner is asked again

Scenario: the time runs out

- Given the owner ran `b42 auto on --for 1m`
- When 2 minutes pass and an `intent` item is raised
- Then the item stays open, and the board shows that auto mode ended
