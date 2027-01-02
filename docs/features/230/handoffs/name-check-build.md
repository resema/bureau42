# Handoff: Build of story `name-check`, feature #230

## State

- No code changed. The check and its test are the Test step's file,
  `crates/b42-agents/tests/names.rs`, which is also the only story path. Build
  may not touch it, so the Build commits hold only this handoff.
- The failing test is still red:
  `the_lock_in_check_names_file_and_crate_and_passes_on_the_workspace`.
  It reports `crates/b42-auto/src/rules.rs:113` and `:114`, both
  `b42-agent-claude`, and nothing else. The CI failure given to this attempt
  shows the same two lines.
- The made-up trees and the contract test check come before that assertion in
  the same test, so they pass.
- Run again in this attempt:
  `cargo nextest run -p b42-agents --profile ci`: 19 passed, 1 failed (the
  one above). No crate changed, so no dependent crate was tested.
- `CARGO_HOME=/tmp/cargo-home` was needed, as the set cargo home is not
  writable.
- The fix from bug #480 is not in this branch: `rules.rs` still names the
  crate. This clone has no `main` ref, so whether #480 is merged is not known.

## Assumptions

- ASSUMPTION: once #480 writes both lines as `crates/b42-agent-*/...`, the
  test passes with no change in this story. A glob with `*` holds no adapter
  name, but this was not run against the changed file.
- ASSUMPTION: #480 adds no other adapter name to `rules.rs`, comments
  included, as the check reads comments too.

## Owner answers

Inbox item 757, the answer (line breaks added):

```text
Owner (relayed by Claude), 2027-01-02: 'Glob it in a bug PR'. This story does
NOT change rules.rs (an answer cannot add paths to a story). Bug #480 changes
rules.rs and bureau42.toml's ask to crates/b42-agent-*/src/launch.rs and
permission.rs; the owner approves that merge. Keep the spec and the test as
they are: the test stays red on rules.rs:113-114 until #480 is on main, then
it passes without a change here.
```

## Next

- CI job `rust` on this branch stays red until #480 is on `main` and this
  branch includes it. This is expected, per inbox item 757. Another Build
  attempt before then cannot turn it green.
- After that, rebase on `main` and run
  `cargo nextest run -p b42-agents --profile ci`. If the test still fails,
  the output names the file, line and crate.
