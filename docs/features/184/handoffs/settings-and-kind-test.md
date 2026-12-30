# Handoff: Test settings-and-kind #184

## State

- New `crates/b42-store/tests/allowed_hosts.rs`: 12 tests of
  `settings::allowed_hosts()` (no file, no entry, exact names, a changed file,
  each kind of refused entry, an invalid or unreadable file, and `[agent]` with
  `allowed_hosts` and `usage_limit_percent` in one file).
- Two tests added at the `f184_` names in `crates/b42-store/tests/schema.rs`:
  a `refused` item can be inserted; the other kinds stay and `bogus` is
  refused. No existing line changed.
- Stub in `crates/b42-store/src/settings.rs`:
  `pub fn allowed_hosts() -> Result<Vec<String>>` with `todo!()`.
- Run of `cargo nextest run -p b42-store`: the 14 new tests fail, the 55 others
  pass. The other crates' tests were not run.
- No migration is written.
- No acceptance test: every scenario of the feature's demo needs step
  containers, which later stories wire up.

## Assumptions

- ASSUMPTION: the read is `b42_store::settings::allowed_hosts()`, returning
  `anyhow::Result<Vec<String>>`. The order of the names is not asserted.
- ASSUMPTION: like `usage_limit`, it reads the file set by `enable_file`, and
  its error names that file, for a refused entry too.
- ASSUMPTION: one refused entry makes the whole read an error, also when other
  entries are valid.
- ASSUMPTION: a valid host name has labels of 1 to 63 letters, digits and
  inner hyphens, and at most 253 characters in all. So `_`, spaces and empty
  labels are refused.
- ASSUMPTION: a file that exists but cannot be read is an error.
- ASSUMPTION: not tested, so Build may choose: a trailing dot, upper case,
  non-ASCII names, single-label names, repeated names, and whether a bad
  `usage_limit_percent` makes `allowed_hosts()` fail.

## Owner answers

none

## Next

- Implement `allowed_hosts()`. `Settings` needs the fields `allowed_hosts` and
  `agent` (any table is enough); it keeps refusing unknown keys.
- Add `crates/b42-store/migrations/0045_refused.sql`: replace the constraint
  `inbox_items_kind_check` as `0039_stuck.sql` does, with `refused` added. The
  file name must match `*refused*.sql`.
- Migrations and `settings.rs` may be or become protected (`ask`) paths.
