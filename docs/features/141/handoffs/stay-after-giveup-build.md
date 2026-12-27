# Handoff: story `stay-after-giveup` of F141, Build step

## State

- `crates/b42/src/supervise.rs`: after the third crash in 10 minutes it says why
  as before, waits for SIGTERM, SIGINT or SIGHUP, and returns exit code 1. The
  module comment says so too. Every other ending is unchanged.
- No test file was changed.
- `cargo nextest run --workspace --profile ci`: 945 passed, 1 skipped.
  `cargo fmt --all --check` and `cargo clippy -p b42 --all-targets` are clean.

## Assumptions

- ASSUMPTION: the give-up message stays word for word, also its advice
  `b42 down` and `b42 up`.
- ASSUMPTION: `b42 down` ends a `b42 supervise` that gave up, through the SIGHUP
  its pane gets when the herdr server stops. Read in the code, not run against
  herdr.

## Owner answers

- Owner's note: the earlier timeout was Claude's usage limit, so nothing was
  built; build the story from the spec.

## Next

- After a give-up `b42 up` alone does not start the daemon again, because
  `panes::is_daemon` matches the waiting `b42 supervise`. `b42 down`, then
  `b42 up` does, as the message says.
- The story that starts the observer can run it beside the wait in the give-up
  branch of `command`.
