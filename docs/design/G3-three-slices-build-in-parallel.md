# G3 design: three slices build in parallel and merge without me

Status: decided, 2026-12-24. The owner took every recommendation ("as
recommended") and vetoed no choice in §2 (ADR-0012 to ADR-0015). Goal G3 of the
[proposal](../proposals/2026-12-22-bureau42-next.md) (Part 6), with the flow of
Part 4.2, principles 4.1 (2, 4, 6) and the merge model of 4.3. It builds on
[G2](G2-a-feature-walks-shape-to-cut.md) and its
[results](G2-results.md).

**The demo:** a seeded feature that G2 has cut into three slices is built
with no owner touch. The daemon starts every slice whose parents are done, up
to the cap, and each slice makes its own pull request. The queue merges them.
A conflict between slices is handled by Rebase, then Resolve. When the last
slice is merged and `main` is green, the feature is `built`. You only hear of
it if something goes wrong.

G3 ends at a built feature. Accept, the monitor and goals are G4.

## What G2 leaves behind

| What | Where | State today |
| --- | --- | --- |
| Slice plan | `docs/features/<n>/slices.toml`, one `[[slice]]` with `id`, `title`, `after`, `paths`, `spec` (`crates/b42-feature/src/cut.rs`, `playbooks/cut.md`) | Merged with the design PR; checked for cycles and unknown `after` |
| `slices` table | `crates/b42-store/migrations/0011_feature_cut.sql`, key `(feature_id, slice_id)` | Only `waiting` is written; `state` has no check, G3 names the states |
| Feature states | `crates/b42-feature/src/state.rs`: `idea` … `planned`, `exception`, `dropped` | `planned` is final; G3 adds `building` and `built` |
| Build loop | `crates/b42-bug`: Reproduce (test only, CI red), Fix (code only, may not touch the test, CI green), queue | The closest model for a slice |
| Merge queue | `crates/b42-queue`: serial per repo, CI on the updated branch, 30 min check timeout | Reused as is |
| Rebase | ADR-0008, `crates/b42-feature/src/rebase.rs`: one merge of the default branch after a queue conflict | Documents of a design PR only |
| Check | ADR-0011, `crates/b42-feature/src/check.rs` | Reviews the design PR; not slices |
| ID blocks | `feature_ids` (0012): StR, SYS, ADR per feature | A slice writes no requirements, so unused |
| Runs | `step_runs` (token budget, wall timeout, plan usage per run); interactive panes (ADR-0009, ADR-0010); one container per run (decision 4) | Reused; `step` check needs `test`, `build`, `resolve` |
| Policy | `bureau42.toml`: test command, `never:` paths | Reused |

## 1. What you decide

Each question has options; the **bold** one was recommended and chosen.

### Q1 — What is one slice build?

| Option | Means |
| --- | --- |
| **A. Test, then Build (test-first, two steps)** | Test writes the slice's scenarios as tests only; CI must fail on exactly them. Build writes the code and may not touch those tests; CI must pass. "Verify" is CI, not an agent. As the bug lane (ADR-0002) |
| B. One Build step | One agent writes tests and code. One run, cheaper; nothing stops it from weakening its own test |
| C. Build, then an agent Verify | Build as B, then a second agent reviews. Costs a run and judges in prose what CI can show |

Who writes the tests: in A, the Test step, from the slice's `spec` and the
feature's acceptance scenarios (SYS-18), not the Build step.

### Q2 — Branch and pull request shape

| Option | Means |
| --- | --- |
| **A. One PR per slice, from `main`** | Branch `slice/<n>/<id>`, base `main`, merged by the queue. Principle 2; PRs never stack on one another |
| B. A feature branch; slice PRs into it; one PR to `main` | One merge to review, but the feature branch drifts from `main` and needs its own Rebase |
| C. One PR per feature | Slices become commits; no parallel PRs, no per-slice CI proof |

### Q3 — How the DAG is scheduled

| Option | Means |
| --- | --- |
| **A. A slice starts when every `after` slice is `shipped` (merged to `main`); at most 3 slices build at once per repo; a usage guard** | The child branches from a `main` that has its parents, so no stacked PRs. Cap 3 is `ASSUMPTION`, in `bureau42.toml`. No new run starts while the plan window is at 85 % or more (owner decision; built with the cost pane, before G3 needs it); runs in flight finish. Plain daemon code, no LLM (RC4) |
| B. A slice starts when its parent's PR is green | Faster, but the child builds on code that may not merge; a parent failure invalidates it |
| C. No cap | Fastest; invites the usage-limit stops of RC4 |

The guard is built once, with the cost pane (owner decision 2026-12-24),
and G3 reuses it. Its source is `ASSUMPTION`: the sum of `step_runs` plan
usage in the last 5 hours against a window size in `bureau42.toml`. No code
reads usage limits today.

### Q4 — The Resolve step

| Option | Means |
| --- | --- |
| **A. Rebase once, Resolve once, then an exception** | A queue conflict gets Rebase (a merge of `main`, as G2). If CI is then red, or Rebase fails, a Resolve agent gets only the two diffs, both slice specs and the failing output; the result goes through CI again. A second failure is an Inbox exception (SYS-9), as G1 and G2 |
| B. Resolve only | One agent for all conflicts; pays an agent for textual merges |
| C. Exception at once | No agent; every conflict costs you a touch |

### Q5 — When is a feature built, and is there a T3?

| Option | Means |
| --- | --- |
| **A. `built` = every slice `shipped` and CI on `main` green; no touch** | The last slice's scenarios are the acceptance demo (`playbooks/cut.md`), so green `main` proves it. Deploy and the Accept step are G4 |
| B. As A, plus a T3 for you | A third touch per feature; against "merge without me" and the two-touch bar |
| C. As A, plus an agent acceptance check | A run to re-check what CI already ran |

### Q6 — Build tab and feature workspace

| Option | Means |
| --- | --- |
| **A. A herdr workspace per building feature** | Part 5 version B. Left: `b42 feature <n>` (steps, slices with state, DAG). Centre: the run panes of this feature, closed 10 minutes after each run ends. Right: the slice's spec. Opened when the feature turns `building`, closed 10 minutes after `built`. The Runs tab keeps the bug runs; the Board shows one line per feature |
| B. One Build tab in the `bureau` workspace | All slices of all features in one grid. Less to build; no focus on one feature |
| C. Only the Board | No panes; `enter` on a slice opens its run's follow pane |

### Q7 — The demo bar

| Option | Means |
| --- | --- |
| **A. Three slices, at least two at once, merged with zero touches; at most 45 minutes and 1.0 pu from `planned` to `built`** (plan usage changed 2026-12-25 by the owner after B6; it was 0.6 pu, see [G3 results](G3-results.md)) | `ASSUMPTION`, from [G2 results](G2-results.md) (Rebase 0.036, a bug's Reproduce and Fix about 0.07 together) and the first measured Check (0.088, 2026-12-24). Per slice about 0.07 (Test) plus 0.09 (Build); three slices 0.5; plus one Rebase or Resolve |
| B. As A, with a looser budget | If the measured cost misses, propose the new bar openly |

### Q8 — Slice plan for building G3

Approved as written. B1 and B2 can run in parallel.

| Slice | Contents | After |
| --- | --- | --- |
| B1 | Slice states, scheduler (DAG, cap, usage guard) and the `building`, `built` feature states | — |
| B2 | Test and Build steps: playbooks, red and green proof, paths check, slice PR | — |
| B3 | Slice queueing; Rebase for slice PRs; Resolve step | B1, B2 |
| B4 | Feature workspace and `b42 feature` rail | B1 |
| B5 | Demo seed of a three-slice feature; `b42 demo reset` clears slice branches | — |
| B6 | End to end: the seeded feature reaches `built` with no touch | all |

## 2. Choices I made — not vetoed

| Choice | Why |
| --- | --- |
| Slice states: `waiting`, `ready`, `testing`, `building`, `queued`, `shipped`, plus `exception`, `dropped` | The Board already colours `shipped`, `building` and `ready` (UI design §6) |
| The daemon rejects a slice diff that touches a file outside the slice's `paths`, or a `never:` path; one rerun with the reason, then an exception | Cut keeps sibling `paths` apart; the daemon checks it, not an agent (principle 4) |
| Test and Build use Sonnet at medium effort, a token budget and a wall timeout each; Resolve the same | As G1 and G2 (ASSUMPTION: no high-effort run measured) |
| A rerun needs new input (failure text); identical reruns are refused | Principle 7, SYS-9 |
| A slice exception does not stop independent slices; its dependants wait | Keeps parallel work moving |
| A slice PR merges through the queue on its CI proof, no owner approval, demo project only | As bugs (ADR-0002) and decision 3 |
| Check does not run on slices in G3 | ASSUMPTION: CI is the proof; measure first |

## 3. How it works

```text
 planned ──► scheduler ──► Test ──► red proof ──► Build ──► green proof ──► queue ──► shipped
 (DAG in     (daemon:      (agent:   (CI fails    (agent:   (CI passes)    (rebase,   (children
 Postgres)    after, cap,   tests     on exactly   code)                    CI,        become
              usage)        only)     them)                                 merge)     ready)
                                          │            │          │           │
                                          └────────────┴── Rebase ─► Resolve ─► exception (Inbox)
 all slices shipped + main green ──► feature built
```

| Part | Does | New in G3 |
| --- | --- | --- |
| `b42d` daemon | picks ready slices, runs steps, checks paths, queues PRs, sets `built` | scheduler, slice lane, usage guard |
| agent container | one step per run, a context pack in, commits out | playbooks `test.md`, `build.md`, `resolve.md` |
| `b42` | feature workspace, rail pane | `b42 feature <n>` |
| target repo | `slice/<n>/<id>` branches and PRs | none beyond G2 |

## 4. Data and state

| Item | Change |
| --- | --- |
| `slices` | `state` gets a check for the states in §2; add `pr_number`, `branch`, `started_at`, `shipped_at` |
| `features.state` | add `building` and `built`; `planned → building → built` |
| `step_runs.step` | add `test`, `build`, `resolve`; a slice id column |
| Postgres only | slice runs, queue entries and the guard's usage; nothing live goes into git (decision 2) |

## 5. Requirements and ADRs this adds

Numbers start at SYS-35 because other work in flight takes SYS-32 and SYS-33
(the PRs pane) and SYS-34 (the duplicate-feature fix). No ADR is in flight,
so the ADRs are ADR-0012 to ADR-0015.

| ID | Says |
| --- | --- |
| SYS-35 | A slice is built by a Test step, then a Build step; Build may not change the tests (Q1) |
| SYS-36 | A slice has one pull request from `main`, merged by the queue on its CI proof (Q2) |
| SYS-37 | A slice starts when all its `after` slices are `shipped`, within the cap (Q3) |
| SYS-38 | No run starts while plan usage is at 85 % or more (Q3) |
| SYS-39 | A slice diff outside its `paths` or on a `never:` path is rejected (§2) |
| SYS-40 | A slice PR with a conflict gets Rebase, then Resolve, then an exception (Q4) |
| SYS-41 | A feature is `built` when all slices are `shipped` and `main` is green (Q5) |
| SYS-42 | A building feature has a workspace with its steps, slices, DAG and runs (Q6) |
| SYS-43 | A built feature costs no owner touch unless an exception is raised (Q7) |

| ADR | Records |
| --- | --- |
| ADR-0012 | A slice build is Test then Build (Q1) |
| ADR-0013 | Slice PRs and DAG scheduling: from `main`, cap, usage guard (Q2, Q3) |
| ADR-0014 | Resolve step (Q4) |
| ADR-0015 | G3 building blocks: Q5 to Q8 and §2 |

## 6. Risks and what we measure

- A flaky test fails a slice's green proof: count reruns and exceptions per
  slice.
- Sibling slices share a file despite Cut: count path rejections and Resolve
  runs.
- The usage guard was blind (it estimated the window from the runs' pu).
  It now reads the real 5 h share that Claude Code reports to the status line
  of an interactive run (`rate_limits`), and falls back to the estimate when
  no valid reading exists; both show their source. `ASSUMPTION`: the status
  line fires in our interactive container runs, and every run uses the
  owner's claude.ai subscription login (with an API key `rate_limits` is
  absent and the guard stays on the estimate). Measure: the share of guard
  checks answered from a reading rather than the estimate; compare the two
  while both exist. Headless runs add no reading. The 7 day window is shown,
  not guarded.
- Interactive runs stop at Claude permission prompts (ADR-0009, ADR-0010;
  run 33 stopped once). Each prompt is a touch and breaks the zero-touch
  bar. Test and Build need their tool permissions settled before the demo:
  count prompts per slice; the demo bar counts each as a touch.
- Cost per slice (Test, Build, Resolve) against the Q7 numbers; time from
  `planned` to `built`.
- Wall time is mostly CI and queue polling (G1 results): measure queue wait
  per slice.

## 7. Out of scope

- G4: the Accept step, the monitor, goals as tags, the Plan tab, deploy.
- G5: self-hosting.
- Spikes inside Build; a Check step on slices; a T3 touch.
- A merge policy beyond the demo project; owner approval stays for real repos.

## 8. Disagreements to settle

- `playbooks/cut.md` says slices "can be built one after the other"; G3's goal
  is parallel. Cut's `paths` rule already supports parallel work; the wording
  changes in B2.
- Proposal 4.1 (6) defines slice done as merged, deployed and scenarios green
  on the running product. The demo project has no deploy, so G3 stops at
  merged and green `main`.
- Proposal 5.3 opens a feature workspace at T1; the UI design (Q3) defers it
  to G3. This document opens it at `building`.
- `slices.state` and the Board colours both name G3 as the decider; §2 fixes it.

## 9. Build notes

### B2 is built (Test and Build steps)

B2 (Test and Build steps) is in `crates/b42-feature/src/slice.rs`. It is the bug
lane's loop for one `slices` row and reuses the bug lane's checks
(`check_reproduce`, `check_red_ci`, `check_fix`) and ports. The one entry point
for B1's scheduler is `SliceLane::tick(feature_id, slice_id)`, tested with the
bug lane's fakes.

What B2 does, by requirement:

- SYS-35: `ready` runs Test (base: default branch; one commit; tests only, under
  the test paths); `testing` waits for CI, which must fail on exactly the added
  tests; `building` runs Build (base: `slice/<n>/<id>`; may touch no test file
  and none the Test step touched) and waits for green CI.
- SYS-39: every file of a Test or Build commit must be inside the slice's
  `paths` and on no `never:` path. One rerun with the reason as new input, then
  an Inbox exception with `retry` and `drop`. Unlike the bug lane, a `never:`
  path also gets one rerun (design §2).
- SYS-36: once Build is green the lane opens one pull request from
  `slice/<n>/<id>` into the default branch and leaves the slice `green`.
- SYS-9: every rerun carries new input (the reason, the CI text, the owner's
  note); the runner refuses an identical one, which is an exception at once.
- SYS-32: handoffs are `docs/features/<n>/handoffs/<slice>-test.md` and
  `<slice>-build.md`. ASSUMPTION: the owner named the feature folder only; the
  slice id in the name keeps two slices apart. The pull request description
  holds this slice's two handoffs, not the feature's earlier ones.

Added for it: migration `0021_slice_build.sql` (steps `test`, `build` and a
`slice_id` on `step_runs`; the lane's columns on `slices`),
`Step::Test`/`Step::Build` in the runner and the wire, `StepRequest.slice_id`,
and `playbooks/test.md` and `playbooks/build.md`. Both steps use the runner's
defaults (Sonnet, medium effort, 5 000 000 tokens, 20 minutes): ASSUMPTION, as
in §2. `playbooks/cut.md` no longer says "one after the other" (§8).

Left to the others:

- B1: the `slices.state` check (it must allow `green`, an ASSUMPTION of B2
  between `building` and `queued`), setting `waiting` to `ready`, the cap, the
  usage guard, the `building` and `built` feature states, `started_at` and
  `shipped_at`. A `green` slice returns `Stopped` from `tick`; B1 decides
  whether it still counts against the cap.
- B3: queueing a `green` slice (`pr_number`, `branch` are on the row), Rebase
  and Resolve, `queued` and `shipped`, the `resolve` step. Marked `TODO(B3)` in
  `slice.rs`.

### B1 is built (slice states, scheduler, `building` and `built`)

- Migration `0022_slice_states.sql`: `slices.state` check with `waiting`,
  `ready`, `testing`, `building`, `green`, `queued`, `shipped`, `exception`,
  `dropped` (`green` is B2's: PR open, CI green, waiting for the queue);
  `slices.started_at`, `shipped_at` (and `pr_number`, `branch` with `if not
  exists`); `features.state` gets `building` and `built`, the resume check gets
  `planned` and `building`.
- `crates/b42-feature/src/sched.rs`: the scheduler, run per repository on every
  daemon pass, beside the feature lane (`crates/b42-wire/src/features.rs`).
  `planned` with slices becomes `building`; `waiting` becomes `ready` when
  every `after` slice is `shipped`; `ready` slices start while a slot is free
  under `slice_cap` (`bureau42.toml`, default 3, `ASSUMPTION`). A slot is a
  slice that is `testing` or `building` in the repository, or one with a run
  going on, so Resolve on a `queued` slice takes one (owner decision,
  2026-12-25); a `green` or `queued` slice with no run does not count
  (`ASSUMPTION`). The cap and the plan window are read again before each Test,
  Build and Resolve run (SYS-38; owner decision, 2026-12-25). All slices
  `shipped` and CI green on `main` at the merge commit of the last shipped
  slice's PR (`ASSUMPTION`) makes the feature `built`; a red `main` there, a
  cycle or an unknown `after` raises a feature exception.
- A pass starts what it can and returns (owner, 2026-12-25). Each story, and
  the Accept step of each `built` feature, has a task of its own that outlives
  the pass; no other pass touches what a task holds, so nothing is driven
  twice, and the cap holds across passes and features. Independent features of
  a repository run side by side under that one cap. The Accept step is one run
  per feature and takes no story slot. A slot a task frees is taken by the next
  pass. After a daemon restart the runs that were going on are marked `lost`.
  One daemon schedules a repository, by an advisory lock (`ASSUMPTION`: one
  daemon per database).
- The usage guard counts what is in flight (owner, 2026-12-25): a new run
  starts only if the window, the usage expected of every run going on (all
  repositories and lanes) and its own stay under 85 %; with nothing in flight
  the window alone decides. Judged and recorded in one transaction
  (`b42_store::usage::guard`). `ASSUMPTION`: a step's expected usage is the
  0.75 quantile of its last 20 runs with usage, 0.25 pu with none; a `running`
  row older than 120 minutes is dead.
- How B2 plugs in: implement `sched::SliceStepper` as a thin adapter over
  `SliceLane::tick(feature_id, slice_id)` and pass it to
  `FeatureLoop::with_stepper` in `b42d` (marked `TODO(B2)` in
  `FeatureLoop::new`, which uses a no-op stepper that starts nothing). The
  scheduler ticks `ready` slices (cap permitting) and every `testing` or
  `building` slice until the tick stops advancing or its next run has to wait;
  a `PlanWindowHeld` error is not a failure.
- B3 must write `pr_number` and `shipped_at` when a slice ships (the `built`
  check reads them) and tick `green` and `queued` slices.

### B5 is built (demo idea 4, reset)

- Prepared idea 4, "Payment terms on an invoice: due date and
  early payment discount" (`demo/seeds/features/feature-4.md`), is the demo
  feature of the G3 bar: `b42 demo seed-feature 4`. It asks for three things
  that touch different files: a due date, an early payment amount, and a
  printout of both. Expected slice DAG, `ASSUMPTION` (Cut decides): slice A
  (due date) and slice B (early payment amount) with `after = []` and
  separate new modules; slice C (printout line) with `after = ["a", "b"]`.
  The same refusal as for ideas 1 to 3 applies to a second seeding (SYS-34).
- `b42 demo reset` already deletes every branch but `main`, so it removes the
  `slice/<n>/<id>` branches, closes every open PR (slice PRs included) and
  deletes the `slices` rows with their feature. B5 adds tests that pin this;
  the code did not need to change.

### Wiring (B2 into B1)

`impl SliceStepper for SliceLane` (a thin adapter over `tick`) is in
`slice.rs`; `FeatureLoop::new` builds it from the feature lane's code host,
runner and Inbox (`Ports::slice_ports`), so `b42d` runs it. The no-op stepper
and its `TODO(B2)` are gone.

### B4 is built (feature workspace and `b42 feature <n>`)

SYS-42, Q6 option A. No migration: the panes read `slices`, `features` and
`step_runs` (`feature_id`, `slice_id`) as they are.

- `b42 feature <n>` is the rail pane (`crates/b42-board/src/feature.rs`,
  `feature_render.rs`, loader `db::load_feature`): the feature lane's steps
  with the current one marked, the slices with `after`, state and PR number, the
  paths or the note of the selected slice, and the DAG as levels (a slice sits
  below its deepest parent; a cycle or an unknown `after` still draws).
  `b42 feature <n> --spec` is the spec pane: the spec of the slices being built
  (else the ready ones, else the first open one, else all). `--demo` shows fake
  data, `--repo` picks the repository when several have a feature `<n>`. A
  text of only digits is no idea text any more. `ASSUMPTION`: `<n>` is the
  issue number, as in `docs/features/<n>/`.
- The workspace is `crates/b42-herdr/src/feature_ws.rs`, one pass per 5 s in
  the daemon's pane loop. A feature that is `building` gets a workspace
  `feature <repo>#<issue>` with the panes `rail`, `runs` and `spec`. Slice runs
  open a pane in it (`run-<id>`, the same follower or attach command as on the
  `runs` tab) and close 10 minutes after the run ended (`panes`' helpers do the
  expiry). The `runs` tab keeps the bug runs: `panes::running_runs`,
  `interactive_runs` and `recent_runs` skip runs that have a `slice_id`. The
  workspace closes 10 minutes after `built`; one for a feature that is no
  longer wanted is closed too. A herdr restart's plain shells get `b42 feature`
  and the followers again; a pane the owner closed stays closed.
- The Board's running view has one line per building feature (`building`,
  "1 of 3 shipped, 2 running", the cost of its slice runs) and no line per slice
  run.
- `ASSUMPTION` (Q6 fixes the parts, not these): widths 30 % rail, 40 % runs,
  30 % spec; the `runs` pane keeps 10 % of the centre until the first run,
  as on the `runs` tab; runs stand side by side as there (owner, 2026-12-24:
  the second splits the first to the right and the first keeps 67 %, the third
  splits the widest to the right, later ones the largest downwards); the time of
  `built` is the feature's `updated_at`, which nothing writes after `built`.
- Not done: sidebar text for the feature workspace (owner, 2026-12-24: not for
  now; its label is its only sidebar text), and `enter` on a slice to open its
  run.

### B3 is built (slice queueing, Rebase, Resolve)

B3 is in `crates/b42-feature/src/slice.rs`, in the same `SliceLane::tick`. It
reuses the bug lane's merge queue (`Queue` port, `b42-queue`); there is no
second queue.

- SYS-36: a `green` slice is queued once (`queued`, the entry id on the row),
  from `slice/<n>/<id>`. When the queue has merged it, the slice is `shipped`
  with `merge_sha`, `pr_number` and `shipped_at` (stamped by `save`), which
  B1's `built` check reads. The scheduler now also ticks `green`, `queued` and
  `exception` slices every pass (B1 ticked `testing` and `building` only, so
  an owner's `retry` or `drop` on a slice exception was never read).
- SYS-40: the queue's own update of the branch with `main` is the Rebase of a
  slice PR. Owner's decision (24 Dec): a mechanical merge needs no agent, and
  G2's Rebase step (`playbooks/rebase.md`, documents only, keeps both
  sides) does not fit code, so there is no `Step::Rebase` for slices. When
  the queue ends the entry `failed` or `cancelled` (the text is "conflict
  with main", or the failing checks after its merge), `Step::Resolve` runs once
  (`playbooks/resolve.md`, Sonnet, medium effort, runner defaults:
  `ASSUMPTION`, as Test and Build) with that text as its input, the slice's
  spec, the specs of the slices already `shipped` and the PR's file list; the
  agent reads the two diffs in its clone. The daemon checks the result: one
  merge commit on top of the branch with `origin/main` as its second parent,
  no conflict marker, and every file the PR now differs in from `main` inside
  the slice's `paths` and on no `never:` path (SYS-39). A rejected result or an
  agent error is rerun once with the reason as new input. The merge is pushed
  (never forced) and the PR is queued again; the queue's own checks are "CI
  again". A second queue failure, or a Resolve that fails twice, is an Inbox
  exception (`retry`, `drop`). `retry` starts a fresh round with the text and
  the owner's note.
- Data: migration `0024_slice_queue.sql` (`ASSUMPTION`: 0024 was free; the
  Codex design reserved it for its S4, which is not started, so one of the two
  renumbers if S4 lands first): `step_runs.step` gets `resolve`; `slices` gets
  `queue_entry_id` (kept after shipping: the link from a slice to its queue
  entry, for queue wait), `resolves` and `merge_sha`; `resume_state` may be
  `queued`. No new slice state.
- Dropping a slice in the Inbox closes its pull request and deletes its branch
  (`DesignHost::delete_branch`, as `b42 demo reset` does), owner's decision
  (24 Dec). After a Resolve the PR description is rebuilt with the Resolve
  handoff, as after Test and Build (SYS-32). The Resolve handoff is
  `docs/features/<n>/handoffs/<slice>-resolve.md`.

## Amendment: a slice already satisfied (24 Dec)

Live finding on the demo: slice `discount-line` of feature #30 asked for
behaviour an overlapping earlier slice had built. Test correctly found no
failing test and made no commit; the lane rejected it twice ("exactly one
commit, it produced 0"), and the only ways out were retry or drop, a dropped
slice keeps the feature from `built`. The owner approved this change. The
requirement text has no ID yet (`ASSUMPTION`, see SYS-35, SYS-37, SYS-41 in
`docs/requirements/system.md`).

- Test may end `satisfied`: no commit, `.b42/test.json` with
  `{"verdict": "satisfied", "tests": ["tests/test_x.py::test_y", ...]}` (the
  path is `ASSUMPTION`, it mirrors Check's `.b42/check.json`), and the handoff
  (read from the work directory, as no commit holds it) naming the tests per
  acceptance point. `slice::check_satisfied` accepts it only if each test's file
  exists in the clone and the function name is found in it (`ASSUMPTION`: a
  whole-word match of the name, parametrization suffix and class path ignored).
  A rejection goes through the usual rerun once, then exception.
- New terminal slice state `satisfied`, detail
  `already on main: covered by <tests>`; no branch, no pull request; the
  handoff is kept (`set_handoff`).
  Migration `0025_slice_satisfied.sql` adds it to the state check. `shipped_at`
  is stamped too, so the slice's span ends.
- Scheduler: `satisfied` counts as `shipped` for `after` and for `built`. CI is
  judged at the merge commit of the last shipped slice's PR; with no shipped
  slice, at the current head of the default branch (`ASSUMPTION`; the branch
  name is given to the forge's check-runs call).
- `dropped` still blocks `built`. The Inbox item for "mark built anyway" is not
  built: the feature lane has no feature item that is answered while the
  feature stays `building`, so it needs a place to remember the item and its
  answer. Open point for the owner.
- Board: the feature view colours `satisfied` green and counts it
  ("1 of 3 shipped, 1 satisfied, ...").

## Amendment: a slice names the existing tests it changes (25 Dec)

A slice that changes behaviour an existing test pins could not be built: Test
could not change that test and Build may change no test, so CI stayed red. The
owner approved this change on 25 Dec; it has no ID (`ASSUMPTION`, as SYS-35 is
its nearest requirement).

- Cut names them: `changes_tests` in `slices.toml`, optional, entries as
  `tests/test_render.py::test_render_empty` (`playbooks/cut.md`). Cut's check
  rejects an entry unless the file is on the default branch and the function
  name is found in it (as for `satisfied`). `ASSUMPTION`: the file must also be
  under the test paths and inside the slice's `paths`, else Test could not edit
  it (SYS-39). Migration `0029_slice_changes_tests.sql` keeps it on the row.
- Red proof: CI on the Test commit must fail on exactly the new tests and the
  named ones. A new or named test that still passes rejects the step.
- In an existing test file that holds no named test, Test may only add lines:
  a removed or changed line, or a rename of the file, rejects the step (owner
  decision, 25 Dec). In a file that holds a named test it may also change
  lines. Every named test must still exist by file and function name after its
  commit.
  `ASSUMPTION`: a "test file" is one that defines a `test_` function.
- Build is unchanged: it may touch no test file, and the named tests pass with
  the green CI after Build. The note on red tests outside the slice counts the
  named tests' files as the slice's own.

### Open

- `ASSUMPTION`: the check is per file, not per function. Test could weaken an
  unnamed test in a named test's file that still passes.
- `ASSUMPTION` (risk): added lines can weaken a test too (an early `return`, a
  second `def` of the same name), in any existing test file. The add-only rule
  does not see that.
