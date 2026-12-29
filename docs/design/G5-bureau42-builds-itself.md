# G5 design: bureau42 builds itself

Status: decided, 2026-12-26. The owner answered Q1 A, Q2 A, Q4 A and Q6 A, and
with Q6 allowed one backup and restart of the live database while nothing runs.
Q3, Q5 and Q7 are technical and can be changed later: the recommendation (A) is
taken (`ASSUMPTION`), for the owner to veto.
Goal G5 of the
[proposal](../proposals/2026-12-22-bureau42-next.md) (Part 6): "only now point
bureau42-next at its own repo". It builds on
[G4](G4-a-goal-is-reached-and-closes-itself.md) and its
[results](G4-results.md). Statements about the code were read at `5ebff32`.

**The demo:** you file two real bugs of bureau42 as GitHub issues. bureau42
reproduces, fixes and merges them in its own repository. One Inbox item asks
you to deploy; you say yes, and the new build runs. Then a build that cannot
start is deployed on purpose, and bureau42 returns to the old one by itself.
Last, one small feature goes from idea to accepted.

## Settled before this design

| What | By |
| --- | --- |
| All code work on bureau42 moves into its own container steps | G4.Q13 A |
| v2 is not its own first customer: "never features on its own rail" while it is being built | Proposal 4.1 (8); G5 ends that, bugs first (Q1) |
| No script or agent merges on its own until the owner approves a merge policy | AGENTS.md; Q2 |
| A bug merges on its CI proof "for the demo project only until the owner widens it per repository" | ADR-0002; Q2 |
| The daemon stays in a pane; launchd waits until G5 | ADR-0008; Q4 |
| G0 to G5 can become real milestones when bureau42 hosts itself | ADR-0020 |
| Codex is postponed | Owner, 2026-12-26 |

## What stands in the way today

Works for any repository already: `b42 repo add`, the scheduler, the merge
queue, the usage guard, milestones, the panes. ID blocks start after the highest
number on `main`, so SYS and ADR numbers do not collide.

| What | State today |
| --- | --- |
| CI | Runs on pull requests only: no run on a pushed branch, none on most merges to `main`, no `junit` artifact. The lanes wait for all three |
| Finding tests | An added test is a `def test_` line in a `.py` file; the JUnit names are matched as Python modules |
| Red proof | A Rust test that calls something new does not compile, so no test is reported as failed |
| Test paths | `tests/**` and `tests/acceptance/<n>/`; Cargo does not build a `tests/` folder at the root of a workspace |
| Agent image | No Rust, no Postgres; `cargo` is not on the list of allowed tools |
| Merge policy | A document, not code: a registered repository merges without the owner |
| Deploy | A script in `/tmp`. No rollback, and it replaces the binaries before it checks for running steps |
| Daemon | Nothing restarts it after a crash |

Two isolation gaps were confirmed by a harmless probe on 2026-12-26:

- **Git on the host.** The daemon runs `git push` in a folder the agent could
  write, `.git` included. A hook placed there runs as you. A fix is in work,
  apart from this design.
- **The live database.** A container reaches port 5442 of the host. The
  password is in the repository, and the port is published on all interfaces.

## 1. What you decide

The **bold** option was recommended and is taken.

### Q1 - What may bureau42 build in its own repository?

| Option | Means |
| --- | --- |
| **A. Bugs first, one small feature at the end** | Bug tests mostly call code that exists, so the red proof works soonest. The feature lane follows when Q3 is built. Claude Code sessions build G5 itself and stay for emergencies |
| B. Bugs only | Smaller. G4.Q13 A (all code work) is then not reached in G5 |
| C. Everything at once | The hardest proof problem blocks the first result |

### Q2 - What merges without you?

A merge does not change what runs: only a deploy does (Q4).

| Option | Means |
| --- | --- |
| **A. The CI proof merges, except on protected paths; those ask you** | Protected: CI, `bureau42.toml`, `AGENTS.md`, `.claude/`, playbooks, the agent image, `compose.yaml`, `scripts/`, migrations, the merge queue and the proof rules. A pull request that touches one waits as an Inbox item (approve, send back, drop). New key `ask` in `bureau42.toml`, next to `never` |
| B. Every merge asks you | Safest; one touch per bug and story |
| C. The proof merges everything | A step could loosen the rules that judge it |

### Q3 - What is a red proof in Rust?

| Option | Means |
| --- | --- |
| **A. Compare the test reports; stubs allowed for new code** | An added test is a name in the report of the commit that is not in the report of its base: no parsing of source, any language with JUnit (`cargo nextest`). For a new function the Test step may add an empty stub (`todo!()`), listed in its handoff, so that the test compiles and fails by name. The daemon rejects any other change outside the test paths |
| B. A failed compile counts as red | Simple, but a typing error proves the same as a missing feature |
| C. Parse Rust source, as is done for Python | A second parser to maintain; macros and inline tests escape it |

### Q4 - How does a new build go live?

| Option | Means |
| --- | --- |
| **A. One Inbox item per deploy; backup, health check and rollback are automatic** | `b42 deploy` waits until no step runs and holds new ones, keeps the old binary, dumps the database, switches, and waits for a healthy heartbeat. Without one in 2 minutes (`ASSUMPTION`) it puts back the old binary and, if a migration ran, the dump. It runs outside the daemon |
| B. Deploy by itself after every green `main` | No touch; a bad build that starts well is found late |
| C. By hand, as today | You need a Claude Code session for each deploy |

### Q5 - What keeps the daemon alive?

| Option | Means |
| --- | --- |
| **A. A small supervisor in the daemon's pane** | Restarts b42d after a crash, with a growing pause; after 3 crashes in 10 minutes (`ASSUMPTION`) it stops and shows why. The log stays visible |
| B. launchd | Also starts after a reboot, without herdr. The runs' panes need herdr anyway, so it brings little until they do not |
| C. Nothing, as today | A crash in the night is found in the morning |

### Q6 - How is the live database closed to the agents?

| Option | Means |
| --- | --- |
| **A. A random password in the Keychain, the port on this Mac only** | The daemon and `b42` read it as they read the Claude token. Needs one planned restart of the live database, after a backup. Tests in a container use their own Postgres inside it |
| B. The port on this Mac only | A container on this Mac still reaches it, with the known password |
| C. A network without the host | Docker Desktop has no simple switch for it, and the agents need the internet |

### Q7 - What may CI cost?

A bug needs about four CI runs (red, fix, pull request, `main`) at 3 to 4
minutes each.

| Option | Means |
| --- | --- |
| **A. Run on the lanes' branches and on `main`; reuse a result for the same commit** | About 12 to 16 minutes per bug. No run on a pull request when its commit was tested as a push. Docs-only changes still skip |
| B. As the demo: every push and every pull request | Simplest; each head is tested twice |
| C. A runner on your Mac | Free, but runs the code on the host |

## 2. Choices I made - for you to veto

- **Two stories at a time** (`story_cap = 2`). Measured on 2026-12-26 in a
  container with a run's limits (4 CPUs, 6 GiB): fetch 9 s, a cold build of all
  tests 76 s, again after a change in `b42-store` 27 s, at most 2.4 GiB. Docker
  has 7.7 GiB on this Mac. The tests themselves were not run there.
- **No build cache shared between runs**: a cold build is short enough, and a
  shared cache is a way from one run into another.
- **A second image** for Rust, named in `bureau42.toml`; the demo keeps its own.
- **Tests that prove something live in `crates/*/tests/`.** Inline tests stay
  allowed but are never the proof.
- **Acceptance tests** get their own crate `crates/b42-acceptance`, one file per
  feature. The folder becomes a key of `bureau42.toml`.
- **The demo project stays registered** and is the check after each deploy.
- **G5 becomes a milestone in Postgres** (`b42 milestone new`), with its two
  bugs' follow-up feature in it.
- **The daemon's own settings** (`[agent]`) are read only from `$B42_CONFIG`,
  or from `~/.config/bureau42/config.toml` when it is unset (#189), so that the
  `bureau42.toml` of this repository does not configure every repository.

## 3. The demo bar

`ASSUMPTION`: every number is mine and not measured.

| Item | Bar |
| --- | --- |
| Bugs | two real bugs of bureau42, from issue to merged |
| Touches | zero per bug without a protected path; one with |
| Time | at most 60 minutes per bug, issue to merged |
| Deploy | one answer; the new build healthy within 5 minutes; no step lost |
| Rollback | a build that cannot start is replaced by the old one within 5 minutes, with no touch |
| Isolation | from an agent container: no hook runs on the host, no login to the live database |
| Feature | one small feature accepted, with T1 and T2 as the only touches, one more if it has a protected path |
| Demo project | one seeded bug is still fixed there after the last deploy |

Plan usage is measured and gets no bar until a second number exists.

## 4. Build plan

Small pull requests, each with its own test.

| PR | Contents | After |
| --- | --- | --- |
| G5.B1 | Isolation: database password and port (Q6), a probe test from a container | - |
| G5.B2 | `b42 deploy` with backup, health check, rollback; the supervisor (Q4, Q5) | - |
| G5.B3 | CI: triggers, `cargo nextest`, `junit` artifact (Q7) | - |
| G5.B4 | Test adapter: added tests by comparing reports; the demo moves to it too (Q3) | - |
| G5.B5 | Protected paths: `ask` and its Inbox item (Q2); `bureau42.toml` for this repository | - |
| G5.B6 | Rust image with Postgres; allowed tools per repository | - |
| G5.B7 | Register bureau42; live run, part 1: two bugs, deploy, rollback | B1 to B6 |
| G5.B8 | Feature lane in Rust: stubs, acceptance crate, line length in the playbooks | B4 |
| G5.B9 | Live run, part 2: one feature; results and requirements | B7, B8 |

B1 to B6 can run in parallel. Claude Code sessions build B1 to B8.

## 5. Risks

| Risk | Handling |
| --- | --- |
| bureau42 merges a change that weakens its own checks | Protected paths (Q2); the running build changes only by a deploy you approve |
| A bad build stops the thing that would fix it | Rollback runs outside the daemon (Q4) |
| Restoring the dump loses what happened after the switch | New steps stay on hold until the build is healthy, so nothing was written but the heartbeat |
| A migration works on an empty database and fails on the live one | `b42 deploy` tries it first on a restored copy of the dump |
| A bug fix is green and still wrong | As in ADR-0002: seen after the merge, and before a deploy |
| Builds are slow or run out of memory | Measured: 85 s cold and 2.4 GiB, with two at a time |
| Hand-written pull requests take a SYS or ADR number that bureau42 reserved | New documents by hand stop when B7 is done |

## 6. Out of scope

- Codex, and choosing the agent by results.
- Repositories other than bureau42 and the demo.
- Deploy without your answer; launchd; a cloud host.
- More than two stories of bureau42 at once.
