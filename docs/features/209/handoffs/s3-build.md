# Handoff: Build 209/s3

## State

- **CI will still fail: 3 tests are red** because their fake `gh` does not
  answer the read of an issue (see `## Next`). This step may not change test
  files, so they are unchanged.
- With those two fakes taught (temporarily, then reverted), all 1301 tests of
  `b42-bug`, `b42`, `b42-board`, `b42-acceptance`, `b42-feature`, `b42-wire`,
  `b42d` and `b42-queue` passed. No further product change is needed for them.
- `crates/b42-wire/src/adoption.rs` holds the intake of both lanes. It reads
  each listed issue with `b42_gh::issue::read`, applies the rule of s1 to that
  answer and hands on that answer's title and body.
- `intake_bugs` and `open_features` use it. The bug lane's intake calls
  `intake_bugs`. `Fake::intake_bugs` accepts all.
- New after owner answer 558: `open_bugs` leaves out an issue with bureau42's
  marker unless the owner or bureau42's own account wrote it. So the monitor
  and Accept ignore a stranger's marked issue, and intake leaves it alone.
- That has one unit test in `github.rs`, on `open_bugs` only:
  `sys157_a_marked_bug_counts_only_from_the_owner_or_bureau42`. The two tests
  the owner asked for (monitor, Accept) are not written.
- The old edits query and `edited_by_others` are removed, with their two unit
  tests in `github.rs`:
  `bug183_only_another_accounts_edit_after_the_label_counts` and
  `bug210_another_accounts_rename_after_the_label_counts`.
- The unit test `bug183_the_owner_is_told_once_of_each_issue_left_alone` in
  `github.rs` calls `intake_bugs` and answers reads in the shape of s2. Its
  expected item titles are unchanged. The story does not list it.
- Clippy with `-D warnings` on `b42-wire` finished. Cargo warns that `b42-auto`
  is an unused dependency.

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

Inbox item 569:

```text
Question:
who teaches the fake `gh` in `crates/b42-wire/tests/bug246.rs` and `crates/b42-acceptance/tests/f149.rs` (inbox item 556)? Build may not change test files. The Test step can, as below, or the owner can allow Build to.

Answer:
Claude on the owner's behalf (delegation to ~17:40 CET): the Test step: back to Test, then Build. Test teaches the fake gh of crates/b42-wire/tests/bug246.rs and crates/b42-acceptance/tests/f149.rs to answer the read of an issue, and writes the two tests the owner asked for in 558: a stranger's issue with bureau42's marker neither stands in for the monitor's bug nor is reported by Accept.
```

## Next

- QUESTION: who teaches the fake `gh` in `crates/b42-wire/tests/bug246.rs` and
  `crates/b42-acceptance/tests/f149.rs` (inbox item 556)? Build may not change
  test files. The Test step can, as below, or the owner can allow Build to.
- `bug246.rs`: in `World::new`, replace `.build()` with
  `.build_by_number(&[(7, issue_answer("wrong total",
  "The total is wrong.", Some("o"), &[]))])`.
- `f149.rs`: in `FAKE_GH`, the `graphql)` case answers the read. Take `n` from
  the argument `number=<n>` and the title from `$S/issues/$n`. Print the shape
  of `issue_answer` in `b42-wire/tests/common`, with the title, an empty body,
  author `owner`, label `feature`, no edits and no renames.
- For a Test step (inbox item 558): a stranger's marked issue neither stands in
  for the monitor's bug nor is reported by Accept.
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
