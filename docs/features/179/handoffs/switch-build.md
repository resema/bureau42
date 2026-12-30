# Handoff: Build 179/switch

## State

- `crates/b42-auto/src/switch.rs` has async `on`, `off`, `is_on` and `state`
  over any `sqlx` executor, and the blocking `Switch` handle the tests drive.
- `lib.rs` declares the six modules. `classify`, `rules`, `decide`, `review`
  and `undo` hold only a title comment.
- The eight crates of the spec depend on `b42-auto`; `b42-feature` now has
  `b42-inbox` as a normal dependency (`b42-bug` had it already).
- `crates/b42-auto/**` is in `ask` in `bureau42.toml`.
- `cargo nextest run --profile ci` for `b42-auto`, `b42`, `b42-acceptance`,
  `b42-board`, `b42-bug`, `b42-feature`, `b42-queue`, `b42-wire` and `b42d`:
  1035 passed, none skipped. `cargo fmt --all` was run after it.
- `cargo clippy --workspace --all-targets -- -D warnings` finishes. Cargo warns
  of dependencies not used yet: `async-trait`, `b42-inbox` and `globset` in
  `b42-auto`, `b42-auto` in `b42-bug` and `b42-acceptance`. Later stories are
  meant to use them.

## Assumptions

- ASSUMPTION: a time of zero is refused like a missing one.
- ASSUMPTION: the clock is `statement_timestamp()`, so that a check late in a
  long transaction does not use the time the transaction began.
- ASSUMPTION: `off` changes nothing when auto mode is not on. A period that ran
  out therefore keeps `switched_off_at` empty and can be told from one that was
  switched off.
- ASSUMPTION: `state` returns the last period also after off or the end; only
  `is_on` says whether it holds.
- ASSUMPTION: a new period leaves `list_opened_at` as it was.
- ASSUMPTION: what later stories need is `anyhow`, `async-trait`, `globset`,
  `serde`, `serde_json`, `sha2`, `sqlx`, `tokio`, `toml`, `b42-store` and
  `b42-inbox`, plus `b42-testdb`, `tempfile` and `tokio` for tests. `sha2` is
  for the diff fingerprint; it is not in `[workspace.dependencies]`, and other
  crates name it the same way.

## Owner answers

none

## Next

- Inside a transaction, ask `b42_auto::switch::is_on(&mut *tx)`; do not write
  the rule again.
- `Switch` builds its own runtime, so async code uses the functions instead.
- `is_on` takes no row lock. A pass that must not answer after a concurrent
  `off` has to lock the `auto_mode` row in its transaction first.
- A later story that does not use one of the unused dependencies can leave it;
  the last one to land may remove what nobody took.
