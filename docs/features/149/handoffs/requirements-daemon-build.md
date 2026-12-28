# Handoff: Build 149/requirements-daemon

## State

- `FeatureLoop::requirements_pass` in `crates/b42-wire/src/features.rs` runs
  `b42_feature::requirements::pass` for every row of `repos`, one at a time.
  A repository's error is logged and the next one still runs. No stub is left.
- `crates/b42d/src/main.rs` calls it from its own arm of the `select!`, every
  30 s (`REQUIREMENTS_EVERY`).
- `b42-postgres && cargo nextest run --workspace --profile ci`: 1150 passed,
  1 skipped. `cargo fmt --all --check` and clippy on `b42-wire` and `b42d`
  with `-D warnings` were clean.
- The CI output given to this step is mostly a Postgres log and, as searched,
  names no failing test.
- No test covers the call from `b42d` or its interval.

## Assumptions

- ASSUMPTION: the pass runs every 30 s, as the spec says.
- ASSUMPTION: repositories are handled one after another, so a slow one delays
  the requirements of those after it, but no other loop of the daemon.
- ASSUMPTION: the pass does not take the feature lane's lock. `b42d` is one
  per `B42_HOME`, and the pass is not expected to run elsewhere.
- ASSUMPTION: a failure to list the repositories is returned, and `b42d` logs
  it and tries again on the next round.

## Owner answers

none

## Next

- A failing repository is logged again every 30 s until it recovers.
- The log line names the repository by its `id`, like the other loops.
