# Handoff: story record of feature #234, Test step

## State

- Added failing tests for the story:
  - `crates/b42-store/tests/pause.rs` (12 tests).
  - `crates/b42/tests/pause_cli.rs` (5 tests).
- Changed `sys12_migrations_create_all_tables` in
  `crates/b42-store/tests/schema.rs`: it now expects the table `pauses`.
- Added stubs, all bodies `todo!()`:
  - `crates/b42-store/src/pause.rs` (`Pause`, `current`, `pause`, `resume`).
  - `crates/b42-store/src/lib.rs` (`pub mod pause;`).
- Ran `cargo nextest run --workspace --profile ci --no-fail-fast`: 1349
  tests, 1331 passed, 4 skipped, 18 failed. The 18 are the new tests and the
  changed one. Clippy was not run.
- The acceptance demo's scenarios need later stories (runs, queue, screens,
  deploy), so none is tested here.

## Assumptions

- ASSUMPTION: the interface is as in the stub. `Pause` has `since` (the shown
  time, a `String`), `by`, `via`, `note`, and the methods `reason` and `text`.
- ASSUMPTION: `pause` returns the open `Pause`; `resume` returns the pause it
  ended; `via` is the string `cli` or `board`.
- ASSUMPTION: the columns are those of arc42 05 "Data of a pause", and `id`
  has a default.
- ASSUMPTION: in a second `pause`, a note that is empty once cleaned counts
  as not given, so the old note stays.
- ASSUMPTION: control characters are removed, not replaced by a space (a line
  break inside a note joins the words around it).
- ASSUMPTION: `b42 resume` while not paused prints words containing
  `not paused` (any case), on stdout or stderr.
- ASSUMPTION: the login name is that of `id -un`. The tests set `USER` and
  `LOGNAME` to it, so reading either or the password database passes.
  `getlogin()` may not, as it needs a terminal session.
- ASSUMPTION: the output of `b42 pause` and of a successful `b42 resume` is
  free; no test reads it.

## Owner answers

none

## Next

- Add the migration as `crates/b42-store/migrations/0051_pause.sql` or
  similar (the next free number; the name must contain `pause`).
- A unique index must allow one row with `resumed_at` null.
- `pause` and `resume` both take `hold::lock` first; a test checks that both
  wait while another transaction holds it.
- The shown time uses `heartbeat::local_zone()` or an equal reading of `TZ`;
  one test reruns itself in a child process with `TZ=Asia/Tokyo`.
- The `unknown` fallback for a missing login name cannot be forced by a test;
  build it as the spec says.
