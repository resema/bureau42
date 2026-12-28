# Fix #198: blocked, the cleanup to fix is in test files

## State

- **#198 is not fixed.** No code changed. This commit holds only this handoff,
  although its subject starts with "Fix".
- The step said not to change any test file. The leaking cleanup is all in
  `crates/*/tests/`, which `bureau42.toml` names as the test paths:
  - `supervise.rs`: `Pane::drop` kills only `b42 supervise`.
  - `observer_supervise.rs`: `Pane::drop` sends SIGTERM, then SIGKILL, to
    `b42 supervise` only.
  - `deploy.rs`: `World` has no `Drop`, and its fake `b42 up` starts the
    daemon with `nohup`.
- Run here on the unchanged code, `-p b42`, filter `test(bug198)`:
  - The `supervise` and `observer_supervise` tests failed, each with a fake
    `b42d` still running.
  - The deploy test passed once in that run of three. Run alone 20 times with
    `--stress-count 20`, it failed 20 times.
  - So one green run of the deploy test does not prove a fix. Why it passed
    once is not known.
- The full test command was not run.
- Not done, on purpose:
  - A `Drop` in product code that kills processes under a home, to satisfy the
    deploy test. `deploy::Settings` is the only product value that the test
    drops with its world. It is used in production and can be cloned.
  - Making `b42d` die with its supervisor (Linux `PR_SET_PDEATHSIG`). It might
    turn the two `supervise` tests green on Linux (not tried). It does nothing
    on macOS, where the leftover was seen, and it changes how production
    behaves on a protected path (`crates/b42/src/supervise*`).

## Assumptions

- ASSUMPTION: "without changing any test file" covers everything under
  `crates/*/tests/`, including `common/mod.rs` and the helpers inside the test
  files.
- ASSUMPTION: the owner does not want production behaviour changed only to
  make a test cleanup pass.

## Owner answers

none

## Next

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
