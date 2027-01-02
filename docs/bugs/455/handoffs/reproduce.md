# Bug #455: reproduce handoff

## State

- One new test fails on the current code:
  `bug455_a_committed_step_gets_to_finish_its_handoff` in
  `crates/b42-runner/tests/bug455.rs`. A fake agent commits at 2 s of a 6 s
  step limit and adds its handoff at 6.1 s. The run ends `failed` / `timeout`;
  it should end `succeeded` with the handoff in the result.
- No product code is changed.
- It is the runner test of `bug/221` (d4f3be2) with wider margins: the commit
  there came 50 ms before the limit, which a loaded host can miss.
- The prompt test of `bug/221` was not ported. The playbooks on `main` already
  name the per-crate commands, as `-p <crate>` in place of `--workspace`. The
  old test only looks for the literal text `cargo nextest run -p`.
- The fix at ddc0aad was not merged into `main`. A trial merge
  (`git merge-tree`) shows no conflict in `runner.rs` or `runtime.rs`, and
  conflicts in five playbooks: `accept`, `build`, `fix`, `reproduce` and
  `resolve`. Its code was not built or tested on `main`.
- `-p b42-runner`: 122 tests run, 121 passed, only the new one failed, 1
  skipped.
- `-p b42 -p b42-agents -p b42-wire -p b42d -p b42-acceptance`: 622 passed.
- Clippy for `b42-runner` with `-D warnings` and `cargo fmt --all --check` are
  clean.

## Assumptions

- ASSUMPTION: a step that has committed should be allowed to finish its
  handoff past the limit, as the test of #221 asked.
- ASSUMPTION: a grace of at least 100 ms in a 6 s limit (20 s in 1200 s) is
  what the fix gives. The fix of #221 gave a tenth of the limit.
- ASSUMPTION: a headless run is enough to show the bug.

## Owner answers

- From the issue: "owner, 2027-01-02, relayed by Claude: restart bug #221".

Inbox item 733:

```text
Question:
The grace does not help a run that has not committed by the limit. Should #455 also cover those (a longer limit, fewer runs at once, or measured step durations first), or should that be a separate issue?

Answer:
Claude on the owner's behalf: separate issue. #455 covers only the grace for a step that has committed by the limit: reuse ddc0aad's runner code for both deadline branches (interactive and headless), leave its playbook changes out. Runs that have not committed by the limit are #459 (measure first).
```

## Next

- The 11 timeouts were not examined: `step_runs` and the transcripts were not
  read. It is not known how many of those runs had committed. A grace helps
  only those that had.
- `run_step` has two deadline branches in `runner.rs`, interactive and
  headless. Fix both; the test covers only the headless one.
- Reuse the code of ddc0aad for the grace. Leave its playbook changes out:
  `main` has its own wording now. `runtime.rs` is a protected path.
- `sys8_wall_timeout_kills_the_container_and_fails` must keep passing.
- The time budget check from the issue's "Shift left" is not written. A test
  that times real commands depends on the host and its load.
- QUESTION: The grace does not help a run that has not committed by the limit.
  Should #455 also cover those (a longer limit, fewer runs at once, or
  measured step durations first), or should that be a separate issue?
