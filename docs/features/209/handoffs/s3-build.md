# Handoff: Build 209/s3

## State

- All 1303 tests of `b42-bug`, `b42`, `b42-board`, `b42-acceptance`,
  `b42-feature`, `b42-wire`, `b42d` and `b42-queue` pass. `cargo fmt --check`,
  `cargo clippy --all-targets -- -D warnings` and the doc tests pass too.
- The CI failures handed to this round (`bug246.rs`, `f149.rs`) no longer
  happen. Per the owner's note, their fake `gh` was taught by hand (318b6fe).
  This round changed no code and no test, only this handoff.
- `crates/b42-wire/src/adoption.rs` holds the intake of both lanes. It reads
  each listed issue with `b42_gh::issue::read`, applies the rule of s1 to that
  answer and hands on that answer's title and body.
- `intake_bugs` and `open_features` use it. The bug lane's intake calls
  `intake_bugs`. `Fake::intake_bugs` accepts all.
- New after owner answer 558: `open_bugs` leaves out an issue with bureau42's
  marker unless the owner or bureau42's own account wrote it. So the monitor
  and Accept ignore a stranger's marked issue, and intake leaves it alone.
- That has a unit test in `github.rs`, on `open_bugs`:
  `sys157_a_marked_bug_counts_only_from_the_owner_or_bureau42`. The two tests
  the owner asked for (monitor, Accept) are in
  `crates/b42-wire/tests/adoption.rs` and pass.
- The old edits query and `edited_by_others` are removed, with their two unit
  tests in `github.rs`:
  `bug183_only_another_accounts_edit_after_the_label_counts` and
  `bug210_another_accounts_rename_after_the_label_counts`.
- The unit test `bug183_the_owner_is_told_once_of_each_issue_left_alone` in
  `github.rs` calls `intake_bugs` and answers reads in the shape of s2. Its
  expected item titles are unchanged. The story does not list it.
- Cargo warns of unused dependencies in manifests outside this story (for
  example `b42-auto` in `b42-bug`). Clippy does not fail on them.

## Assumptions

- ASSUMPTION: bureau42's own account is the login of `gh api user`. It is asked
  only when a marked issue is not the owner's; if that call fails, `open_bugs`
  fails and the next pass tries again.
- ASSUMPTION: a marked issue for which GitHub names no author is not counted.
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
- Inbox item 556: `bug246.rs` and `f149.rs` are in the story's paths; only
  teach their fake `gh` to answer the read of an issue.
- Inbox item 557: keep #260. `follow_edit` takes only accepted text.
- Inbox item 558: the monitor and Accept check the author of a marked issue,
  with a test for each.

- Inbox item 569: the Test step teaches the two fakes and writes the two tests
  of item 558.
- Owner's note on this round: those test changes were made by hand (318b6fe,
  bug #366); change no test and finish only what CI still reports.

## Next

- For Accept (inbox item 557): "intake never overwrites a recorded copy" means
  that accepted text is never replaced by unaccepted text. `follow_edit` (#260)
  still takes the owner's later edits, or an adopted text, into a feature not
  yet shaped.
- If bureau42 runs as another account than the owner of `owner/name`, intake
  leaves alone the bugs bureau42 opens itself, as the spec takes only the
  owner's.
- Any change by another account now refuses an issue, also one made before the
  label was set. Setting the label again no longer accepts it; only
  `b42 adopt` does, and that command comes with s4.
- A "left alone" item that #183 raised earlier counts as told. It has only
  `ok` and does not name `b42 adopt`, and no second item is raised.
- The s2 query has not been run against real GitHub. Intake now depends on it:
  if GitHub refuses it, nothing is taken in. Run it once before merging.
