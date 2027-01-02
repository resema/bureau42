# Handoff: Reproduce of #460

## State

- Added `crates/b42/tests/bug460.rs` with two tests that run the built
  binary against a `TestSchema` holding one `stuck` item answered `ok`:
  - `bug460_auto_replay_replays_the_span_and_prints_the_report`: expects
    exit 0 and `stuck, counted and not run: 1`.
  - `bug460_auto_replay_exits_with_1_when_the_bar_is_missed`: with
    `--bar 90`, expects exit 1 and `same or safer: 0.0%`.
- Both fail now with `unrecognized subcommand 'replay'` (exit 2).
- `cargo nextest run -p b42 --profile ci`: 316 tests, 314 passed, only
  these 2 failed. It ran with `CARGO_HOME` in `/tmp`, because the default
  registry was not writable.
- Nothing else is changed. The bug is not fixed.

## Assumptions

- ASSUMPTION: the command and its flags are those of the spec of story
  `replay` in `docs/features/179/stories.toml`.
- ASSUMPTION: a replay whose span holds only `stuck` items answered `ok`
  needs neither Docker, the Keychain nor GitHub, as it runs no agent. The
  fix must not ask for them before a run needs them.
- ASSUMPTION: Inbox 664 and 732, as the bug text reports them, allow the
  change of `crates/b42/Cargo.toml` and `Cargo.lock`. I did not read these
  items. The feature handoff shows a yes from "Claude on the owner's
  behalf", which is not the owner's own word.

## Owner answers

none

## Next

- Fix: add `b42-wire` (workspace) to `crates/b42/Cargo.toml`, add `Replay`
  to `AutoCommand` in `crates/b42/src/auto.rs`, build
  `DecidingRun::from_env`, `LiveGitHub` and `ReleasedBuild` as `b42d` does,
  call `b42_wire::auto::replay`, print `render()` and return `exit_code()`.
- `Cargo.toml` and `Cargo.lock` are protected paths, so the merge waits for
  the owner. `Cargo.lock` should change only by the new `b42-wire` line.
- The tests do not cover `--item`, `--critical` or an item that needs an
  agent run. The library tests of the replay are in
  `crates/b42-auto/tests/replay.rs` and `crates/b42-wire/tests/replay.rs`.
- The shift-left ideas in the bug text (Cut checks the commands of the
  acceptance demo, an Inbox answer with new paths is refused at once) are
  not part of this step.
