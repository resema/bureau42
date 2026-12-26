# Fix #134: singular for a count of one

## State

The Plan pane (header, `no milestone` line, feature line) and the Cost
pane's "since reset" line now write `1 milestone`, `1 feature`, `1 story`
and `1 run`. Every other count, 0 included, keeps the plural. A new helper,
`counted` in `crates/b42-board/src/render.rs`, picks the noun. No test file
was changed.

`cargo nextest run --workspace --profile ci --no-fail-fast`: 937 tests run,
936 passed, 1 failed, 1 skipped. Both `bug134_*` tests are among the passed.
`cargo clippy --workspace --all-targets -- -D warnings` and
`cargo fmt --all --check` are clean.

The failure is `b42-store::rotate sys67_rotation_replaces_the_password`, at
`rotate.rs:95`, which the reproduce step saw before any product code change.
The local test database's `pg_hba.conf` uses `trust` for local and loopback
connections, so it does not check passwords. Because of this failure, the
test command does not pass in full here.

## Assumptions

- ASSUMPTION: `trust` authentication is the cause of the `rotate` failure.
  The setting was read; the test was not rerun with password checks on.
- ASSUMPTION: the bug covers the Plan and Cost panes only. Other messages
  with a count were left as they are.

## Owner answers

none

## Next

- Other texts may still write a plural for one, for example `cut into {}
  stories` in `crates/b42-feature/src/cut.rs` and `{n} runs busy` in
  `crates/b42d/src/feed.rs`. These were found by search, not tested. They
  would need their own issue if the owner wants them changed.
- The CI log given with this step shows database server messages and names
  no failing test.
