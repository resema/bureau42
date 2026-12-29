# Handoff: Cut #234

## State

- Wrote `docs/features/234/stories.toml` with 11 stories. `record` comes
  first. `runs`, `scheduler`, `queue`, `status-line`, `stuck`, `inbox-cli`,
  `board-shown` and `deploy` need only `record` and can run side by side.
  `board-key` follows `board-shown`; `demo` comes last.
- SYS-170 to SYS-176 are each built by at least one story.
- One existing test is named in `changes_tests`: the table list in
  `crates/b42-store/tests/schema.rs`, which gains `pauses`.
- Nothing was run. No code, requirement or design document changed.

## Assumptions

- ASSUMPTION: the story paths are enough. I read the code they name only in
  part, so a Build step may find one more file it needs.
- ASSUMPTION: the board and the inbox pane can show the pause without changing
  a signature that existing tests use.
- ASSUMPTION: there is no deciding run of auto mode and no bug put first in
  the code of this branch (as Design found), so no story covers them. arc42
  05 and 08 say how a pause meets them.
- ASSUMPTION: no other test pins the set of tables or migrations. I searched
  by name and did not run the tests.
- ASSUMPTION: the assumptions of `feature.md` and of the design hold.

## Owner answers

none

## Next

- For the owner: most stories touch `ask` paths (the migration, the merge
  queue, `agent.rs`, `deploy.rs`), so their pull requests wait for the owner.
- For the owner: if bureau42 is still stopped by the hand-written
  `deploy_hold` row, the deploy of this feature deletes it. Run `b42 pause`
  right after that deploy.
- For Build of `record`: take the next free migration number at the time; its
  file name must contain `pause`.
