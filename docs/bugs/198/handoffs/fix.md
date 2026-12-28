# Fix #198: blocked, the cleanup to fix is in test files

## State

- **#198 is not fixed.** No code changed, in this attempt or the one before.
  Only this handoff changed, although the commit subject starts with "Fix".
- The step said not to change any test file. The leaking cleanup is all in
  `crates/*/tests/`, which `bureau42.toml` names as the test paths:
  - `supervise.rs`: `Pane::drop` kills only `b42 supervise`.
  - `observer_supervise.rs`: `Pane::drop` sends SIGTERM, then SIGKILL, to
    `b42 supervise` only.
  - `deploy.rs`: `World` has no `Drop`, and its fake `b42 up` starts the
    daemon with `nohup`.
- Run again in this attempt, `-p b42`, filter `test(bug198)`:
  - The `supervise` and `observer_supervise` tests failed, each with a fake
    `b42d` still running.
  - The deploy test passed in that run. With `--stress-count 20` it failed 20
    times out of 20. One green run of it proves nothing.
- The full test command was not run.
- Why product code is no way out:
  - Deploy test: the only product value dropped with the world that could take
    a `Drop` for this is `deploy::Settings`. `b42 deploy` uses it too, so a
    `Drop` that kills processes under the home could stop the live daemon.
  - `supervise` tests: `b42d` would have to die when `b42 supervise` is killed
    with SIGKILL. Linux can do that (`PR_SET_PDEATHSIG`, not tried), macOS,
    where the leftover was seen, cannot in that way. It changes production
    behaviour on a protected path (`crates/b42/src/supervise*`).

## Assumptions

- ASSUMPTION: "without changing any test file" covers everything under
  `crates/*/tests/`, including `common/mod.rs` and the helpers inside the test
  files.
- ASSUMPTION: the owner does not want production behaviour changed only to
  make a test cleanup pass.
- ASSUMPTION: the deploy test's occasional pass is a race: the temporary folder
  is removed before the daemon's shell has opened its script. Not checked.

## Owner answers

none

## Next

- **Running this step again with the same rule will end the same way.**
- Owner: allow this fix to change the cleanup code in `supervise.rs`,
  `observer_supervise.rs` and `deploy.rs`. The three `bug198_*` tests and
  `common::assert_none_left` can stay as they are.
- Suggested change (not tried):
  - Both `Pane::drop`: list the descendants of the child by parent pid before
    killing it, then kill them too.
  - `deploy.rs`: add `Drop for World` that kills `common::under(home)`. It
    runs before the temporary folder is removed.
  - Guard the two bare `Child` values in `supervise.rs`.
  - For Expected 2, call `common::assert_none_left` from each cleanup, but
    not while the test is already panicking.
- `Drop` does not run when a test process is killed. The "shift left" check
  after a local run would cover that case. `scripts/**` and `.config/**` are
  protected paths.
- If the owner wants `b42d` to die with its supervisor in production too,
  that is a separate decision (ADR-0023).
