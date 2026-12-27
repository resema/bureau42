# ADR-0035: Auto mode's fixed rules and a restricted deciding run

- Status: proposed. Only the points marked "owner" are confirmed; all else is
  `ASSUMPTION`.
- Requirements: SYS-90 to SYS-97, SYS-99
- Design: [feature 179](../../features/179/feature.md)
- Replaces: ADR-0033, as a whole. Point numbers are unchanged, so "point n" of
  ADR-0033 is point n here. Point 6 is new.
- Widens: ADR-0021 (who approves a protected path), ADR-0022 point 6 (who
  approves a deploy)
- Amends: ADR-0006 (who answers T1 and T2)
- Keeps: ADR-0010 (no code answers `allow`)

## Context

Today only the owner answers an Inbox item. Lanes, the merge queue, the deploy
offer and the runner read the answer from the item's row. While the owner is
away (owner: for a time they always set) bureau42 is to answer instead. An
agent has to judge the content, but the text it judges was written by agents
and may argue for its own approval.

ADR-0033 said the deciding run has no reach because it is headless. That is
wrong. A headless Claude run is started with `--dangerously-skip-permissions`
(`b42-agent-claude/src/launch.rs`): it has Bash and the file tools with no
check. Its container has the Claude token in the environment and the default
Docker network.

## Decision

1. **Same row, named author.** bureau42 answers the item's own row, so the
   first answer still wins (SYS-10) and no consumer gets a second way in. The
   row says who answered: `owner` or `bureau42`.
2. **Code gates, the agent proposes.** One deciding run per item returns a
   proposal. Code decides whether it may be written. The rules are fixed in
   code, not in `bureau42.toml`, and read what code knows: which record holds
   the item, the changed files and their content from GitHub, the repository.
   They never read the item's title or body.
3. **Allow list.** Code answers only an item it can classify as `intent`,
   `cut`, open question, protected path, `deploy`, a `retry` exception of a
   feature or bug, or a run `permission`. Anything else waits, including every
   kind added later.
4. **A rule only takes away.** An ADR or stakeholder requirement change
   (owner) and a high risk of losing data (owner) leave the item open. The
   agent can add such a finding and cannot remove one that code made.
5. **Fail closed.** A failed run, an unreadable or incomplete result, an answer
   that is not allowed, a cut file list or diff: the item waits.
6. **The deciding run is restricted by its own command line.** It does not use
   the headless command of the other steps.

   | Part | The deciding run |
   | --- | --- |
   | Agent | always Claude; `[agent]` cannot route `decide` elsewhere |
   | Permissions | no `--dangerously-skip-permissions`; mode `default` |
   | Tools | `--tools` `Read`, `Glob`, `Grep`, `Write` only |
   | Denied too | `Bash`, `Agent`, `WebFetch`, `WebSearch`, `NotebookEdit` |
   | Reads | `/work` and `/context` (`--add-dir`); elsewhere refused |
   | Writes | `--allowedTools` `Edit(//work/.b42/decide.json)` only |
   | Settings, MCP | `--setting-sources user` (empty home), strict, none |
   | Repository `allow` | not added |

   It works in a clone of the default branch, never of the pull request, and
   reads the changes as context files. In print mode a call that would ask is
   refused, so it raises no permission item.

   **What it keeps.** The Claude token stays in the environment, because the
   CLI needs it. The container keeps the default Docker network, so the CLI
   process reaches the internet and the host; the agent has no tool that opens
   a connection. It gets no GitHub token and no database password, and pushes
   nothing.

   **Code checks the run** before it takes the proposal, else the item waits:
   the run's first output line lists no other tool and names mode `default`,
   and the proposal does not contain the token. An adapter with no restricted
   command refuses the run.

7. **An approval holds for what was judged.** For a protected path, bureau42's
   `approve` holds only while the pull request's whole diff is the one judged,
   not only its protected files (ADR-0021 point 3 stays for the owner). For
   `intent` and `cut` the head is read again before the answer is written.
8. **T2 does not pass on its own over a StR change** that no owner saw: when
   bureau42 approved T1 and the pull request then changes
   `docs/requirements/stakeholder.md`, the `cut` item is raised and waits.
9. **Never the owner's word.** Until `keep`, every place that passes the answer
   or note on names bureau42 and says unconfirmed, the context pack and the
   playbooks too (arc42 08 "Who answered").

## Options considered

| Option | Means |
| --- | --- |
| **A. Code rules around an agent** | A misled agent stays inside the rules |
| B. The agent answers by `b42` | Little code; limits are only prompt text |
| C. Rules only, no agent | T1, T2 and questions cannot be answered |
| D. Each lane decides | Limits in five places; one gets missed |

For the deciding run:

| Option | Means |
| --- | --- |
| **1. Restricted command line** | Small; rests on the CLI keeping it |
| 2. Keep the headless command | A planted text gets a shell and the token |
| 3. Cut the network too | Needs a proxy to the model API; much more to build |

## Consequences

- `ASSUMPTION`: the pinned Claude Code (2.1.358) takes these flags and path
  rules as written, and its first output line names the tools and the mode.
  None of this was run. A golden test holds the command line; only a run with
  the real CLI shows that the CLI keeps it.
- The token check finds the token as written, not an encoded one. It rests on
  the read limit to keep the token out of the agent's sight.
- A misled agent can still propose a wrong answer and write a misleading note.
  A note goes to a later step, which has all the tools of a headless step.
- Protected code can go live before the owner has seen it: auto mode can
  approve a merge and then the deploy.
- The deploy rule is blunt. A change to `crates/b42/src/main.rs` or
  `crates/b42-store/src/**` waits, however harmless.
- The list of protected files that wait (SYS-94) does not name the merge queue,
  auto mode's own crate or the agent adapter that restricts the run, so auto
  mode may approve a change to its own rules, as a critical decision. It takes
  effect only with a later deploy, which the data-loss rule need not stop. The
  design recommends that the owner add `crates/b42-auto/**`,
  `crates/b42-queue/**` and `crates/b42-agent-claude/**` to the files that
  wait; it does not do so itself.
- The new-migration rule allows only statements it knows to add. Any other
  statement rates high.
- Judgement calls (does an answer change a StR, does code delete data) rest on
  the agent. Only the file rules hold against a misled one.
