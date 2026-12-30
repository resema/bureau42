# Bug #204: fix

## State

- `DEFAULT_WINDOW_PU` in `crates/b42-store/src/usage.rs` is 35 pu (was 2.5).
  `B42_PLAN_WINDOW_PU` still replaces it. The window is not measured at run
  time.
- The story lane and the Accept lane log the error text of a held run, so the
  line carries the guard's reason and numbers
  (`crates/b42-feature/src/sched.rs`).
- ADR-0013 has an amendment of 2026-12-28 for the new default.
- Runs in flight still count.
- The full test command passed (1149 passed, 1 skipped). `cargo fmt --check`
  and clippy with `-D warnings` are clean.
- Checked again on 2026-12-28, after the report "The fix step produced no
  commit": the fix was already on the branch (`36435c7`). The full test
  command (1149 passed, 1 skipped, about 11 minutes), `fmt` and clippy passed
  again. No code or test changed in this second pass.
- NOT RESOLVED: the merge queue ended "Failed: conflict with main". This
  checkout is a shallow clone of `bug/204` with no `main` ref, and
  `git fetch origin main` failed (no GitHub credentials). The conflicting
  files are unknown and the branch was not rebased or merged.
- Checked after that report (2026-12-29) on `c9fc0f7`: the full test command
  passed (1149 passed, 1 skipped), both #204 tests included. `fmt` and clippy
  were not run again. Only this handoff changed.
- Expected behaviour 2 has no rule of its own. A larger window makes each
  reservation about 14 times smaller, so a large step is held much closer to
  the limit than before. Near the limit, smaller steps of other lanes can
  still start while a larger one waits.

## Assumptions

- ASSUMPTION: the window holds 35 pu. It rests on one interval (2026-12-27,
  12.22 pu of runs, reading 4 % to 38 %). Other sessions were in the rise too,
  so the real window is likely larger, which errs on the careful side.
- ASSUMPTION: a fixed default with the existing setting is enough; the issue
  allows "measured ... or a setting".
- ASSUMPTION: no host sets `B42_PLAN_WINDOW_PU` to the old figure. A host
  that does keeps the bug until the setting is changed. Not checked.
- ASSUMPTION: a rule against starvation is a scheduling policy for the owner
  to decide, so none was added.

## Owner answers

- Owner, 2026-12-25 (from the issue and the module doc of `usage.rs`):
  counting runs in flight is intended.

## Next

- First: rebase `bug/204` on the current `main` where `main` can be fetched,
  resolve the conflicts and run the full test command again. Until then the
  merge will fail the same way.
- Owner: decide whether expected behaviour 2 needs a rule, for example
  keeping room for the longest waiting step. It would hold back other lanes.
- Check `B42_PLAN_WINDOW_PU` on the daemon's host.
- Not done: the "shift left" check that compares reservations with the next
  readings. Measuring the window from the readings could be part of it.
