# Reproduce #426: 'refresh failed' stays after a good refresh

## State

- Reproduced. Added `crates/b42-board/tests/bug426.rs` with two tests, one
  for the board pane (`App`) and one for the inbox pane (`PausedInbox`,
  which hands `set_data` and `set_error` on to `InboxPane`). No database.
- Both fail on the last assert: after a failed and then a good refresh the
  message is still `refresh failed: pool timed out ...`.
- Both also check that the message of a key survives a good refresh. That
  part passes today and guards against a fix that clears every message.
- The issue names the PRs pane too, but the code disagrees:
  `PrsApp::set_data` (`prs.rs`) already sets `message = None`. The cost, DB,
  feature and roadmap panes (and `plan-selected`, which uses the roadmap's
  state) do the same. So no failing test was written for them.
- Ran `cargo nextest run -p b42-board -p b42 -p b42-acceptance --profile ci`
  after `cargo build --workspace`: 652 passed, 2 failed (the new ones).
  Without the build, acceptance tests fail or time out for lack of `b42d`.
- `CARGO_HOME` (`/home/claude/.cargo`) was not writable, so the cargo
  commands ran with `CARGO_HOME=/tmp/cargo-home`.
- The product code is unchanged.

## Assumptions

- ASSUMPTION: the fix takes the message away in the pane's `set_data`. The
  tests call only `set_error` and `set_data`; a fix that does it elsewhere
  (say, in `event_loop`) would not turn them green.
- ASSUMPTION: a pane may tell a refresh failure by the `refresh failed`
  prefix that `event_loop` writes, or by remembering what `set_error` stored.
  The tests allow both.

## Owner answers

none

## Next

- Fix `App` (`model.rs`) and `InboxPane` (`inbox.rs`).
- "The text says when it failed" has no test: the time format is not fixed
  and `event_loop` is private. The fix step has to add and check it.
- Seen while reading, not tested: the panes that already clear `message` on
  a good refresh clear every message, not only `refresh failed`. The roadmap
  pane stores other messages there (e.g. `selection not read`), which the
  issue's "leaves other messages alone" would cover.
