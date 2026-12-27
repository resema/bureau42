# Handoff: Test of observer-timer #141

## State

- Added `crates/b42/tests/observer_supervise.rs` with 9 tests. It runs the
  built `b42 supervise` with a fake `b42d`, `herdr` and `security` and a private
  test schema. No stub was needed and no other file of code changed.
- `cargo nextest run -p b42 --test observer_supervise --profile ci`: 9 run, 9
  failed, each on a wait for something only an observer does (a pane line, a
  Keychain read, a pass in the database). The run took 271 s.
- After that run: `cargo fmt`, one unused assertion and one unused test field
  removed. `cargo clippy -p b42 --test observer_supervise -- -D warnings` and
  `cargo fmt --all --check` are clean. The tests were not run again.
- The full workspace run was not made (owner's note).
- The tests were not tried against a trial implementation.
- Six tests are the observer scenarios of the acceptance demo. The other three
  cover the spec: a slow Keychain read, `b42d` ending with success, and a closed
  pane. The five `b42 stuck` scenarios belong to the story of that command
  (`crates/b42/tests/stuck.rs`), so none was added here.

## Assumptions

- ASSUMPTION: the pane is the stdout or stderr of `b42 supervise`; the tests
  read both.
- ASSUMPTION: each observer line is one `write` call that holds the whole line
  and its newline. The lines of `observer::pass` are shown unchanged (a prefix
  is accepted).
- ASSUMPTION: `herdr` and `security` are found on `PATH`, as today.
- ASSUMPTION: "first pass after one minute" means no sign of life before 58 s,
  and "one a minute" means 55 to 75 s between two.
- ASSUMPTION: "at once" means within 5 s.
- ASSUMPTION: "the database cannot be read" may be shown by a look that fails
  (a renamed table) instead of a stopped server.

## Owner answers

- The note on the rejected attempt: commit the tests as soon as they are red for
  the right reason, before any full run.

## Next

- A Keychain read that hangs must not hold the exit. `main` returns normally on
  exit code 0, and the tokio runtime then waits for blocking threads, such as
  the one of `spawn_blocking` in `stuck::read`. `main.rs` and `stuck.rs` are
  outside the story paths, so solve it in `supervise.rs` or `observer.rs`.
- Printing with `println!` or `eprintln!` panics on a closed pane, and
  `writeln!` on the unbuffered stderr writes in pieces. Build the line with its
  newline first and write it once, ignoring the error.
- Keep one `Memory` across passes.
- The tests wait for real minutes. Run this file alone while building, and give
  the full run a long enough time limit.
