# Bug #411: fix handoff

## State

- `Herdr::command` in `crates/b42-herdr/src/lib.rs` no longer passes on what
  turns color off: `NO_COLOR` (any value), `FORCE_COLOR=0` or `false`, and
  `CLICOLOR=0`. Other values of the last two stay.
- This covers every herdr command built by that handle, including the server
  that `b42 up` starts and the attach command.
- No test file changed.
- Tests of `b42-herdr` and the crates that depend on it: 1872 passed, 3
  skipped, among them
  `bug411_the_herdr_server_gets_no_variable_that_turns_color_off`.
- `cargo fmt --check` and clippy on `b42-herdr` are clean.
- `NO_COLOR=1 b42 up` was not run with a real herdr, so the colors of the
  plan and board panes and `ps eww` are not checked.
- The tests ran with `CARGO_HOME=/tmp/cargo-home`, because the default one was
  not writable.

## Assumptions

- ASSUMPTION: the deploy was started from an agent shell that sets `NO_COLOR`
  (from the bug report, not checked).
- ASSUMPTION: "the other variables an agent shell sets to turn color off" are
  `FORCE_COLOR=0` or `false` and `CLICOLOR=0`.
- ASSUMPTION: `TERM` needs no change, since the report says it stayed
  `xterm-256color`. An agent shell that sets `TERM=dumb` is not handled.
- ASSUMPTION: dropping these also for someone who set them on purpose is
  wanted, since the report expects colors whoever starts `b42 up`.

## Owner answers

none

## Next

- A herdr server that already runs keeps its environment. One started with
  these variables needs `b42 down` and `b42 up` once.
- To check by hand: run `b42 down`, then `NO_COLOR=1 b42 up`; the plan and
  board panes should show colors, and `ps eww` of `herdr server` no
  `NO_COLOR`.
