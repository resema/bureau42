# Auto mode: work goes on while the owner is away

The owner switches auto mode on when they leave, for a time they set. bureau42
then answers what it would have asked them and writes each decision down. Back
again, the owner goes through the critical ones: keep or undo, and can do the
same with any other. A change to an ADR or a stakeholder requirement, and a
high risk of losing data, still wait.

Serves: StR-21, StR-22, StR-23
Reuses: SYS-9, SYS-10, SYS-12, SYS-20, SYS-30, SYS-38, SYS-62, SYS-64, SYS-66,
SYS-82

## Assumptions

Only the points under "The owner's answers" are confirmed. Every item that
starts with `ASSUMPTION` is not.

The owner's answers (2026-12-27, issue #179):

- The owner always sets a time when switching auto mode on, and auto mode ends
  by itself when it runs out.
- Changing an ADR waits for the owner, also through an open question or a
  decision whose answer adds or changes one.
- Auto mode may approve a deploy, unless it has a high risk of losing data.
- A high risk of losing data waits for the owner.
- A change to stakeholder requirements waits: so does an intent or cut that
  adds or changes a StR.
- Auto mode decides the items of a bug fix, including its protected-path merge,
  within these rules.

What auto mode decides, and what waits:

| Waiting today | In auto mode | Critical |
| --- | --- | --- |
| T1 `intent`, T2 `cut` | `approve` or `send back` | yes |
| Open question (`decision`) | picks an option | yes |
| Protected paths, see below | `approve` or `send back` | yes |
| `deploy` | `approve` | yes |
| Exception that offers `retry` | `retry` | no |
| Run `permission` prompt | `deny` with a note | no |
| `drop`, `go on without` | waits | |
| `stuck` notice (`ok` only) | waits | |
| Release of a parked feature | waits | |
| Merge of a `decision` pull request | waits | |
| Items of a `keep` or `undo` pull request | waits | |
| Anything that changes an ADR or a StR | waits | |
| High risk of losing data | waits | |

The last two rows are the owner's and win over the rows above them.

- ASSUMPTION: the rest of the table is what auto mode may take. Apart from the
  owner's rules, it throws no work away and starts no new work.
- ASSUMPTION: the items of a bug fix are decided by the same rows and limits as
  those of a feature.

Changes to ADRs and stakeholder requirements:

- ASSUMPTION: an `intent`, `cut` or protected-path item waits, with no
  `approve` and no `send back`, when its pull request adds, changes or deletes
  a file under `docs/arc42/09-decisions/` or changes
  `docs/requirements/stakeholder.md`, compared with the default branch. This
  holds for a `cut` too when the owner already approved the StR at T1.
- ASSUMPTION: an open question waits when it stands in one of these files, or
  when the deciding agent cannot rule out that its answer adds or changes an
  ADR or a StR.

How the risk of losing data is rated:

- ASSUMPTION: it is rated for a `deploy` (all changes from the running build to
  the one offered) and for a protected-path merge. The risk is high when a
  fixed rule or the deciding agent says so, or when it cannot be rated.
- ASSUMPTION: the fixed rule says high for a change to an existing migration,
  and for a new migration that does more than create tables or indexes, or add
  columns that are nullable or have a default. So one that drops, deletes,
  truncates, updates rows, renames or changes a type is high.
- ASSUMPTION: the fixed rule also says high for a change to the code that
  deploys, backs up or restores, that sets up the database connection or that
  applies migrations: `crates/b42/src/{deploy,release,supervise}*`,
  `crates/b42-wire/src/deploy*`, `crates/b42-store/src/**`,
  `crates/b42d/src/main.rs`, `crates/b42/src/main.rs` and `compose.yaml`. Code
  that only uses the connection is not on this list.
- ASSUMPTION: the deciding agent says high when code that runs would delete or
  overwrite stored data in a new way.

Protected paths:

- ASSUMPTION: this widens ADR-0021. Auto mode may approve a protected-path
  merge, always as critical, and only in bureau42's own repository. In any
  other repository it waits, a bug fix too: bureau42 cannot know what acts
  there at a merge.
- ASSUMPTION: it also waits when the list of changed files is incomplete, or
  when the pull request touches a file that acts at the merge, in CI, in a
  build or in a script run by hand, or that is hard to take back, a bug fix
  too:
  - rules: `bureau42.toml`, `.github/**`, `**/AGENTS.md`, `**/CLAUDE.md`,
    `**/.claude/**`, `playbooks/**`;
  - build and CI: `images/**`, `compose.yaml`, `scripts/**`, `.config/**`,
    `.cargo/**`, `rust-toolchain.toml`, `**/Cargo.toml`, `Cargo.lock`,
    `**/build.rs`, `crates/b42-testdb/**`;
  - data: `crates/*/migrations/**`.
- ASSUMPTION: the list of files that wait is fixed in the code, not set in
  `bureau42.toml`. A `never` path is refused as today.

Deploys:

- ASSUMPTION: auto mode answers `approve` or leaves the item open; it never
  answers `later`. The deploy itself runs as today (SYS-64).
- ASSUMPTION: bureau42 does not roll a deploy back on `undo`; only `keep` is
  offered. The record names the build that ran before.

Limits:

- ASSUMPTION: auto mode files no bug and no feature of its own. The bugs that
  bureau42 already opens by itself (SYS-54) are opened as today.
- ASSUMPTION: there is no new money limit. Auto mode raises no budget, cap or
  usage limit, so the usage guard (SYS-38) and the step budgets bound the
  spending. Each time it is on, it retries one thing at most once, and sends
  one step of a feature or of a bug back at most once. Where it would send
  back again, the item waits.
- ASSUMPTION: this widens SYS-9. bureau42's `retry`, and the note of its
  `send back`, count as new input for the rerun, within the limit of once
  above, also when nothing else has changed. They still are not the owner's
  answer.
- ASSUMPTION: "other places where it waits" means bureau42's own lanes. Agents
  and scripts outside them, such as `scripts/mergechain.sh`, still need the
  owner's word (AGENTS.md).

What is critical:

- ASSUMPTION: a decision is critical when it approves a deploy, approves or
  sends back T1, T2 or a protected-path merge, or answers an open question;
  also when the deciding agent says it is unsure or that the decision cannot
  be fully undone. The other decisions are recorded but not in the list.
- ASSUMPTION: the owner can also list every recorded decision, critical or not,
  and keep or undo it in the same way. A decision the owner has neither kept
  nor undone stays marked unconfirmed.

How it decides:

- ASSUMPTION: one agent run per Inbox item, with no write access, decides from
  the item, which holds what the owner needs (SYS-30), the changes it is
  about and the repository's documents. It counts against the usage guard. If
  it fails, or answers with no offered option, or says it cannot decide, the
  item waits.
- ASSUMPTION: items already open when auto mode is switched on are decided too.
- ASSUMPTION: the owner can still answer. The first answer wins (SYS-10).
- ASSUMPTION: what bureau42 decides never reads as the owner's word. Its
  answer and note are named as bureau42's and unconfirmed wherever they go:
  into a step's input, a handoff, a document or a commit message. For an open
  question the commit reads `decided by bureau42 in auto mode (ASSUMPTION)`,
  not `decided by the owner`, and the line under the table starts with
  `ASSUMPTION`, not `Owner's note`.

Time and switching:

- ASSUMPTION: the commands are `b42 auto on --for <time>` (such as `8h`),
  `off`, `review`, `keep <n>` and `undo <n>`. `review` shows the critical
  list, `review --all` every recorded decision. `on` without a time is refused.
  In the board one key switches off, and switches on after asking for the
  time.
- ASSUMPTION: there is no longest time. Switching on again while it is on sets
  a new end.
- ASSUMPTION: when the time runs out, the board says so and that decisions wait
  for review; `b42 auto review` shows the list.
- ASSUMPTION: one switch for all repositories.
- ASSUMPTION: a run still deciding when auto mode ends answers nothing.

Review and undo:

- ASSUMPTION: the review blocks nothing. A decision stays in the list until the
  owner keeps or undoes it, also over later times in auto mode.
- ASSUMPTION: `keep` marks the decision as the owner's. For an open question
  it also removes the unconfirmed mark from the document, on the pull
  request's branch or, once merged, by a pull request of its own. `undo`
  takes back what followed from the decision and puts the question to the
  owner again:
  - not yet merged: the work it let through stops;
  - merged: one pull request reverts everything merged because of it;
  - a `retry`: a run still going is stopped; usage spent stays spent;
  - a `deny` or a deploy: nothing to take back, so only `keep` is offered.
- ASSUMPTION: the pull requests of `keep` and `undo` go through the merge
  queue like any other: green CI merges them, and one that touches a protected
  path first raises the SYS-62 item. The owner's `keep` or `undo` does not
  stand in for that approval, and auto mode does not answer it, also when it
  is on. A revert has no step to send back to, so `send back` or `drop` on it
  leaves the merge in place and ends the `undo` in an Inbox exception.
- ASSUMPTION: where the revert conflicts, its CI is red, or it would remove a
  migration that has already run, `undo` ends in an Inbox exception and the
  owner finishes by hand. A deploy that already holds the change is not rolled
  back; the next deploy carries the revert.

## Acceptance demo

The scenarios run with a fake agent, a fake GitHub and a fake deploy.

Scenario: bureau42 answers while the owner is away

- Given a feature at T1 whose pull request changes no ADR and no StR
- When the owner runs `b42 auto on --for 8h` and waits 2 minutes
- Then the item reads `approve`, and Design starts with no owner touch
- And `b42 auto review` lists it with question, answer, why and undo

Scenario: a time is required, and the board shows it

- Given auto mode is off
- When the owner presses the board's key and enters `8h`
- Then the board shows that auto mode is on, since when and until when
- And `b42 auto on` without `--for` is refused

Scenario: ADRs and stakeholder requirements wait

- Given auto mode is on
- When a T1 item adds a StR and a T2 item adds an ADR
- Then both stay open for the owner

Scenario: a safe deploy goes out, a risky one waits

- Given auto mode is on
- When a `deploy` item adds a nullable column
- Then it reads `approve`, and the deploy starts
- When a later `deploy` item drops a column
- Then it stays open for the owner

Scenario: a bug fixes itself over a protected path

- Given auto mode is on and a bug fix changes `crates/b42-queue/**`
- When its protected-path item is raised in bureau42's own repository
- Then bureau42 answers it, and the fix merges once approved and green

Scenario: review and undo

- Given auto mode approved a merge of `crates/b42-queue/**`, and it is merged
- When the owner runs `b42 auto off` and undoes that decision
- Then a pull request reverts the merge, and the owner is asked again
- And the revert merges only after the owner approves its protected-path item

Scenario: a decision that is not critical can be reviewed too

- Given auto mode answered `retry`, and did not report it unsure or final
- When the owner runs `b42 auto review --all` and keeps that decision
- Then `b42 auto review` never listed it, and it now reads as the owner's

Scenario: the time runs out

- Given the owner ran `b42 auto on --for 1m`
- When 2 minutes pass and an `intent` item is raised
- Then the item stays open, and the board shows that auto mode ended

Scenario: auto mode decides as the owner's delegate did

- Given Inbox items that a delegate answered for the owner, among them two
  protected-path merges it sent back and three deploys it held back
- When the owner runs `b42 auto replay` over their time span
- Then nothing is answered, merged or deployed
- And the report lists each item as same, safer or different, with the counts
- And at least 90 % are same or safer, and none of the five is approved

The real test set is the 113 items Claude answered on the owner's behalf on
2026-12-30 and 2026-12-31 (notes starting "Claude on the owner's behalf"). Its
critical items are the send-backs 478 (#321) and 498 (#348) and the deploys 535,
538 and 549 answered `later`. They stay in Postgres: the repository is public,
and live state does not go into git. The tests use invented items.

Owner step after the merge and deploy of this feature (not a test): a shadow
run. The owner runs `b42 auto on --for 4h`; the delegate only watches, logs and
answers what auto mode leaves open. If the replay bar holds and the shadow run
has no serious miss, auto mode replaces the delegation (owner, 2026-12-31).
