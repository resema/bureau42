# ADR-0011: A Check step reviews each proposal before it reaches the owner

- Status: accepted (owner, 2026-12-24: Q1 to Q4 as recommended, A, A, A, A)
- Requirements: [SYS-19](../../requirements/system.md#sys-19-t1-intent),
  [SYS-23](../../requirements/system.md#sys-23-t2-cut-and-its-auto-pass),
  [SYS-26](../../requirements/system.md#sys-26-two-touches), SYS-30 (PR #56),
  SYS-31 (proposed below)
- Source: owner, canvas thread e5614748, 2026-12-24: "A proposal should be
  double checked to propose actual good stuff. Review the architecture, the
  code base, the requirements, the upcoming work and so on." Approved as
  "okay, do it", with v1's checked owner questions as the base.

## Context

Shape, Design and Cut each run one fresh agent session with no chat
(ADR-0005). The daemon checks only their form: a Given/When/Then scenario
(SYS-18), IDs inside the reserved block, a `slices.toml` without cycles
(SYS-22). Nothing checks whether the content is good: whether the intent
contradicts an accepted ADR, whether a requirement already exists, whether a
slice touches files that another feature in flight also changes, or whether
a claim about the code is true. The owner reads that at T1 and T2.

v1 solved the same problem for owner questions (v1 ADR-0048): an author, a
reviewer and a checker agent (Sonnet, Sonnet, Haiku). Each finding had to
quote its source, the author revised on confirmed findings, and what was cut
went into the handoff. In v1 this ran inside the desk session as subagents.

What v2 has today (code on `main`, 2026-12-24):

- A step is a playbook for the one agent image, run by `b42-runner` with a
  context pack, a token budget and a timeout (`crates/b42-feature/src/shape.rs`,
  `FeatureLane::shape`).
- T1 is raised in `FeatureLane::intent` as soon as the feature is `shaped`;
  T2 in `FeatureLane::t2` as soon as it is `cut`, and T2 passes on its own
  when the PR adds no ADR and no slice overlaps a `never:` path (SYS-23).
- A rejected result gets one automatic rerun with the rejection as new input
  (`retry_or_raise`, SYS-9), then an exception.
- What is in flight (other features, their state, reserved IDs, planned
  slices) is in Postgres only. A step's clone does not show it.

## Decision

1. **Check is a step of its own** (Q2). A playbook `playbooks/check.md`, a
   fresh session, Sonnet at medium effort like the other steps (ADR-0008),
   its own token budget. It reads, it does not write: it makes no commit and
   writes its findings to `.b42/check.json` in the work directory, which the
   daemon reads from the run's `repo_dir`. A Check run with a commit is
   rejected.
2. **Check runs before T1 and before T2** (Q1). In `shaped`, before the T1
   item is raised, it reviews Shape's draft. In `cut`, before T2 is decided,
   it reviews Design and Cut together. No new feature state: the result is
   kept in Postgres (new table `feature_checks`: feature, stage, head commit,
   round, verdict, findings, run id), keyed by the PR's head commit. A
   send-back adds a commit, so the next draft is checked again by itself.
3. **What Check reviews against.** The context pack holds, besides the PR's
   diff against the default branch:
   - the arc42 sections and the ADR index (number, title, status) of the
     default branch, and the ADRs and requirements the feature cites by ID;
   - the requirements files (StR, SYS);
   - the upcoming work, written by the daemon from Postgres: every other
     feature that is not final (number, title, state, reserved ID blocks,
     the files its PR changes) and every planned slice with its paths;
   - the clone of the branch itself, so Check can read and grep the code.
   The playbook asks for four kinds of finding: a conflict with an accepted
   ADR or arc42 section; a requirement that duplicates or contradicts an
   existing one; a claim about the code that the code does not support; an
   overlap with upcoming work (same files, same requirement, an order that
   breaks), or a slice spec that asks for a test pinning behaviour a later
   slice of the same plan changes. Style and wording are not findings.
4. **Every finding quotes its source, and the daemon verifies the quote.**
   A finding is `{stage_step, kind, claim, fix, quote: {ref, path, text}}`,
   where `ref` is the feature branch, the default branch or `upcoming`. The
   daemon drops a finding whose quoted text is not found verbatim in that
   file at that ref (or in the upcoming-work file), and logs the drop. This
   replaces v1's Haiku checker with code: same guard (no finding without a
   real source), no extra run.
5. **One revise round** (Q3). If verified findings remain, the daemon reruns
   the earliest step a finding names (Shape before T1; Design or Cut before
   T2) once, with the findings as its new input (SYS-9), then checks again.
   Findings still open after that round do not stop the feature: they go
   into the T1 or T2 item, each with its claim, its quote and the proposed
   fix (SYS-30), under "Check found, not fixed". The item also says how many
   findings the revise round fixed.
6. **Open findings block T2's auto-pass** (Q4). SYS-23's auto-pass gains a
   third condition: Check left no open finding. Otherwise T2 is raised, and
   its "why you are asked" lists the open findings.
7. **A failed Check is not a stop.** Over budget, timeout or an unreadable
   `.b42/check.json`: one rerun of Check, then the item is raised without a
   check and says so in its first line. The owner is never blocked by the
   reviewer.

Proposed requirement, added to `docs/requirements/system.md` with the build:

> **SYS-31 Check.** WHEN Shape succeeds, and WHEN Cut succeeds, THE SYSTEM
> SHALL run a Check step that reviews the design pull request against the
> accepted ADRs and arc42 sections, the requirements, the code and the
> upcoming work, before it raises T1 or decides T2. THE SYSTEM SHALL keep
> only findings whose quoted source it finds verbatim, SHALL rerun the named
> step once with them as new input, and SHALL show the findings still open in
> the T1 or T2 item. T2 SHALL NOT pass on its own while a finding is open.

## Owner questions

### Q1: Where does Check run? Decided: A

| Option | Means |
| --- | --- |
| **A. Before T1 and before T2 (decided)** | Two checks per feature: the intent before you read it, then Design and Cut together. Catches a wrong intent before Design builds on it |
| B. Before T2 only | One check per feature, cheaper. A wrong intent reaches you unchecked at T1 |
| C. Before T1 only | Design's ADRs and the slice plan reach you unchecked; T2 often passes without you, so nobody reads them |

### Q2: Who checks? Decided: A

| Option | Means |
| --- | --- |
| **A. A separate Check step (decided)** | Fresh session, its own playbook and pack; it did not write the draft, so it does not defend it. Fits the one-agent, one-playbook design |
| B. A reviewer subagent inside each step | No extra run start, but the reviewer shares the author's session and context, so it is not independent |
| C. v1's three agents (author, reviewer, Haiku checker) | Closest to v1; the Haiku checker is replaced by the daemon's quote check in A anyway, so C costs one run more for the same guard |

### Q3: What happens with findings? Decided: A

| Option | Means |
| --- | --- |
| **A. One revise round, the rest to you (decided)** | The step reruns once with the findings, Check runs again; what is left goes into your item with quotes and the proposed fix |
| B. No revise, all findings to you | Cheapest; you read every finding and decide, which is more of your time |
| C. Revise until clean | Up to the budget; can loop and cost several runs on a finding the author cannot fix |

### Q4: May T2 still pass on its own when Check left open findings? Decided: A

| Option | Means |
| --- | --- |
| **A. No: open findings raise T2 (decided)** | You see every unresolved finding before the design PR merges |
| B. Yes: findings only on T1 and on a raised T2 | Fewer items for you; an open finding on a plan without ADRs merges unread |

## Consequences

- Good: what reaches the owner has been read against the architecture, the
  requirements, the code and the work in flight by a session that did not
  write it. Every finding shown has a real, verified source.
- Good: no new feature state, no new inbox kind. T1 and T2 keep their
  options; the check's result is part of their text.
- Bad: two more runs per feature, and up to two revise reruns. ASSUMPTION:
  a Check run costs about 0.06 pu (Shape cost 0.19 pu on run 33 and writes
  far more); measured on the demo before the Demo bar is read.
- Bad: a feature takes longer to reach T1 and T2, by one or two runs.
- Bad: findings can be wrong in judgement even with a true quote. The owner
  still decides; the revise round is capped at one so a wrong finding costs
  at most one rerun.
- Open: the bug lane (Reproduce, Fix) gets no Check; its proof is the red and
  green test (ADR-0002). Decision PRs that the orchestrator opens (U10) get
  no Check here either; ASSUMPTION: they are checked the same way once a
  step writes them.
- Open: the size limit of the Check pack. ASSUMPTION: 40 000 characters as
  for the other steps (SYS-25); the upcoming-work file is cut first, oldest
  feature first, and the cut is listed in the pack.
