# ADR-0013: Slice PRs come from main; the daemon schedules the DAG

- Status: accepted (owner, 2026-12-24: G3 design Q2 and Q3 as recommended,
  A, A)
- Requirements: SYS-36, SYS-37, SYS-38, SYS-39

## Context

Cut writes a slice plan with a DAG (`after`) and `paths` per slice. G3 builds
the slices in parallel. Principle 2 says pull requests never stack on one
another. The usage-limit stops of RC4 show that unbounded parallel runs
exhaust the plan window.

## Decision

1. **One pull request per slice, from `main`** (Q2). Branch
   `slice/<n>/<id>`, base `main`, merged by the queue on its CI proof, with no
   owner approval, on the demo project only (as ADR-0002 and decision 3).
2. **A slice starts when every `after` slice is `shipped`**, meaning merged to
   `main` (Q3). The child branches from a `main` that has its parents.
3. **At most 3 slices build at once per repo.** The cap is in
   `bureau42.toml`. `ASSUMPTION`: cap 3.
4. **A usage guard.** No new run starts while the plan window is at 85 % or
   more; runs in flight finish. The 85 % is an owner decision. The guard is
   built with the cost pane, before G3 needs it, and G3 reuses it. Its source
   is `ASSUMPTION`: the sum of `step_runs` plan usage in the last 5 hours
   against a window size. No code reads usage limits today. Amended
   2026-12-24 (owner, on PR #65): the window size is a daemon setting
   (`B42_PLAN_WINDOW_PU`), not in `bureau42.toml`, because the plan window
   belongs to the Claude account and every repository shares it. The owner
   asked for the real usage instead of a guessed size; that source is being
   found. Amended 2026-12-26 (owner, #145): the source is the actual usage
   and nothing is estimated; see the amendment below, which replaces the
   `ASSUMPTION` on the source above.
5. The scheduler is plain daemon code, no LLM (RC4).
6. **The daemon checks paths.** It rejects a slice diff that touches a file
   outside the slice's `paths`, or a `never:` path; one rerun with the
   reason, then an exception. An agent does not check this (principle 4).
7. **A slice exception does not stop independent slices;** its dependants
   wait.

## Options considered

| Option | Means |
| --- | --- |
| **Q2 A. One PR per slice from `main` (decided)** | Principle 2; no stacked PRs |
| Q2 B. A feature branch with slice PRs into it | One merge to review, but the branch drifts from `main` and needs its own Rebase |
| Q2 C. One PR per feature | Slices become commits; no parallel PRs, no per-slice CI proof |
| **Q3 A. After parents `shipped`, cap, usage guard (decided)** | No stacked PRs; bounded usage |
| Q3 B. After the parent's PR is green | Faster, but the child builds on code that may not merge |
| Q3 C. No cap | Fastest; invites the usage-limit stops of RC4 |

## Consequences

- Good: every slice builds on merged code; a parent failure invalidates
  nothing.
- Bad: a child waits for its parent's queue and CI, which is most of the wall
  time (G1 results).
- Closed (#145): the guard may be blind. It now reads the plan's real window
  (amendment of 2026-12-26).

## Amendment (2026-12-25): runs in flight count, and a pass does not wait

The owner asked to fix both, as open points of the scheduler (PR #108).

1. **The guard counts what is in flight.** A run reports its usage only when
   it ends, so runs started together could pass 85 %. A new run now starts
   only if the usage, what is expected of every run going on and of itself
   stay under 85 %; with nothing in flight the usage alone decides, so one run
   can always start. `ASSUMPTION`: expected is the 0.75 quantile of the step's
   last 20 runs with usage, 0.25 pu with none, converted with
   `B42_PLAN_WINDOW_PU`; a run `running` for 120 minutes is dead. A real
   reading may already hold part of a running run's usage, which is then
   counted twice: the guard errs on the careful side.
2. **A scheduler pass does not wait for its runs.** Tasks outlive the pass and
   each owns one story (or one feature's Accept step), so decision 3's cap
   holds across passes and features, and features of a repository may run side
   by side. A slot that frees is taken by the next pass.

## Amendment (2026-12-26): the usage is read, never estimated (#145)

The guard dropped a reading after 30 minutes and fell back to an estimate. A
reading came only from a running step, so a high estimate blocked the guard by
itself. The owner decided: read the actual usage, do not estimate.

1. With no current reading (older than 30 minutes, or its window has reset),
   bureau42 runs `claude -p "/usage" --output-format json` on the host. It
   starts no model turn. The figures are recorded as the readings of runs are.
2. If that fails, or the text is not in the known form, no new run starts. The
   daemon log and the cost pane say why. The next try is a minute later at the
   earliest.
3. The daemon also reads when a reading expires, so the cost pane, which only
   reads the database, has a figure.
4. The guard no longer adds headless runs that ended after the newest reading:
   that was an estimate of spent usage. Such a run shows with the next reading.
5. `B42_PLAN_WINDOW_PU` remains only to convert the usage expected of runs in
   flight into a share of the window.
6. The 85 % is the default. `usage_limit_percent` in the host's settings file
   (SYS-38) replaces it, also against the usage read here.

## Amendment: a new window and old readings (#208)

Right after the 5-hour window reset, `/usage` had no current-session line, so
no reading succeeded and no run started. `ASSUMPTION`: the owner has not
confirmed the points below.

1. A result with a week line and no current-session line is 0 % of the 5-hour
   window, recorded with no reset time.
2. A run starts only on a reading at most 5 minutes old, and the usage is read
   anew from 4 minutes on. This replaces the 30 minutes of point 1 above for
   reading and starting; the cost pane still shows a reading for 30 minutes.

## Amendment (2026-12-28): the default window size (#204)

The default of 2.5 pu held ready stories at 30-39 % usage. `ASSUMPTION`: the
default of `B42_PLAN_WINDOW_PU` is 35 pu, from one interval measured on
2026-12-27 (12.22 pu of runs while the reading rose from 4 % to 38 %).

## Amendment: the seven day window holds too (#233)

The guard judged only the 5-hour window, so runs went on with the week at 98 %.

1. New runs wait while the 5-hour or the seven-day window is at the limit or
   above. The hold ends at the latest reset of what holds.
2. `ASSUMPTION`: one limit applies to both windows. The usage expected of runs
   in flight is counted against the 5-hour window only, as the size of the week
   window in pu is not known.
