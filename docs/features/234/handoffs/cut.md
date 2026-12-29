# Handoff: Cut #234

## State

- `docs/features/234/stories.toml` holds 11 stories. `record` comes first.
  `runs`, `scheduler`, `queue`, `status-line`, `stuck`, `inbox-cli`,
  `board-shown` and `deploy` need only `record` and can run side by side.
  `board-key` follows `board-shown`; `demo` comes last.
- Rerun after Design changed. Ids, numbers, paths and links are unchanged.
- Two specs changed. `record` now gives the shown time and text of a pause to
  all readers. `demo` no longer asks `b42-wire` tests for the status line or
  the board, which that crate cannot reach.
- Checked, as Design asked: neither `first.rs` (#188) nor the deciding pass of
  auto mode (#179) is on this branch, so no story was added for them.
- SYS-170 to SYS-176 are each built by at least one story.
- One existing test is named in `changes_tests`: the table list in
  `crates/b42-store/tests/schema.rs`, which gains `pauses`.
- Nothing was run. No code, requirement or design document changed.

## Assumptions

- ASSUMPTION: the story paths are enough. I read the code they name only in
  part, so a Build step may find one more file it needs.
- ASSUMPTION: the board and the inbox pane can show the pause without changing
  a signature that existing tests use.
- ASSUMPTION: this branch is current with the default branch for `first.rs` and
  the deciding pass; I had no newer copy of it to read.
- ASSUMPTION: no other test pins the set of tables or migrations. I searched
  by name and did not run the tests.
- ASSUMPTION: the assumptions of `feature.md` and of the design hold, with the
  correction on SYS-100 in the Design handoff.

## Owner answers

none

## Next

- For the owner: several stories touch `ask` paths (the migration among them),
  so those pull requests wait for the owner.
- For the owner: if bureau42 is still stopped by the hand-written
  `deploy_hold` row, the deploy of this feature deletes it. Run `b42 pause`
  right after that deploy.
- For the owner and the lanes of #188 and #179: their `stories.toml` files do
  not yet name the pause (arc42 05 for `first-rule`; arc42 08 for `pass` and
  `decide-run`). Whichever side is built second has to add it.
- For Accept: `b42-acceptance` does not depend on the crate `b42`, so
  `f234.rs` cannot call the status line or the deploy. Their story tests in
  `crates/b42/tests/` cover them.
- For Build of `record`: take the next free migration number at the time; its
  file name must contain `pause`.
