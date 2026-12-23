# G1 results: a bug fixes itself (S7, 2026-12-23)

The end-to-end demo of G1. It ran on the real demo repo
`resema/bureau42-demo`, with the real daemon in bureau42's own herdr instance
and real agent runs (Sonnet 5.5, effort medium). Each seed ran after
`b42 demo reset`. No human input was needed after `b42 demo seed`.

## The three seeded bugs

| Seed | Issue to merge | Agent time | Tokens | Plan usage |
| --- | --- | --- | --- | --- |
| 1, rounding of exact halves | 3.5 min | 19 s | 141k | 0.069 pu |
| 2, fixed discount loses a cent | 3 min | 21 s | 129k | 0.078 pu |
| 3, odd VAT rates rounded | 3 min | 24 s | 142k | 0.072 pu |

Each bug went through every state with no retry and no exception:

1. `recorded`
2. `reproducing`
3. `red`
4. `fixing`
5. `queued`
6. `done`

Checked on GitHub for each bug:

- The red commit adds only a test, and CI failed on exactly that test.
- The fix touches no test, and CI passed.
- The PR was merged through the queue, and CI on `main` is green.
- The issue was closed with a link to the merge commit.

What the fixes look like:

- Seeds 1 and 3 were fixed with the exact reverse of the seeded change.
- Seed 2 was fixed with equivalent logic, written differently.
- Most of each bug's time is CI and the lane's 30-second polling, not the agent.

## Fresh or continued session for the fix step

Seed 2's fix step ran twice on the same input:

- **Fresh:** the lane's own run, in a new session.
- **Continued:** the reproduce step's session, resumed with the same prompt and
  context pack. It ran by hand on copies of the run folders; the product has no
  resume.

| | Fresh | Continued |
| --- | --- | --- |
| Tokens | 60.7k | 46.4k (−23%) |
| Turns / tool calls | 3 / 2 | 2 / 1 |
| API time | 5.4 s | 14.3 s |
| Result | correct, 19 tests pass | correct, 19 tests pass |

One sample. The saving is about 0.01 pu per bug.

Continuing the session does not weaken the red proof: the test is committed
and proved red before the fix step starts, and the fix may not touch tests.

Decision: G1 keeps fresh sessions. Session reuse would need the runner to
keep and resume session folders, which is not worth 0.01 pu on a small repo.
Measure again on a larger repo (ASSUMPTION: the saving grows with the code
the fix step has to read again).

## Problems found by the real run

All are fixed and merged.

| Problem | Fix |
| --- | --- |
| The panes inherit herdr's `XDG_CONFIG_HOME`, so `gh` found no login | The server gets `GH_CONFIG_DIR` (bureau42 #11) |
| oh-my-zsh's update question swallowed the daemon command | The instance's panes run a non-login `/bin/sh` (#11) |
| After a herdr restart, `b42 up` saw the pane label and started nothing | It checks the pane's foreground program (#11) |
| The demo's CI did not run on `bug/**` pushes, so the lane waited forever | The demo workflow runs on `bug/**` too; `baseline` moved to it, from `5710a7d` (bureau42-demo #9) |
| `b42 demo reset` looked the repo up by name, not `owner/name`, and cleared nothing | It looks the repo up by `github` and also clears the lane's exceptions (#12) |

## Open

Nothing.

## Closed after G1

- **Toast and `prefix+i` on screen:** the owner saw the Inbox and `prefix+i`.
  The toast showed once its tab was not the active one: herdr hides a toast
  while its own tab is active (toast test 3, 2026-12-23). How "needs you"
  reaches the owner is Q1 of the UI design (PR #14).
- **The lane waited forever when no CI run appeared:** it now raises an
  exception after `ci_timeout` (default 30 minutes, `ci_timeout_minutes` in
  `bureau42.toml`), PR #17. The wait on `main` CI after the merge got the
  same timeout in PR #20; waiting in line in the merge queue has none, by
  design.
- **Intake used a bug id on every pass:** fixed, PR #15.
- **Three small `gh` helpers** became one, the `b42-gh` crate, PR #16.
