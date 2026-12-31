# Handoff: Build 209/s3

## State

- **CI will fail: 3 tests outside the story paths are red** (see `## Next`).
- `crates/b42-wire/src/adoption.rs` (new) holds the intake of both lanes. It
  reads each listed issue with `b42_gh::issue::read`, applies the rule of s1 to
  that answer and hands on that answer's title and body.
- `intake_bugs` and `open_features` use it. `open_bugs` only lists.
- The bug lane's intake calls `intake_bugs`. `Fake::intake_bugs` accepts all.
- The old edits query and `edited_by_others` are removed. Their two unit tests
  in `github.rs` went with them:
  `bug183_only_another_accounts_edit_after_the_label_counts` and
  `bug210_another_accounts_rename_after_the_label_counts`.
- The unit test `bug183_the_owner_is_told_once_of_each_issue_left_alone` in
  `github.rs` now calls `intake_bugs` and answers reads in the shape of s2. Its
  expected item titles are unchanged. The story does not list it.
- Ran `cargo nextest run --profile ci` for `b42-bug`, `b42`, `b42-board`,
  `b42-acceptance`, `b42-feature`, `b42-wire`, `b42d` and `b42-queue`: 1300
  run, 1297 passed, 3 failed. The tests named for this story pass.
- `cargo fmt --all` ran after that and before the commit. Clippy with
  `-D warnings` on `b42-bug` and `b42-wire` finished. It printed one manifest
  warning, that `b42-auto` is an unused dependency of `b42-bug`.

## Assumptions

- ASSUMPTION: an issue listed without `node_id` is refused before the read,
  also when it was adopted.
- ASSUMPTION: a read that fails is logged and the other issues are still taken
  in. `intake_bugs` and `open_features` return the error only when no issue is
  taken in, so one unreadable issue does not stop intake.
- ASSUMPTION: there is one item per issue, not one per reason as with #183.
- ASSUMPTION: an accepted issue closes its open item and forgets that the owner
  was told, so a later change raises a new item.
- ASSUMPTION: an item says "recorded text" when a row for the issue is in
  `bugs` or `features`, whichever label intake listed it by.
- ASSUMPTION: a failure to raise or close an item is only logged. A failure to
  read the adoption fails the pass.

## Owner answers
- Inbox item 542: no default body for `intake_bugs`.
- Inbox item 543: the listed tests check `intake_bugs` and drop no case.

Inbox item 556:

```text
Question:
may `crates/b42-wire/tests/bug246.rs` and `crates/b42-acceptance/tests/f149.rs` be added to this story, so their fake `gh` answers the read of an issue? For `bug246`, `build_by_number` with `issue_answer` from `tests/common` should do (not tried).

Answer:
Claude on the owner's behalf (delegation to ~17:40 CET): yes: crates/b42-wire/tests/bug246.rs and crates/b42-acceptance/tests/f149.rs are now in the story's paths. Only teach their fake gh to answer the read of an issue; no test case changes.
```

Inbox item 557:

```text
Question:
the spec says intake never overwrites a recorded copy, but `follow_edit` in `crates/b42-feature/src/intake.rs` (#260) still writes the owner's later edits, or an adopted text, into a feature not yet shaped. The file is outside this story. Should #260 stay?

Answer:
Claude on the owner's behalf (delegation to ~17:40 CET): keep #260: follow_edit takes only the owner's own later edits, or a text the owner adopted, into a feature not yet shaped; both are accepted text, so nothing unaccepted is recorded. The spec's 'never overwrites' means a copy recorded from accepted text is never replaced by unaccepted text; note that in the handoff for Accept.
```

Inbox item 558:

```text
Question:
`open_bugs` now lists strangers' issues, as the spec says. The monitor and Accept find their bugs by a marker in the body. A stranger's `bug` issue with that marker could stand in for bureau42's own, and intake would never take it. Should they also check who wrote it?

Answer:
Owner, 2026-12-31 (asked by Claude, security): yes, check the author. The monitor and Accept count an issue with bureau42's marker only if the owner or bureau42's own account wrote it; a stranger's marked issue is ignored by them and left to intake (left alone, one item). Add a test for each: a stranger's marked issue neither stands in for the monitor's bug nor is reported by Accept.
```

## Next

- Red: `b42-wire/tests/bug246.rs`, both tests, and
  `b42-acceptance/tests/f149.rs::a_new_idea_waits`. Their fake `gh` answers
  only the old edits query, so the read of an issue fails and intake takes
  nothing. Product code cannot pass them without keeping the old rule.
- QUESTION: may `crates/b42-wire/tests/bug246.rs` and
  `crates/b42-acceptance/tests/f149.rs` be added to this story, so their fake
  `gh` answers the read of an issue? For `bug246`, `build_by_number` with
  `issue_answer` from `tests/common` should do (not tried).
- QUESTION: the spec says intake never overwrites a recorded copy, but
  `follow_edit` in `crates/b42-feature/src/intake.rs` (#260) still writes the
  owner's later edits, or an adopted text, into a feature not yet shaped. The
  file is outside this story. Should #260 stay?
- QUESTION: `open_bugs` now lists strangers' issues, as the spec says. The
  monitor and Accept find their bugs by a marker in the body. A stranger's
  `bug` issue with that marker could stand in for bureau42's own, and intake
  would never take it. Should they also check who wrote it?
- Any change by another account now refuses an issue, also one made before the
  label was set. Setting the label again no longer accepts it; only
  `b42 adopt` does, and that command comes with s4.
- A "left alone" item that #183 raised earlier counts as told. It has only
  `ok` and does not name `b42 adopt`, and no second item is raised.
- The s2 query has not been run against real GitHub. Intake now depends on it:
  if GitHub refuses it, nothing is taken in. Run it once before merging.
