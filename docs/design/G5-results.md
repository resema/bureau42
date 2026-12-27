# G5 results: bureau42 builds itself (B7 and B9, 2026-12-26)

The live run of G5 against the demo bar of
[the G5 design](G5-bureau42-builds-itself.md) section 3. **Draft: two rows are
`OPEN`.** As it stands, G5's demo bar is **not met**: the touch bar and the time
bar are missed, both on bug #134. It is one run, on bureau42's own repository.

Times are UTC; pu is the plan usage unit of the earlier results. The bar's
numbers are an `ASSUMPTION` of the design and were not measured before.

## What to know before reading the table

- **The hold of bug #134 was a false one, and bureau42's fault.** The
  plan-window guard held it on its own estimate (2.19 of 2.5 pu = 88 %, limit
  85 %); the highest real reading in that window was 8 %. Filed as #145. The
  time is given from the issue and from the end of the hold; the bar says
  "issue to merged", so the first number counts.
- **Permission requests count as touches.** Both of bug #134 (Inbox 37 and 38)
  came from a flaw of the Rust image, fixed in #136. The owner allowed the
  first and Claude entered the answer; Claude allowed the second under a rule
  the owner gave between the two.
- **Every Inbox answer for a deploy is one touch of the owner.** Claude entered
  the answers on the owner's word.
- **Claude Code sessions built G5** and watched the run. A watcher of the
  session and a read-only script outside the daemon are not part of bureau42.

## Result

Bugs: #134 "Plan and cost panes write "1 stories" and "1 features"" and #137
"Status line and board leave shipped stories out of "shipped today"".
Feature: F141 "Show when the factory is stuck", in milestone M3. bureau42 ran
at `049e19a`, then `ad982b0`, then `8f3c939`.

| Item | Bar | Measured | Result |
| --- | --- | --- | --- |
| Bugs | two real bugs of bureau42, from issue to merged | #134 merged by #138, #137 by #140 | met |
| Touches | zero per bug without a protected path; one with | no protected path in either; #134 had 2, #137 had 0 | missed |
| Time | at most 60 min per bug, issue to merged | #134 103 min (35 min from the end of the hold), #137 31 min | missed |
| Deploy | one answer; healthy within 5 min; no step lost | two deploys, one answer each; 2.5 min and 0.8 min from the answer; no step ran | met |
| Rollback | the old build back within 5 min, no touch | about 2 min down, no touch | met |
| Isolation | from an agent container: no hook on the host, no login to the live database | login refused live; hook by automated tests only | met, in part by tests |
| Feature | one small feature accepted; T1 and T2 the only touches, one more with a protected path | F141 is running | `OPEN` |
| Demo project | one seeded bug still fixed after the last deploy | not run yet | `OPEN` |

Two limits of the "met" rows:

- **Deploy:** no step was running during either deploy, so waiting for a
  running step and holding new ones were not put to the test by them. A later
  deploy waited for a step, and showed a fault (see "Later deploys").
- **Isolation:** tried from a running agent container (`b42-run-161`): three
  known old passwords and no password were refused, and its environment holds no
  login for the live database. The git-hook attack was not run live.

## Log

| Time | What |
| --- | --- |
| 10:50:47 | `049e19a` rolled out by script; the old password is refused from a container |
| 10:51:14 | Issue #134 filed; its run is held by the plan-window guard |
| 11:07:04 | Inbox 36: deploy `ad982b0` (#135) |
| 11:09:09 | Approved |
| 11:11:37 | Deploy done, no migration |
| 12:00 | The hold of #134 ends (window reset) |
| 12:03:12 | Reproduce of #134 starts |
| 12:13:18 | Inbox 37, permission; allowed at 12:14:20 |
| 12:16:36 | Inbox 38, permission; allowed at 12:16:50 |
| 12:19:24 | #136 merged (Rust image), then the image is switched |
| 12:19:37 | Issue #137 filed |
| 12:34:34 | #134 merged by the daemon (#138, `28e630f`) |
| 12:50:11 | #137 merged by the daemon (#140, `8f3c939`) |
| 12:56:01 | Inbox 40: deploy `8f3c939` |
| 16:41:20 | Approved, 3 h 45 min later |
| 16:42:10 | Deploy done, no migration |
| 16:42:36 | Rollback test: `dc45e45`, which cannot start, is switched in |
| 16:44:40 | No heartbeat within 120 s; rolled back to `8f3c939` |
| 16:46:40 | Issue #141 (F141) filed |
| 16:54:23 | Inbox 42: the intent of F141 |
| 16:55:04 | Sent back: the owner extends the scope |

**Deploy 2 waited 3 h 45 min for an answer because the Claude session's watcher
was broken** (`--workflow ci` is ambiguous), so the owner was not told. The
fault was not in bureau42: Inbox 40 was open the whole time.

## The two bugs

| Bug | Steps | pu | CI runs | Permission requests |
| --- | --- | --- | --- | --- |
| #134 | Reproduce 246 s, Fix 338 s | 0.793 | 4 | 2 |
| #137 | Reproduce 267 s, Fix 243 s | 0.867 | not counted | 0 |

Both red proofs failed only on the added tests, by test name. Neither pull
request touched a protected path.

## Rollback

`dc45e45` was switched in on purpose, with the owner's OK. The last heartbeat
before it was at 16:42:34, the first after it at 16:44:38. The hold was lifted
and Inbox 41 (exception) was raised. The daemon's last errors are in the deploy
log; it was read before the restart emptied `daemon.log`. The owner's herdr
configuration had the same checksum before and after.

## Further bugs and fixes by hand

Added up to 2026-12-27. None of these is one of the two bugs of the bar, and
the table above does not rate them. Times are issue to merged.

| Bug | PR | Time | Owner or Claude in the Inbox | By hand |
| --- | --- | --- | --- | --- |
| #143, a step stalls other bugs | #144 | 22 min | 0 touches | no |
| #154, `gh` and `git` without limit | #167 | 10 h 53 min | Inbox 87 | no |
| #155, a dropped story blocks | #163 | 10 h 40 min | Inbox 83 | no |
| #158, inbox pane does not follow | #165 | 10 h 23 min | Inbox 85 | follow-up |
| #159, usage limit seen as timeout | #166 | 10 h 20 min | 80, 86, 94, 96 | merges |
| #168, background tests cut off | #169 | 40 min | none logged | no |

- #143 met both bars that #134 missed (0.95 pu).
- #154, #155, #158 and #159 touch protected paths and waited overnight for the
  owner's approval. All four miss 60 min.
- #158: bureau42's queue merged #165. A flaw (a note opened by `send back`
  lost a leading "n") was fixed by hand in #170. ASSUMPTION: the run notes
  also call #158 merged by hand; the queue's record does not show that.
- #159: `main` was merged into the branch by hand, one test was added and the
  migration was renumbered twice (0040, 0042, 0043). Inbox 94 and 96 asked
  again after such updates. bureau42's queue then merged #166.
- **#145 (the guard acts on an estimate) is not counted as bureau42's own
  work.** bureau42's fix failed CI three times, because old tests assert the
  estimate and a Fix step may not change tests. On the owner's word it was
  finished by hand and merged as #162 (2026-12-27, 06:48:55 UTC).
- **#146, a fix by hand:** `ci` skipped commits of `main` that change only
  docs, so F141.1 stopped with "no base test report", and a red `main` went
  unseen. `ci` now runs on every commit of `main`.

## Later deploys

The deploy of `6bee8c6` (2026-12-27, migrations 0040, 0041 and 0043) waited
8.5 min for a running step (run 230) and switched in about 4 s. Then the new
daemon ran the same Build again (run 231). Cause, confirmed in the code: the
deploy waits for running steps and merging queue entries, not for the lane's
work after a step. ASSUMPTION: the push of run 230 finished as an orphan
process. No bug was filed for it at the time of writing.

## Feature

`OPEN`. So far: the first intent took about 6 min (Shape, Check, Shape, Check)
and was sent back once (Inbox 42), because the owner added the daemon pane and
Inbox messages to the scope. That answer is a touch besides T1 and T2; the
change of scope is the owner's, not a defect of the intent. The five step runs
up to 16:57:32 used 2.483 pu.

Since then, up to 2026-12-27:

- The guard's false hold also held F141 from 18:56 to 19:29 (267 % estimated,
  10 % real).
- F141.1 stopped on the red `main` fixed in #146; F141.2 and F141.3 stopped on
  it too. Claude answered `retry` under the owner's rule.
- **F141.2 test fix, by hand:** two tests compared lines of two time zones. On
  the owner's yes (Inbox 65) Claude pushed the fix to the story branch. It
  counts as a manual intervention.

- Accepted at: `OPEN`
- Touches: `OPEN`
- Protected paths: `OPEN`
- Plan usage, idea to accepted: `OPEN`

## Demo project

`OPEN`. A seeded bug of the demo project is still to be fixed after the last
deploy.

- Bug: `OPEN`
- Deployed build at that time: `OPEN`
- Time and touches: `OPEN`

## What the run did not show

- **Restore of the database after a migration at rollback.** Neither deploy of
  the run migrated. It is covered by automated tests and by a rehearsal in the
  test container on 2026-12-27, run by script and not by `b42 deploy`.
- **The git-hook attack on the host** (SYS-61): automated tests only.
- The supervisor restarting a crashed daemon: none of the sources reports a
  crash.
- A pull request on a protected path waiting for the owner (SYS-62) was not
  part of the two bugs; the further bugs above showed it.
- Stubs and the acceptance crate with a real agent, until F141 is built
  (`OPEN`).

## Observations

- `daemon.log` is emptied when the daemon restarts, so the log of a failed build
  could be lost.
- CI on `main` failed once after #136: a test waited a fixed 1 s. The product
  was not at fault; fixed in #139.
- #138 was opened about 6 min after CI of the fix ended. The cause was not
  looked up later: one task per repository runs the agent steps, so #134
  waited for the step of #137. Filed as #143, a third real bug.
- A step that ended its turn while its tests ran in the background was taken
  as finished (#168).
- Runs that hit Claude's usage limit were reported as `timeout` (#159). #166
  does not cover an agent that stops politely at the limit (run 193).
- Work built in parallel takes the same migration number; git sees no
  conflict (#173, open).
- The build cannot strip debug info (`rust-objcopy` does not find `libLLVM`); it
  warns and the build works.
