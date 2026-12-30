# Handoff: Test 179/switch

## State

- Tests are in `crates/b42-auto/tests/switch.rs`, all with the prefix `f179_`:
  - `switching_on_for_a_time_shows_on_since_end_and_period`
  - `switching_on_without_a_time_is_refused`
  - `switching_off_ends_auto_mode_for_everyone`
  - `auto_mode_ends_by_itself_when_the_time_runs_out`
  - `switching_on_while_on_keeps_the_period_and_moves_the_end`
  - `switching_on_after_off_or_the_end_starts_a_new_period`
  - `is_it_on_goes_by_the_databases_clock`
  - `the_crate_declares_the_modules_of_the_later_stories`
  - `the_crates_that_use_auto_mode_depend_on_it_without_a_cycle`
  - `a_change_to_the_auto_crate_is_a_protected_path`
- Stubs and the new manifest:
  - `crates/b42-auto/Cargo.toml`
  - `crates/b42-auto/src/lib.rs`
  - `crates/b42-auto/src/switch.rs`
- `cargo nextest run -p b42-auto --profile ci`: all 10 fail. Seven stop at
  `todo!()`; three at the missing module, dependency and `ask` entry.
- The 7 behaviour tests were also run against a throwaway implementation in a
  copy outside the repository: all passed, and clippy was clean. That copy is
  deleted and none of it is committed.
- `cargo fmt --all --check` is clean. The `repo_policy` and `bug268` tests of
  `b42-bug` were run too. The rest of the workspace was not run.
- Clippy on the stubs reports their unused arguments.
- `Cargo.lock` is not committed; the Build step updates it.
- The previous attempt's CI failed because `crates/b42-auto/` had no
  `Cargo.toml`. It has one now.
- No scenario of the feature's acceptance demo passes through this story
  alone, so there is no test for one.

## Assumptions

- ASSUMPTION: the Test step may give a new crate no dependencies, so the tests
  use `std` only. They cannot use `b42_testdb::TestSchema`; they make their own
  private schema with `psql` and apply the migrations of `b42-store`.
- ASSUMPTION: `psql` is on the path wherever the tests run. It is in this
  image; CI's `ubuntu-latest` was not checked.
- ASSUMPTION: for the same reason the tests drive a blocking handle,
  `b42_auto::switch::Switch`, with `open(url)`, `on(Option<Duration>)`, `off()`,
  `is_on()` and `state()`.
- ASSUMPTION: "refused without one" is `on(None)` returning an error.
- ASSUMPTION: `state()` is `None` before the first switching on. What it returns
  after off or after the end is not tested.
- ASSUMPTION: switching on while on sets the end to now plus the new time, also
  when that is sooner, and keeps `on_since`.
- ASSUMPTION: switching on after off or after the end begins a period with a
  higher number and a new `on_since`.
- ASSUMPTION: "the database's clock" is `now()`, `clock_timestamp()`,
  `statement_timestamp()` or `transaction_timestamp()`.

## Owner answers

none

## Next

- QUESTION: The tests need a blocking `Switch` handle in the public API of
  `b42-auto`, because a new crate's Test step cannot add dev-dependencies. Is
  it fine to keep it, or should a later change replace it and these tests?
- Implement the handle over the async functions that the other crates use, so
  that the tests prove those. It owns a tokio runtime; `open` does not need to
  migrate.
- Do not use `current_timestamp` or the machine's clock: the clock test shadows
  the four functions above in its own schema, two days ahead.
- Read and write the times in the database; `State` holds `SystemTime`, and
  `sqlx` here has no time feature. `extract(epoch from ...)::float8` works.
- `lib.rs` must declare `switch`, `classify`, `rules`, `decide`, `review` and
  `undo`, each as `mod x;` or `pub mod x;`.
- The dependency test reads the `[dependencies]` table of each manifest. Write
  `b42-auto.workspace = true` there, and add `b42-auto` to
  `[workspace.dependencies]`.
