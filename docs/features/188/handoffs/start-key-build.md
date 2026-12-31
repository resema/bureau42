# Build start-key of #188: handoff

## State

- `s` on a selected bug puts it first, in both panes of the Plan tab
  (`PlanApp::key`). On a feature it does nothing.
- `PlanWriter::start_bug` in `b42/src/main.rs` calls `first::choose`, the
  function behind `b42 bug start`.
- A refusal shows as the planning keys' refusals do.
- `Writer::start_bug` has a default body that refuses, so writers without it
  still compile. No `todo!()` is left.
- The hint of `plan-selected` reads `j/k h/l select · s start first · …`
  while a bug is selected. With a feature selected it is unchanged.
- Tests of `b42-board`, `b42` and `b42-acceptance`: 537 run. In the first full
  run 13 tests of `f141` and `f149` failed or timed out; `f149` reported that
  `b42d` was not built. After `cargo build --workspace`, `f141`, `f149` and
  `f188` passed (22 of 22). The other 524 had passed in the first run.
- `cargo clippy` with `-D warnings` on the three crates and
  `cargo fmt --all --check` are clean.

## Assumptions

- ASSUMPTION: the hint names `s` only while a bug is selected, as the key does
  nothing on a feature. This also leaves the hint of the approved drawing
  (SYS-89) as it is.
- ASSUMPTION: after `s` the pane says nothing of its own; the reloaded mark
  shows the choice. It does not print what the command prints about a wait,
  which the board shows.
- ASSUMPTION: no test drives the real `PlanWriter`; it is checked by the
  compiler and by reading only.

## Owner answers

none

## Next

- The demo panes (no writer) answer `s` on a bug with
  `demo data: nothing is written`, though the demo data lists no bug today.
