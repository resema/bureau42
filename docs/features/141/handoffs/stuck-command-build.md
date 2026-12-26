# Handoff: Build of stuck-command #141

## State

- Built `look` and `command` in `crates/b42/src/stuck.rs`, the `b42 stuck`
  subcommand in `main.rs`, and `refs::of_queue_entry` in
  `crates/b42-store/src/refs.rs`. No `todo!()` is left. `lib.rs` needed no
  change.
- `b42-postgres && cargo nextest run --workspace --profile ci`, run on this
  retry: 964 tests, 964 passed, 1 skipped. All 23 tests of `tests/stuck.rs`
  pass. Clippy (`--workspace --all-targets -D warnings`) and
  `cargo fmt --check` are clean.
- This retry changed no code, only this handoff: the code was already on the
  branch.
- An earlier handoff reported two `sys70` tests as wrong (they compared lines
  from two time zones). Commit `Test 141/stuck-command: compare the lines in
  one time zone` fixed them, and both pass.

## Assumptions

- ASSUMPTION: `deploy_excuses` is true only while the daemon is silent and the
  hold is at most 60 minutes old. With a fresh heartbeat it is false, so the
  observer can close a daemon item during a deploy.
- ASSUMPTION: the lines read `daemon: no heartbeat yet`,
  `daemon: no heartbeat since …`, `<ref>: <kind> item unanswered since …`,
  `<ref>: <step> step running since …` and
  `<ref>: <state> in the merge queue, unchanged since …`.
- ASSUMPTION: a queue entry that nothing holds is named `<repo> PR <n>`. A bug,
  feature, story or acceptance holds an entry by repository and `pr_number`,
  looked up in that order.
- ASSUMPTION: a step run that belongs to nothing is named `run <id>`.
- ASSUMPTION: only `line` loses control characters; `reference` stays as stored.
- ASSUMPTION: the reason after `cannot read the database:` has its control
  characters replaced by spaces. It relies on `sqlx` not repeating the password
  in its errors.
- ASSUMPTION: after 10 seconds a `security` process that has not answered is
  left behind; `b42` exits without waiting for it or killing it
  (`keychain.rs` is outside the story paths).

## Owner answers

- The owner's note on the Test step's retry, as its handoff records it: the
  earlier failure was a wrong test on `main` (#146).
- The Test commit's message says the two `sys70` tests were changed on the
  owner's word (Inbox 65). Nothing else was used.

## Next

- The observer can call `b42::stuck::look` on a fresh connection; the limits
  are public constants in `stuck.rs`.
- The rejection given to this retry was only "The Build step produced no
  commit."
