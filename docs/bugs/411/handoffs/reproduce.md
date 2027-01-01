# Bug #411: reproduce handoff

## State

- Added one failing test, `crates/b42-herdr/tests/bug411.rs`:
  `bug411_the_herdr_server_gets_no_variable_that_turns_color_off`.
- It sets `NO_COLOR=1`, `FORCE_COLOR=0` and `CLICOLOR=0`, calls
  `instance::up` (what `b42 up` calls) with a fake herdr, and reads the
  environment that `herdr server` got.
- Today it fails: the server got all three variables.
- The bug is not fixed. No product code changed.
- `Herdr::command` in `crates/b42-herdr/src/lib.rs` removes only the
  `HERDR_*` variables, and the server inherits everything else.
- The test does not run a real herdr, so it does not check the colors of the
  plan and board panes or `ps eww`.
- `CARGO_HOME` (`/home/claude/.cargo`) was not accessible in the agent's
  environment; the tests ran with `CARGO_HOME=/tmp/cargo-home`.

## Assumptions

- ASSUMPTION: the deploy was started from an agent shell that sets
  `NO_COLOR` (taken from the bug report, not checked).
- ASSUMPTION: "the other variables an agent shell sets to turn color off"
  are `FORCE_COLOR=0` and `CLICOLOR=0`. The report names only `NO_COLOR`.
- ASSUMPTION: `TERM` needs no change, since the report says it stayed
  `xterm-256color`.
- ASSUMPTION: the environment of `herdr server` is enough to test, because
  the panes inherit it.

## Owner answers

none

## Next

- The fix must keep the three variables out of the environment of
  `herdr server`. `up`, deploy and rollback all start it through `b42 up`.
- A server that already runs keeps its environment; it needs `b42 down` and
  `b42 up` once.
- The test checks only values that turn color off. It does not say what
  happens to `FORCE_COLOR=1`.
