# Resolve #198: `main` is merged, one import conflict, tests pass

## State

- Merged `origin/main` (`583dc41`) into `bug/198` with a merge commit.
- One file was in conflict: `crates/b42/tests/deploy.rs`, only in the
  imports. Both sides are kept: `mod common;` from the fix and `abandon` in
  the `b42::deploy` import from `main`.
- No other line was edited by hand. The other files merged without conflict.
- `cargo nextest run --workspace --profile ci` after `b42-postgres`: 1325
  run, 1325 passed, 4 skipped. The three `bug198_*` tests are among the
  passed.
- `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo fmt --all --check` are clean.
- A `ps` listing after the run showed no `b42d` or `b42 supervise` process.
- There is no `docker` here: the container tests in `deploy.rs` return early,
  so their PASS proves nothing about a real deploy.

## Assumptions

- ASSUMPTION: the 4 skipped tests are ones marked to be skipped, not ones the
  merge broke. Their names were not checked.
- ASSUMPTION: the assumptions in `fix.md` and `reproduce.md` still hold after
  the merge. They were not checked again.

## Owner answers

none

## Next

- `fix.md` says the conflict is not resolved. That is now out of date.
- `fix.md` asks to rebase. This step used a merge, as instructed.
- Still open from `fix.md`: the fix puts test cleanup in product code
  (`Drop for Settings` in `crates/b42/src/deploy.rs`). Its QUESTION whether
  to move it into the tests has no owner answer.
- Also still open: not every test cleanup checks for leftovers (Expected 2),
  and the "shift left" check after a local run is not built.
