# Bug #455: fix handoff

## State

- A step that has committed when its time limit hits now gets a tenth of the
  limit more (2 minutes of 1200 s), once. This applies to both deadline
  branches in `crates/b42-runner/src/runner.rs`, interactive and headless.
- To see whether the step has committed, the runner pauses the container,
  reads `HEAD` through `Trusted::of`, and unpauses it. If any of this fails,
  the run times out as before.
- `crates/b42-runner/src/runtime.rs` has new `pause` and `unpause` methods
  (`docker pause` and `docker unpause` for `DockerCli`).
- The runner and runtime code is that of ddc0aad, applied by hand. Its
  playbook changes are left out. Its README line is kept in a shorter wording.
- `b42-runner`: 123 tests run, 123 passed, 1 skipped. This includes
  `bug455_a_committed_step_gets_to_finish_its_handoff` and one temporary test,
  which is not committed.
- The temporary test ran the interactive branch: a committed run that ended in
  the grace succeeded; a committed run that overran it and a run without a
  commit both ended as `timeout`.
- `b42`, `b42-agents`, `b42-wire`, `b42d`, `b42-acceptance`: 622 tests.
- Clippy for these six crates with `-D warnings` and
  `cargo fmt --all --check` are clean.
- `docker pause` and `docker unpause` were not run against a real container.
  The tests use fakes, which take the default methods.

## Assumptions

- ASSUMPTION: a tenth of the limit is enough to finish a handoff.
- ASSUMPTION: the README line counts as part of the change, not as one of the
  playbook changes the answer leaves out.

## Owner answers

- From the issue: "owner, 2027-01-02, relayed by Claude: restart bug #221".
- Inbox item 733: "Claude on the owner's behalf: separate issue. #455 covers
  only the grace for a step that has committed by the limit: reuse ddc0aad's
  runner code for both deadline branches (interactive and headless), leave its
  playbook changes out. Runs that have not committed by the limit are #459
  (measure first)."

## Next

- `runtime.rs` is a protected path, so review it as one.
- No committed test covers the interactive branch.
- The grace helps only runs that had committed by the limit. How many of the
  11 timeouts had is not known. The others are #459.
- The time budget check from the issue's "Shift left" is not written.
- In this container `CARGO_HOME` (`/home/claude/.cargo`) is not writable, so
  cargo could not fetch crates. The runs above used
  `CARGO_HOME=/tmp/cargo-home`.
