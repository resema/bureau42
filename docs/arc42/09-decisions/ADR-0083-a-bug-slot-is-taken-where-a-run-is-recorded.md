# ADR-0083: A bug slot is taken where a run is recorded

- Status: proposed (feature #441). The intent is approved; every line marked
  `ASSUMPTION` is not confirmed by the owner
- Requirements: StR-41, StR-151; SYS-38, SYS-110 to SYS-115, SYS-220 to SYS-226
- Replaces in ADR-0043: the last sentence of decision 2 (features go on while
  another bug of the repository has a run `running`) and the consequence about
  waiting for another bug step. The rest of ADR-0043 stays.

## Context

A repository ran one bug agent step at a time, because its bug lane awaited
each step. Now up to `bug_cap` run at once. The cap is needed in three places:
where a bug run starts, where feature runs are judged against a bug put first
(over all repositories), and where the board says what that bug waits for. The
last two read only Postgres and cannot read `bureau42.toml`.

## Decision

1. A **bug slot** is a `step_runs` row that is `running` and was recorded by the
   bug lane. The row says so (`step_runs.bug_slot`, `ASSUMPTION`: name). A run
   started by hand takes no slot (`ASSUMPTION`).
2. `run_step` records a bug lane's run only while its repository has fewer slots
   taken than its cap. It judges this in the reservation's transaction, under
   the plan window's lock, and early before cloning. A refusal is a wait like
   the plan window's: no failed run, no rerun, no Inbox item.
3. In the same place it refuses a run of a bug that has a run `running`, by
   hand too (SYS-222; `ASSUMPTION`: by hand).
4. The cap is copied to `repos.bug_cap` (`ASSUMPTION`: name), 2 until first
   read. The bug lane is its only writer and writes what it reads from
   `bureau42.toml` on the default branch before it starts a step.
5. A bug put first holds feature runs while it is `recorded` or `red`, has no
   run `running` and its repository has a free slot. With all slots taken it
   holds the runs of other bugs only (owner, 2027-01-02, relayed by Claude,
   #442). `ASSUMPTION`: the free slot case while other bugs run.
6. The bug lane starts each tick that may run an agent step in a task of its
   own, at most `bug_cap` at a time, the bug put first before the others, then
   by age (`ASSUMPTION`: the order).

## Not chosen

- A counter in the daemon's memory: the feature lanes' hold, the board and
  `b42 bug start` could not see it, and it is judged apart from the run's row.
- Passing the cap into each judgment: the feature lanes of other repositories
  and the board would have to fetch the chosen bug's `bureau42.toml`.
- One lane runner per slot: two intakes and two lane locks per repository, and
  the order between the runners is left to chance.
- Counting bugs by state: merge and test-change runs start from `queued` and
  `green`.

## Consequences

- Good: one place bounds the slots, whatever starts the run.
- Good: `bug_cap = 1` gives one bug step at a time, merge and test-change runs
  included.
- Bad: `repos.bug_cap` is a copy. After a change of `bureau42.toml`, the board
  and the hold use the old number until the lane next has a step due.
- Bad: a `running` row that nobody ends keeps its slot until the daemon starts
  again and marks it lost.
- Bad: a second slot spends the plan window faster; SYS-38 still bounds it.
