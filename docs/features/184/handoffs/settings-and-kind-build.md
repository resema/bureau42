# Handoff: Build settings-and-kind #184

## State

- `b42_store::settings::allowed_hosts()` is written. It reads the settings file
  at each call; no file or no entry gives an empty list. A refused entry, an
  invalid file or an unreadable file is an error that names the file.
- `Settings` accepts `allowed_hosts` and an `[agent]` table, and still refuses
  other unknown keys. It does not check what is inside `[agent]`.
- New migration `0045_refused.sql` adds the inbox kind `refused` and keeps the
  others.
- `b42-postgres` and `cargo nextest run --workspace --profile ci`: 1161 passed,
  1 skipped. Afterwards one line of `settings.rs` was joined for `cargo fmt`.
- `cargo clippy -p b42-store --all-targets -- -D warnings` and
  `cargo fmt --all --check` are clean.
- The test and clippy results above are from the earlier attempt, which ran
  past 1200 s. The retry did not build or test again. It read the code against
  the spec, found no `todo!()` or `unimplemented!()` in `b42-store/src`, ran
  `cargo fmt --all --check` (clean) and changed only this handoff.

## Assumptions

- ASSUMPTION: names are returned as written. Upper case is accepted and not
  lowered; repeated names stay.
- ASSUMPTION: single-label names such as `localhost` are accepted.
- ASSUMPTION: a trailing dot and non-ASCII names are refused; such a domain is
  written in its `xn--` form.
- ASSUMPTION: a name whose last label is a number, decimal or `0x` hex, is
  refused as a spelling of an IPv4 address (`127.1`, `0x7f000001`).
- ASSUMPTION: a `usage_limit_percent` out of range does not make
  `allowed_hosts()` fail, and a refused host does not make `usage_limit()` fail.
  A wrong TOML type or an unknown key fails both.

## Owner answers

- Owner's note on the retry: build and test only the touched crates; if the
  work is already committed, do not rebuild, check it and commit only a handoff
  update.

## Next

- Whoever matches a requested host against the list should ignore case, since
  the names are not lowered.
- Like `usage_limit()`, the read gives the default (empty) in a program that did
  not call `settings::enable`.
