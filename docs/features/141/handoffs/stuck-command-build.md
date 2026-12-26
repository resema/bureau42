# Handoff: Build of stuck-command #141

## State

- Built `look` and `command` in `crates/b42/src/stuck.rs`, the `b42 stuck`
  subcommand in `main.rs`, and `refs::of_queue_entry` in
  `crates/b42-store/src/refs.rs`. No `todo!()` is left. `lib.rs` needed no
  change.
- `cargo nextest run --workspace --profile ci`: 964 tests, 962 passed, 2
  failed, 1 skipped. Clippy (`-D warnings`) and `cargo fmt --check` are clean.
- The retry after the CI failure ran the same commands with the same result.
  No code changed: only this handoff did.
- The two failures are `sys70_daemon_items_steps_and_entries_each_oldest_first`
  and `sys70_each_thing_is_one_line_without_control_characters`. **I think
  these two tests are wrong**, and they will stay red in CI as it is set up.
- Cause: both compare the lines of `look`, called inside the test process, with
  the lines of the built `b42`. Only the binary gets `TZ=Asia/Kathmandu`
  (`tests/stuck.rs`, `command()`). The spec says times are in the host's zone,
  so the two processes print different times (UTC and +05:45 here).
- `env TZ=Asia/Kathmandu cargo nextest run -p b42 --test stuck --profile ci`:
  all 23 pass. So the zone of the test process is the only difference.
- I did not bend the code to the tests: the library would have to guess the
  zone that the test gives only to the binary. The fix belongs in the tests.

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
  earlier failure was a wrong test on `main` (#146). Nothing else was used.

## Next

- Reviewer: decide on the two `sys70` tests above; the story cannot be green
  in CI until they (or the CI's `TZ`) change.
- Suggested fix (not run): in those two tests only (`tests/stuck.rs`, lines
  699 and 715), run the binary in the test process's zone, with
  `.env("TZ", b42_store::heartbeat::local_zone())` on `command()`, in place
  of `e.stuck()`. The other tests keep `Asia/Kathmandu`.
- The observer can call `b42::stuck::look` on a fresh connection; the limits
  are public constants in `stuck.rs`.
- The CI output given to this step showed only Postgres server logs and named
  no failing test.
