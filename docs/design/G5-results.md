# G5 results: bureau42 builds itself (B7 and B9, 2026-12-26)

The live run of G5 against the demo bar of
[the G5 design](G5-bureau42-builds-itself.md) section 3. **Draft: two rows are
`OPEN`.** As it stands, G5's demo bar is **not met**: the touch bar and the time
bar are missed, both on bug #134. It is one run, on bureau42's own repository.

Times are UTC; pu is the plan usage unit of the earlier results. The bar's
numbers are an `ASSUMPTION` of the design and were not measured before.

## What to know before reading the table

- **Bug #134 was held by the plan-window guard** (88 %, limit 85 %). Its time
  is given from the issue and from the window's release; the bar says "issue to
  merged", so the first number counts.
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
| Time | at most 60 min per bug, issue to merged | #134 103 min (35 min from the window's release), #137 31 min | missed |
| Deploy | one answer; healthy within 5 min; no step lost | two deploys, one answer each; 2.5 min and 0.8 min from the answer; no step ran | met |
| Rollback | the old build back within 5 min, no touch | about 2 min down, no touch | met |
| Isolation | from an agent container: no hook on the host, no login to the live database | login refused live; hook by automated tests only | met, in part by tests |
| Feature | one small feature accepted; T1 and T2 the only touches, one more with a protected path | F141 is running | `OPEN` |
| Demo project | one seeded bug still fixed after the last deploy | not run yet | `OPEN` |

Two limits of the "met" rows:

- **Deploy:** no step was running during either deploy, so waiting for a
  running step and holding new ones were not put to the test live.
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
| 12:00 | The plan window resets |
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

## Feature

`OPEN`. So far: the first intent took about 6 min (Shape, Check, Shape, Check)
and was sent back once (Inbox 42), because the owner added the daemon pane and
Inbox messages to the scope. That answer is a touch besides T1 and T2; the
change of scope is the owner's, not a defect of the intent. The five step runs
up to 16:57:32 used 2.483 pu.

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

- **Restore of the database after a migration at rollback.** No deploy migrated;
  this is covered by automated tests only.
- **The git-hook attack on the host** (SYS-61): automated tests only.
- A deploy while a step runs.
- The supervisor restarting a crashed daemon: none of the sources reports a
  crash.
- A pull request on a protected path waiting for the owner (SYS-62).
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
- The build cannot strip debug info (`rust-objcopy` does not find `libLLVM`); it
  warns and the build works.
