# Handoff: Design #201

## State

- Added ADR-0048 (status `proposed`): a marked question in a handoff holds the
  work, is answered in the Inbox, and the daemon commits the answer.
- Added the F201 parts of arc42 sections 5, 6 and 8. Sections 3, 4 and 7 have
  no file and this feature needs none.
- No code, requirement or `feature.md` changed. Nothing was run or tested.
- The code and `feature.md` differ on one point. `feature.md` calls
  `question` a new kind; `b42-inbox` and the database already allow it, and I
  found no lane that raises it. The design reuses it, so the migration only
  adds the table `questions`.
- `b42 inbox add` keeps refusing a `question` with one option; the daemon
  inserts its items itself.

## Assumptions

- ASSUMPTION: the answer is committed at the lane's next gated point, not the
  moment it is given. `ci.yml` cancels the older run of a ref, so an earlier
  commit could cancel the CI a lane is judging. SYS-143 is met because the
  commit precedes the next step.
- ASSUMPTION: the description of the pull request and the stored copy are
  updated at that same point.
- ASSUMPTION: rows and items are saved in one transaction with the step's
  result. A crash before it loses the run, as today, and its questions.
- ASSUMPTION: every later agent step of the work gets all its answers, not
  only the next one.
- ASSUMPTION: a rerun that asks an answered question again raises a new item.
  A rerun that replaces the branch drops the earlier answer from the file;
  the rows keep it and later steps still get it.
- ASSUMPTION: a `satisfied` story with an open question is not done, so the
  stories after it and Accept wait.
- ASSUMPTION: items of a dropped story or acceptance are closed too; SYS-144
  names bugs and features only.
- ASSUMPTION: work whose issue was closed by hand stays held after its item is
  closed.
- ASSUMPTION: all names of modules, columns and functions.

## Owner answers

none

## Next

For the owner:

- ADR-0048 is new, so T2 will not pass on its own.
- The daemon will commit to lane branches and to `feature/<n>`, and CI runs
  once more before such a merge.

For Cut:

- Protected paths this touches (`bureau42.toml`): `playbooks/**`,
  migrations, `b42-inbox/src/store.rs`, `b42-bug/src/lane.rs`,
  `b42-feature/src/story.rs`, `accept.rs`, `rebase.rs`,
  `b42-wire/src/github.rs` and possibly `b42-wire/src/agent.rs`.
- The gate, the record step and the writer are shared by all four lanes;
  build them before the lanes use them.
- #179 is not built. Whichever lands second has to meet SYS-146.
