# Resolve handoff: story plan-bugs of feature 188

## State

- `origin/main` is merged into `story/188/plan-bugs`.
- One text conflict, the imports of `crates/b42-board/src/db.rs`. The result
  keeps `Limits` from main and `Bug` from this story. `demo.rs` and `main.rs`
  merged by themselves.
- Main now has `0055_accept_issue_closed.sql`, so this story's migration is
  renamed to `0056_plan_bug.sql`, the next free number. Its SQL is unchanged.
  The build handoff still says 0055.
- The Plan pane now uses main's pool of one connection. The story's reads and
  writes run one after the other, and no test failed on it.
- Tests of the changed crates and those that depend on them: 1610 run, 1610
  passed, 4 skipped.

## Assumptions

- ASSUMPTION: no database that has to be kept has applied this branch's
  `0055_plan_bug.sql`. One that has would refuse to migrate, because version
  55 is now another file.

## Owner answers

- none used for this step. Inbox item 437 (the test rename) was already on the
  branch.

## Next

- Look at the migration rename; it is the only change beyond the import
  conflict.
