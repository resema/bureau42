# Bug #221: fix handoff

## State

- When the time limit hits, `run_step` pauses the container, checks the clone
  for a commit, and resumes it (`crates/b42-runner/src/runner.rs`). A run that
  has committed gets one extra tenth of the limit (2 minutes of 20). If it
  ends in that time it is not a timeout. This applies to headless and
  interactive runs.
- A run with no commit, or one still running after the grace, ends `timeout`
  as before.
- The clone is read through `Trusted` and only while the container is paused,
  so SYS-61 holds. If pause, read or resume fails, the run counts as not
  committed.
- `RunningContainer` has new `pause` and `unpause` methods; `DockerCli` uses
  `docker pause` and `docker unpause`.
- The `build`, `fix`, `reproduce`, `test`, `accept` and `resolve` playbooks now
  say to test only what the step touches, with `cargo nextest run -p <crate>`
  for Rust. `README.md` names the grace.
- Expected item 3 (limit or number of runs follows host load) is not done. The
  run review that flags steps above 80 % of the limit is not done either.
- `cargo nextest run -p b42-runner -p b42-bug -p b42-feature`: 489 passed.
  Clippy on these crates and `cargo fmt --check` are clean. The whole workspace
  suite was not run.
- Not tested: `docker pause` against a real container, and the grace in an
  interactive run.

## Assumptions

- ASSUMPTION: a grace of a tenth of the limit is enough to finish a handoff.
- ASSUMPTION: any commit after the base counts, a work-in-progress one too.
- ASSUMPTION: a committed run that outlasts the grace may still fail as
  `timeout`; the issue offers the grace as an alternative to counting the
  commit.
- ASSUMPTION: `docker kill` also ends a container that stayed paused because
  `docker unpause` failed.

## Owner answers

none

## Next

- The playbooks are built into the binary, so they take effect with the next
  deploy.
- The issue's causes are not measured. Step durations under load would be the
  input for item 3.
- QUESTION: Item 3 is open. Should a follow-up cap the number of runs at once,
  scale the time limit with the number of runs, or wait until step durations
  have been measured?
