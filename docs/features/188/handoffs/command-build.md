# Build command of #188: handoff

## State

- `b42 bug start <issue> [--repo]` is in `crates/b42/src/main.rs`. It calls
  `first::choose`, prints `bug <repo>#<issue> is first`, then asks
  `first::waits_for` and prints `it waits: <wait>`, or
  `it starts on the daemon's next pass`.
- A refusal is the error of `choose`: `b42: <why>` on stderr, exit 1.
- The window size is read before the choice, so a bad `B42_PLAN_WINDOW_PU`
  changes nothing.
- `b42-postgres`, then `cargo nextest run --workspace --profile ci`: 1285
  passed, 3 skipped, the 8 tests of `bug_start.rs` among them.
  `cargo clippy -p b42 --all-targets -- -D warnings` is clean.
- No test was changed.
- The CI output given to this step holds Postgres log lines and runner
  cleanup; I saw no failing test or build error named in it. I acted on the
  list of failing tests.

## Assumptions

- ASSUMPTION: the words `it waits:` before the wait are free to choose.
- ASSUMPTION: `--repo` takes the repository's name only, as `first::choose`
  matches it. `b42 feature` also accepts `owner/name`; this command does not.
- ASSUMPTION: if `waits_for` fails after the choice is recorded, this is not a
  refusal: the choice stays, `is first` is already printed, and the command
  exits non-zero with the error.
- ASSUMPTION: the command does not check that the daemon runs.

## Owner answers

none

## Next

- The command records the choice and reports on it. By the first-rule
  handoff, nothing else called `first` before this story. Until the runner and
  daemon use it, `next pass` is a promise the daemon does not yet keep, and the
  choice does not reorder runs. Check this is in place before the feature is
  released.
- The README is outside this story's paths and was not updated.
