# Fix handoff: bug #426

## State

- The Board and Inbox panes now drop a `refresh failed` message on the next
  good refresh (`model.rs` and `inbox.rs`, in `set_data`). Other messages,
  such as the result of a key, stay.
- The message now says when it failed:
  `refresh failed at 16:25: <error>` (`tui.rs`). The time is read with
  `libc::localtime_r`, not from the database, which may be out of reach.
  `b42-board` gained the `libc` dependency (already a workspace dependency).
- The PRs pane needed no fix: `PrsApp::set_data` already clears its message,
  although #426 names it among the broken ones.
- Two unit tests added inside `tui.rs`: the failure text and clock shape, and
  the PRs pane dropping the message. No existing test was changed.
- Both `bug426` tests pass. `b42-board` and `b42` tests passed. In that run
  19 `b42-acceptance` tests failed or timed out; the panics read showed the
  `b42d` binary was missing. After `cargo build -p b42d`, all 54
  `b42-acceptance` tests passed.
- `cargo clippy -p b42-board --all-targets` and `cargo fmt --check` are clean.
- The shared Cargo cache was not writable, so the runs used
  `CARGO_HOME=/tmp/cargo-home`.

## Assumptions

- ASSUMPTION: `HH:MM` in the host time zone is enough for "when it failed";
  no date is shown.
- ASSUMPTION: while loads keep failing, the time shown is that of the latest
  failure, not of the first.
- ASSUMPTION: a message that starts with `refresh failed` is always the
  refresh loop's own.

## Owner answers

none

## Next

- CI runs the full test command on the commit.
- The PRs, cost, DB, plan and feature panes clear any message on a good
  refresh, not only a failed one. This change leaves that as it was.
