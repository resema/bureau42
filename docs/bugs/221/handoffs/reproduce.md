# Bug #221: reproduce handoff

## State

Two tests show the bug. Both fail on the current code. No product code is
changed.

- `crates/b42-runner/tests/bug221.rs`,
  `bug221_a_committed_step_gets_to_finish_its_handoff`: a fake runtime commits
  just before the step limit and adds the handoff to that commit just after it.
  The run ends `failed` / `timeout`; it should end `succeeded` with the handoff
  in the result. The issue's 1190 s and 1210 s are scaled to 5.95 s and 6.05 s
  around a 6 s limit.
- `crates/b42-bug/tests/bug221.rs`,
  `bug221_build_fix_and_reproduce_prompts_name_the_per_crate_commands`: the
  `prompt` section of `playbooks/build.md`, `fix.md` and `reproduce.md` does
  not contain `cargo nextest run -p `.

`cargo fmt --all --check` and clippy (both touched crates, tests, `-D
warnings`) are clean. Only the two new tests were run, not the whole suite.

## Assumptions

- ASSUMPTION: the per-crate command is written `cargo nextest run -p <crate>`;
  the test looks for `cargo nextest run -p ` and nothing else.
- ASSUMPTION: of the two options in Expected item 2, the test follows "How to
  show it": the run goes on past the limit. A fix that stops the container at
  the limit and only counts the commit does not pass, as the handoff would be
  missing.
- ASSUMPTION: a grace period of at least 50 ms in a 6 s limit (10 s in 1200 s)
  is what the fix gives; the length is not decided in the issue.
- ASSUMPTION: a headless run is enough to show the bug. The interactive loop in
  `crates/b42-runner/src/runner.rs` has its own deadline branch.

## Owner answers

none

## Next

- Fix both deadline branches in `run_step` (headless and interactive). Only the
  headless one is covered by a test.
- `sys8_wall_timeout_kills_the_container_and_fails` must keep passing: a run
  with no commit still times out.
- The playbooks are built into the binary and also run against other target
  repositories, some not in Rust. The fix has to word the per-crate command so
  it does not mislead there.
- Not tested: Expected item 3 (the limit or the number of runs takes host load
  into account). The issue names no behaviour to check and its causes are not
  measured.
- Not tested: the part of Expected item 1 about the step prompt footer
  (`PROMPT_FOOTER` in `crates/b42-runner/src/spec.rs`). "How to show it" asks
  for the playbooks only.
