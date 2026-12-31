# Handoff: fix #358

## State

- Fixed. `Rehearsal::folder` in `crates/b42/src/rehearsal.rs` now writes an
  empty `<home>/rehearsal/config.toml`, and `B42_CONFIG` names it. It replaces
  the name `no-config.toml`, which was never written.
- The list of the rehearsal folder and of its environment in
  `docs/arc42/05-building-blocks.md` says the same.
- `cargo nextest run -p b42 --profile ci --no-fail-fast`: 262 tests, 262
  passed, among them `a_build_whose_daemon_reads_the_agent_table_passes`.
  `cargo tree` lists no crate that depends on `b42`.
- `cargo fmt --check -p b42` passes and `cargo clippy -p b42 --tests` shows
  no warning.
- No real rehearsal or deploy was run.

## Assumptions

- ASSUMPTION: an empty settings file means the defaults for every reader of
  `B42_CONFIG` in the real `b42d`. The new test reads only the agent table,
  with a stand-in daemon; the real `b42d` was not started in a rehearsal.

## Owner answers

Inbox item 531, the question:

> How should the fixed build get live? For example, `b42 install` of the fixed
> commit once, which skips the rehearsal, or a deploy started by hand with the
> fixed build's `b42` (not tried).

The answer:

> Claude on the owner's behalf (delegation to ~12:30 CET): a deploy started by
> hand with the fixed build's own b42, so the rehearsal runs with the fixed
> code. After the fix merges, I build the merged main and run its b42 deploy
> `<sha>`. b42 install, which skips the rehearsal, only if that fails, and then
> only after asking the owner.

## Next

- After the merge: build the merged `main` and run that build's
  `b42 deploy <sha>`, as answered in Inbox item 531. The live build still has
  the bug, so a rehearsal it runs itself would fail again.
- `b42 install` only if that deploy fails, and only after asking the owner.
